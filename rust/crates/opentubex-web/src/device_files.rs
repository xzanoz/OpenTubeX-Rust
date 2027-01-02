//! Device files on the web: prompt, in-memory registry, Recent
//! records, and the File Gone view.
//!
//! A picked file is held by the page and named `local:<id>` with
//! a random ID, so no name or path reaches a route, the history,
//! sync, a share link, or a log. After a reload the registry is
//! empty and the file is gone; picking it again restores its
//! position by name and size (core `previous_file_id` /
//! `resume_decision`). Pure decisions (MIME table, ID rules,
//! folder selection, resume) come from core `device_files` and
//! `hidden_local_files`; this module owns only what the page can
//! do: holding `File` objects and the object-URL lifecycle.
//!
use leptos::prelude::*;
use opentubex_core::device_files::{
    device_file_title, picker_accept, FolderFile, RecentDeviceFile,
};
#[cfg(target_arch = "wasm32")]
use opentubex_core::device_files::{is_openable_file_name, select_folder_files};

use crate::i18n::{tr, tr_format};

/// One picked file: core metadata plus, on wasm, the browser `File`
/// itself as an opaque value for the registry to hold.
#[derive(Clone, Debug)]
pub struct PickedDeviceFile {
    pub meta: FolderFile,
    #[cfg(target_arch = "wasm32")]
    pub file: wasm_bindgen::JsValue,
}

#[derive(Clone, Debug, PartialEq)]
enum PromptStatus {
    Idle,
    Busy(String),
    Notice(String),
    Error(String),
}

/// `m:ss` / `h:mm:ss` for a Recent row's resume point.
fn format_position(seconds: f64) -> String {
    let total = seconds.max(0.0) as i64;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[component]
pub fn DeviceFilesPrompt(
    /// Recent records, last played first (core caps at 200).
    #[prop(default = Vec::new())]
    recent: Vec<RecentDeviceFile>,
    /// IDs the page still holds; a Recent row outside this set is
    /// File Gone and re-picking restores it by name and size.
    #[prop(default = Vec::new())]
    held_ids: Vec<String>,
    #[prop(optional)] on_pick: Option<Callback<Vec<PickedDeviceFile>>>,
    #[prop(optional)] on_recent: Option<Callback<RecentDeviceFile>>,
) -> impl IntoView {
    let (status, set_status) = signal(PromptStatus::Idle);
    // Set when File System Access refused once (permission, policy):
    // the next click goes straight to the basic picker.
    let (basic_only, set_basic_only) = signal(false);
    let files_input = NodeRef::<leptos::html::Input>::new();
    let folder_input = NodeRef::<leptos::html::Input>::new();
    // Leptos 0.7 view macro has no attr: spelling; set the folder
    // picker attribute on the element itself once it mounts.
    Effect::new(move |_| {
        if let Some(input) = folder_input.get() {
            let _ = input.set_attribute("webkitdirectory", "");
        }
    });
    let busy = move || matches!(status.get(), PromptStatus::Busy(_));

    let choose_files = Callback::new(move |()| {
        if busy() {
            return;
        }
        set_status.set(PromptStatus::Busy(tr(
            "Downloads.Device Files.Choosing",
            "Choosing files…",
        )));
        pick_files(
            basic_only.get_untracked(),
            files_input,
            set_status,
            set_basic_only,
            on_pick,
        );
    });
    let open_folder = move |_| {
        if busy() {
            return;
        }
        set_status.set(PromptStatus::Busy(tr(
            "Downloads.Device Files.Opening Folder",
            "Opening folder…",
        )));
        pick_folder(
            basic_only.get_untracked(),
            folder_input,
            set_status,
            set_basic_only,
            on_pick,
        );
    };

    let has_recent = !recent.is_empty();
    let recent_rows = recent
        .into_iter()
        .map(|record| {
            let held = held_ids.iter().any(|id| id == &record.id);
            let title = device_file_title(&record.name).to_owned();
            let resume = (record.position > 0.0).then(|| {
                tr_format(
                    "Downloads.Device Files.Resume At",
                    "Resume at {position}",
                    &[("position", &format_position(record.position))],
                )
            });
            let gone = (!held).then(|| {
                tr(
                    "Downloads.Device Files.File Gone",
                    "File gone — choose it again to resume",
                )
            });
            let record_for_click = record.clone();
            view! {
                <li>
                    <button
                        type="button"
                        class="deviceFilesRecentRow"
                        disabled=busy
                        aria-describedby="deviceFilesHint"
                        on:click=move |_| {
                            if held {
                                if let Some(on_recent) = on_recent {
                                    on_recent.run(record_for_click.clone());
                                }
                            } else {
                                // File Gone: re-pick; the registry
                                // matches name+size and restores the
                                // position (core `previous_file_id`).
                                choose_files.run(());
                            }
                        }
                    >
                        <span class="deviceFilesRecentTitle">{title}</span>
                        {resume.map(|text| view! { <span class="deviceFilesRecentMeta">{text}</span> })}
                        {gone.map(|text| view! { <span class="deviceFilesRecentGone">{text}</span> })}
                    </button>
                </li>
            }
        })
        .collect_view();

    view! {
        <section class="deviceFilesPrompt" aria-labelledby="deviceFilesHeading">
            <h3 id="deviceFilesHeading">
                {tr("Downloads.Device Files.Device Files", "Device files")}
            </h3>
            <p id="deviceFilesHint" class="deviceFilesHint">
                {tr(
                    "Downloads.Device Files.Hint",
                    "Play media from this device. Files stay in this tab; \
                     after a reload, choose a file again to resume it.",
                )}
            </p>
            <div class="deviceFilesActions">
                <button type="button" disabled=busy on:click=move |_| choose_files.run(())>
                    {tr("Downloads.Device Files.Choose Files", "Choose files")}
                </button>
                <button type="button" disabled=busy on:click=open_folder>
                    {tr("Downloads.Device Files.Open Folder", "Open folder")}
                </button>
            </div>
            // Basic-picker fallback, also the only path in browsers
            // without File System Access. `webkitdirectory` is the
            // folder spelling every current browser accepts.
            <input
                type="file"
                class="deviceFilesInput"
                multiple
                accept=picker_accept()
                node_ref=files_input
                aria-hidden="true"
                tabindex="-1"
                on:change=move |ev| {
                    read_input_files(&ev, false, set_status, on_pick);
                }
            />
            <input
                type="file"
                class="deviceFilesInput"
                multiple
                node_ref=folder_input
                aria-hidden="true"
                tabindex="-1"
                on:change=move |ev| {
                    read_input_files(&ev, true, set_status, on_pick);
                }
            />
            {move || match status.get() {
                PromptStatus::Idle => None,
                PromptStatus::Busy(text) => Some(
                    view! { <p class="deviceFilesStatus" role="status" aria-busy="true">{text}</p> }
                        .into_any(),
                ),
                PromptStatus::Notice(text) => Some(
                    view! { <p class="deviceFilesStatus" role="status">{text}</p> }.into_any(),
                ),
                PromptStatus::Error(text) => Some(
                    view! { <p class="deviceFilesError" role="alert">{text}</p> }.into_any(),
                ),
            }}
            {has_recent.then(|| {
                view! {
                    <h4>{tr("Downloads.Device Files.Recent", "Recent")}</h4>
                    <ul class="deviceFilesRecent">{recent_rows}</ul>
                }
            })}
            {(!has_recent).then(|| {
                view! {
                    <p class="deviceFilesEmpty" role="status">
                        {tr(
                            "Downloads.Device Files.No Recent",
                            "No recent device files yet.",
                        )}
                    </p>
                }
            })}
        </section>
    }
}

type SetStatus = WriteSignal<PromptStatus>;
type OnPick = Option<Callback<Vec<PickedDeviceFile>>>;

/// Hands picked files to the caller, or says why none opened.
/// Explicitly picked files are never hidden-filtered (core:
/// a hidden file the user picks still opens); folder picks arrive
/// already selected by `select_folder_files`.
fn finish_pick(
    picked: Vec<PickedDeviceFile>,
    skipped: usize,
    truncated: bool,
    set_status: SetStatus,
    on_pick: OnPick,
) {
    if picked.is_empty() {
        set_status.set(PromptStatus::Error(tr(
            "Downloads.Device Files.No Playable Files",
            "No playable media or subtitle files were found.",
        )));
        return;
    }
    let mut notice = tr_format(
        "Downloads.Device Files.Opened Count",
        "Opened {count} file(s).",
        &[("count", &picked.len().to_string())],
    );
    if skipped > 0 {
        notice.push(' ');
        notice.push_str(&tr_format(
            "Downloads.Device Files.Skipped Count",
            "Skipped {count} unsupported file(s).",
            &[("count", &skipped.to_string())],
        ));
    }
    if truncated {
        notice.push(' ');
        notice.push_str(&tr(
            "Downloads.Device Files.Folder Truncated",
            "The folder was large, so only the first files opened.",
        ));
    }
    set_status.set(PromptStatus::Notice(notice));
    if let Some(on_pick) = on_pick {
        on_pick.run(picked);
    }
}

fn cancelled(set_status: SetStatus) {
    // AbortError: the user closed the picker. Silent, like upstream.
    set_status.set(PromptStatus::Idle);
}

fn refused(set_status: SetStatus, set_basic_only: WriteSignal<bool>) {
    // NotAllowedError / SecurityError: permission or policy refused
    // File System Access. Next click uses the basic picker.
    set_basic_only.set(true);
    set_status.set(PromptStatus::Error(tr(
        "Downloads.Device Files.Picker Refused",
        "The browser refused the file picker. Try again to use the basic picker.",
    )));
}

#[cfg(not(target_arch = "wasm32"))]
fn pick_files(
    _basic_only: bool,
    _input: NodeRef<leptos::html::Input>,
    set_status: SetStatus,
    _set_basic_only: WriteSignal<bool>,
    _on_pick: OnPick,
) {
    set_status.set(PromptStatus::Error(tr(
        "Downloads.Device Files.Web Only",
        "Device files need the web build in a browser.",
    )));
}

#[cfg(not(target_arch = "wasm32"))]
fn pick_folder(
    _basic_only: bool,
    _input: NodeRef<leptos::html::Input>,
    set_status: SetStatus,
    _set_basic_only: WriteSignal<bool>,
    _on_pick: OnPick,
) {
    set_status.set(PromptStatus::Error(tr(
        "Downloads.Device Files.Web Only",
        "Device files need the web build in a browser.",
    )));
}

#[cfg(not(target_arch = "wasm32"))]
fn read_input_files(
    _ev: &leptos::ev::Event,
    _folder: bool,
    _set_status: SetStatus,
    _on_pick: OnPick,
) {
}

#[cfg(target_arch = "wasm32")]
mod picker {
    use super::*;
    use crate::app::promise;
    use leptos::web_sys::js_sys::{Array, Object, Reflect};
    use wasm_bindgen::JsValue;

    pub fn window() -> Option<JsValue> {
        leptos::web_sys::window().map(JsValue::from)
    }

    pub fn text(value: &JsValue, key: &str) -> String {
        promise::get(value, key)
            .and_then(|v| v.as_string())
            .unwrap_or_default()
    }

    pub fn error_name(error: &JsValue) -> String {
        text(error, "name")
    }

    /// `File` -> picked entry. `folder` is ordering-only and never
    /// reaches a route or storage (core `FolderFile`).
    pub fn picked(file: JsValue, folder: String) -> PickedDeviceFile {
        let size = promise::get(&file, "size")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        PickedDeviceFile {
            meta: FolderFile {
                name: text(&file, "name"),
                folder,
                size: size.max(0.0) as u64,
            },
            file,
        }
    }

    pub fn click_input(input: NodeRef<leptos::html::Input>) {
        if let Some(input) = input.get_untracked() {
            let _ = promise::call(&JsValue::from(input), "click", &[]);
        }
    }

    /// `{ multiple: true, excludeAcceptAllOption: true, types: [...] }`
    /// with the core MIME table; unplayable/subtitle extensions ride
    /// under `application/octet-stream` so they still open to say so.
    pub fn open_file_options() -> JsValue {
        use opentubex_core::device_files::{
            PLAYABLE_MEDIA_MIME_TYPES, SUBTITLE_EXTENSIONS, UNPLAYABLE_MEDIA_EXTENSIONS,
        };
        let accept = Object::new();
        let push = |mime: &str, extension: &str| {
            let key = JsValue::from_str(mime);
            let list = Reflect::get(&accept, &key)
                .ok()
                .filter(|v| Array::is_array(v))
                .unwrap_or_else(|| {
                    let list = Array::new();
                    let _ = Reflect::set(&accept, &key, &list);
                    JsValue::from(list)
                });
            let _ = promise::call(
                &list,
                "push",
                &[JsValue::from_str(&format!(".{extension}"))],
            );
        };
        for (extension, mime) in PLAYABLE_MEDIA_MIME_TYPES {
            push(mime, extension);
        }
        for extension in UNPLAYABLE_MEDIA_EXTENSIONS
            .iter()
            .chain(&SUBTITLE_EXTENSIONS)
        {
            push("application/octet-stream", extension);
        }
        let kind = Object::new();
        let _ = Reflect::set(
            &kind,
            &JsValue::from_str("description"),
            &JsValue::from_str("Media and subtitle files"),
        );
        let _ = Reflect::set(&kind, &JsValue::from_str("accept"), &accept);
        let types = Array::new();
        types.push(&kind);
        let options = Object::new();
        let _ = Reflect::set(&options, &JsValue::from_str("multiple"), &JsValue::TRUE);
        let _ = Reflect::set(
            &options,
            &JsValue::from_str("excludeAcceptAllOption"),
            &JsValue::TRUE,
        );
        let _ = Reflect::set(&options, &JsValue::from_str("types"), &types);
        JsValue::from(options)
    }
}

#[cfg(target_arch = "wasm32")]
fn pick_files(
    basic_only: bool,
    input: NodeRef<leptos::html::Input>,
    set_status: SetStatus,
    set_basic_only: WriteSignal<bool>,
    on_pick: OnPick,
) {
    use crate::app::promise;
    use wasm_bindgen::JsValue;
    let Some(window) = picker::window() else {
        cancelled(set_status);
        return;
    };
    if basic_only || promise::get(&window, "showOpenFilePicker").is_none() {
        // No File System Access (Firefox, Safari, older WebViews):
        // the basic picker is the whole path, not an error.
        picker::click_input(input);
        return;
    }
    let promise_value = match promise::call(
        &window,
        "showOpenFilePicker",
        &[picker::open_file_options()],
    ) {
        Ok(value) => value,
        Err(_) => {
            refused(set_status, set_basic_only);
            return;
        }
    };
    promise::then(
        &promise_value,
        Box::new(move |handles| {
            collect_handle_files(handles, set_status, on_pick);
            JsValue::UNDEFINED
        }),
        Box::new(move |error| {
            if picker::error_name(&error) == "AbortError" {
                cancelled(set_status);
            } else {
                refused(set_status, set_basic_only);
            }
        }),
    );
}

/// `FileSystemFileHandle[]` -> `File[]`, keeping pick order.
#[cfg(target_arch = "wasm32")]
fn collect_handle_files(handles: wasm_bindgen::JsValue, set_status: SetStatus, on_pick: OnPick) {
    use crate::app::promise;
    use leptos::web_sys::js_sys::Array;
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::JsValue;

    let handles = Array::from(&handles);
    let total = handles.length() as usize;
    if total == 0 {
        cancelled(set_status);
        return;
    }
    let slots: Rc<RefCell<Vec<Option<PickedDeviceFile>>>> =
        Rc::new(RefCell::new((0..total).map(|_| None).collect()));
    let remaining = Rc::new(RefCell::new(total));
    for index in 0..total {
        let handle = handles.get(index as u32);
        let slots = slots.clone();
        let remaining = remaining.clone();
        let done = move |file: Option<JsValue>| {
            if let Some(file) = file {
                slots.borrow_mut()[index] = Some(picker::picked(file, String::new()));
            }
            *remaining.borrow_mut() -= 1;
            if *remaining.borrow() == 0 {
                let picked: Vec<_> = slots
                    .borrow_mut()
                    .drain(..)
                    .flatten()
                    .filter(|entry| is_openable_file_name(&entry.meta.name))
                    .collect();
                let skipped = total - picked.len();
                finish_pick(picked, skipped, false, set_status, on_pick);
            }
        };
        match promise::call(&handle, "getFile", &[]) {
            Ok(file_promise) => {
                let done = promise::share(Box::new(done));
                let done_ok = done.clone();
                promise::then(
                    &file_promise,
                    Box::new(move |file| {
                        promise::finish(&done_ok, Some(file));
                        JsValue::UNDEFINED
                    }),
                    Box::new(move |_| promise::finish(&done, None)),
                );
            }
            Err(_) => done(None),
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn pick_folder(
    basic_only: bool,
    input: NodeRef<leptos::html::Input>,
    set_status: SetStatus,
    set_basic_only: WriteSignal<bool>,
    on_pick: OnPick,
) {
    use crate::app::promise;
    use wasm_bindgen::JsValue;
    let Some(window) = picker::window() else {
        cancelled(set_status);
        return;
    };
    if basic_only || promise::get(&window, "showDirectoryPicker").is_none() {
        picker::click_input(input);
        return;
    }
    let promise_value = match promise::call(&window, "showDirectoryPicker", &[]) {
        Ok(value) => value,
        Err(_) => {
            refused(set_status, set_basic_only);
            return;
        }
    };
    promise::then(
        &promise_value,
        Box::new(move |root| {
            // The chosen folder itself is explicit: even a hidden
            // root is read; its hidden children are skipped by core.
            walk_folder(root, set_status, on_pick);
            JsValue::UNDEFINED
        }),
        Box::new(move |error| {
            if picker::error_name(&error) == "AbortError" {
                cancelled(set_status);
            } else {
                refused(set_status, set_basic_only);
            }
        }),
    );
}

/// Depth-first walk of a `FileSystemDirectoryHandle`. One directory
/// iterator at a time (a stack of pending folders), every entry
/// counted through core `visit_folder_entry`, files collected with
/// their folder for ordering, then `select_folder_files` decides
/// caps/hidden/order exactly like the basic-picker path.
#[cfg(target_arch = "wasm32")]
fn walk_folder(root: wasm_bindgen::JsValue, set_status: SetStatus, on_pick: OnPick) {
    use crate::app::promise;
    use opentubex_core::hidden_local_files::{
        visit_folder_entry, FolderEntryDecision, FolderEntryKind,
    };
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::JsValue;

    struct Walk {
        /// (directory handle, folder path with trailing `/`)
        stack: Vec<(JsValue, String)>,
        visited: usize,
        files: Vec<PickedDeviceFile>,
        stopped: bool,
    }
    let walk = Rc::new(RefCell::new(Walk {
        stack: vec![(root, String::new())],
        visited: 0,
        files: Vec::new(),
        stopped: false,
    }));

    fn finish(walk: &Rc<RefCell<Walk>>, set_status: SetStatus, on_pick: OnPick) {
        let mut walk = walk.borrow_mut();
        let metas: Vec<FolderFile> = walk.files.iter().map(|f| f.meta.clone()).collect();
        let selection = select_folder_files(metas);
        let mut kept = Vec::new();
        for meta in &selection.files {
            if let Some(position) = walk.files.iter().position(|f| &f.meta == meta) {
                kept.push(walk.files.remove(position));
            }
        }
        finish_pick(
            kept,
            0,
            selection.truncated || walk.stopped,
            set_status,
            on_pick,
        );
    }

    fn next_directory(walk: Rc<RefCell<Walk>>, set_status: SetStatus, on_pick: OnPick) {
        let Some((directory, folder)) = walk.borrow_mut().stack.pop() else {
            finish(&walk, set_status, on_pick);
            return;
        };
        let iterator = match promise::call(&directory, "values", &[]) {
            Ok(iterator) => iterator,
            Err(_) => {
                // An unreadable folder is skipped, not fatal: the
                // rest of the tree still opens.
                next_directory(walk, set_status, on_pick);
                return;
            }
        };
        next_entry(walk, iterator, folder, set_status, on_pick);
    }

    fn next_entry(
        walk: Rc<RefCell<Walk>>,
        iterator: JsValue,
        folder: String,
        set_status: SetStatus,
        on_pick: OnPick,
    ) {
        let next = match promise::call(&iterator, "next", &[]) {
            Ok(next) => next,
            Err(_) => {
                next_directory(walk, set_status, on_pick);
                return;
            }
        };
        let walk_ok = walk.clone();
        let iterator_ok = iterator.clone();
        let folder_ok = folder.clone();
        promise::then(
            &next,
            Box::new(move |step| {
                let done = promise::get(&step, "done")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                if done {
                    next_directory(walk_ok, set_status, on_pick);
                    return JsValue::UNDEFINED;
                }
                let Some(entry) = promise::get(&step, "value") else {
                    next_entry(walk_ok, iterator_ok, folder_ok, set_status, on_pick);
                    return JsValue::UNDEFINED;
                };
                let name = picker::text(&entry, "name");
                let kind = match picker::text(&entry, "kind").as_str() {
                    "file" => FolderEntryKind::File,
                    "directory" => FolderEntryKind::Directory,
                    _ => FolderEntryKind::Other,
                };
                let decision = {
                    let mut state = walk_ok.borrow_mut();
                    let (visited, decision) = visit_folder_entry(state.visited, &name, kind);
                    state.visited = visited;
                    decision
                };
                match decision {
                    FolderEntryDecision::Stop => {
                        walk_ok.borrow_mut().stopped = true;
                        finish(&walk_ok, set_status, on_pick);
                    }
                    FolderEntryDecision::SkipHidden | FolderEntryDecision::Ignore => {
                        next_entry(walk_ok, iterator_ok, folder_ok, set_status, on_pick);
                    }
                    FolderEntryDecision::Descend => {
                        walk_ok
                            .borrow_mut()
                            .stack
                            .push((entry, format!("{folder_ok}{name}/")));
                        next_entry(walk_ok, iterator_ok, folder_ok, set_status, on_pick);
                    }
                    FolderEntryDecision::YieldFile => {
                        let walk_file = walk_ok.clone();
                        let iterator_file = iterator_ok.clone();
                        let folder_file = folder_ok.clone();
                        match promise::call(&entry, "getFile", &[]) {
                            Ok(file_promise) => {
                                promise::then(
                                    &file_promise,
                                    Box::new(move |file| {
                                        walk_file
                                            .borrow_mut()
                                            .files
                                            .push(picker::picked(file, folder_file.clone()));
                                        next_entry(
                                            walk_file,
                                            iterator_file,
                                            folder_file,
                                            set_status,
                                            on_pick,
                                        );
                                        JsValue::UNDEFINED
                                    }),
                                    Box::new(move |_| {
                                        // One unreadable file does not
                                        // stop the folder.
                                        next_entry(
                                            walk_ok,
                                            iterator_ok,
                                            folder_ok,
                                            set_status,
                                            on_pick,
                                        );
                                    }),
                                );
                            }
                            Err(_) => {
                                next_entry(walk_ok, iterator_ok, folder_ok, set_status, on_pick)
                            }
                        }
                    }
                }
                JsValue::UNDEFINED
            }),
            Box::new(move |_| next_directory(walk, set_status, on_pick)),
        );
    }

    next_directory(walk, set_status, on_pick);
}

/// Basic picker (`<input type=file>`): files as picked, or a folder
/// through `webkitdirectory` + `webkitRelativePath`. Same core
/// selection as the File System Access walk.
#[cfg(target_arch = "wasm32")]
fn read_input_files(ev: &leptos::ev::Event, folder: bool, set_status: SetStatus, on_pick: OnPick) {
    use crate::app::promise;
    use leptos::web_sys::js_sys::Array;
    use opentubex_core::hidden_local_files::picked_relative_path_kept;
    use wasm_bindgen::JsValue;

    let Some(target) = promise::get(&JsValue::from(ev.clone()), "target") else {
        cancelled(set_status);
        return;
    };
    let files = promise::get(&target, "files")
        .map(|files| Array::from(&files))
        .unwrap_or_else(Array::new);
    // Reset so picking the same files again fires `change`.
    let _ = leptos::web_sys::js_sys::Reflect::set(
        &target,
        &JsValue::from_str("value"),
        &JsValue::from_str(""),
    );
    if files.length() == 0 {
        cancelled(set_status);
        return;
    }
    let mut picked = Vec::new();
    for index in 0..files.length() {
        let file = files.get(index);
        let relative = picker::text(&file, "webkitRelativePath");
        if folder && !picked_relative_path_kept(&relative) {
            continue;
        }
        let folder_path = relative
            .rsplit_once('/')
            .map(|(dir, _)| format!("{dir}/"))
            .unwrap_or_default();
        picked.push(picker::picked(
            file,
            if folder { folder_path } else { String::new() },
        ));
    }
    if folder {
        let metas: Vec<FolderFile> = picked.iter().map(|f| f.meta.clone()).collect();
        let selection = select_folder_files(metas);
        let mut kept = Vec::new();
        for meta in &selection.files {
            if let Some(position) = picked.iter().position(|f| &f.meta == meta) {
                kept.push(picked.remove(position));
            }
        }
        finish_pick(kept, 0, selection.truncated, set_status, on_pick);
    } else {
        let total = picked.len();
        picked.retain(|entry| is_openable_file_name(&entry.meta.name));
        let skipped = total - picked.len();
        finish_pick(picked, skipped, false, set_status, on_pick);
    }
}

// ---------------------------------------------------------------------
// Registry (worker 2 semantics, in Rust): held files named `local:<id>`
// ---------------------------------------------------------------------

use opentubex_core::device_files::{
    device_file_address, device_file_id, device_file_kind, device_file_route, is_device_file_id,
    DeviceFileKind, MAX_RECENT_FILES,
};
use std::cell::RefCell;
use std::collections::HashMap;

/// One held file: metadata plus, on wasm, the browser `File` itself.
/// Nothing here is persisted; a reload empties the registry and the
/// file is gone until picked again.
struct HeldFile {
    meta: FolderFile,
    #[cfg(target_arch = "wasm32")]
    file: wasm_bindgen::JsValue,
    object_url: Option<String>,
    refs: usize,
}

thread_local! {
    static REGISTRY: RefCell<HashMap<String, HeldFile>> = RefCell::new(HashMap::new());
    /// Object URLs waiting for their last holder before revocation.
    static PENDING_REVOKES: RefCell<HashMap<String, usize>> = RefCell::new(HashMap::new());
}

/// Safe display metadata for a held file. Never a path.
#[derive(Clone, Debug, PartialEq)]
pub struct RegisteredDeviceFile {
    pub id: String,
    pub address: String,
    pub route: String,
    pub title: String,
    pub name: String,
    pub size: u64,
    pub kind: DeviceFileKind,
}

fn describe(id: &str, held: &HeldFile) -> RegisteredDeviceFile {
    RegisteredDeviceFile {
        id: id.to_owned(),
        address: device_file_address(id).unwrap_or_default(),
        route: device_file_route(id).unwrap_or_default(),
        title: device_file_title(&held.meta.name).to_owned(),
        name: held.meta.name.clone(),
        size: held.meta.size,
        kind: device_file_kind(&held.meta.name),
    }
}

fn mint_id() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        use crate::app::promise;
        use wasm_bindgen::JsValue;
        if let Some(window) = picker::window() {
            if let Some(crypto) = promise::get(&window, "crypto") {
                if let Ok(uuid) = promise::call(&crypto, "randomUUID", &[]) {
                    if let Some(uuid) = uuid.as_string().filter(|id| is_device_file_id(id)) {
                        return uuid;
                    }
                }
                // Older WebViews: 16 random bytes as hex.
                let bytes = leptos::web_sys::js_sys::Uint8Array::new_with_length(16);
                if promise::call(&crypto, "getRandomValues", &[JsValue::from(bytes.clone())])
                    .is_ok()
                {
                    let mut id = String::with_capacity(32);
                    for byte in bytes.to_vec() {
                        id.push_str(&format!("{byte:02x}"));
                    }
                    return id;
                }
            }
        }
    }
    // Host (tests) and last-resort fallback: unique within the page.
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("dev{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

fn revoke_when_free(url: Option<String>, refs: usize) {
    let Some(url) = url else { return };
    if refs == 0 {
        revoke_object_url(&url);
    } else {
        PENDING_REVOKES.with(|pending| {
            pending.borrow_mut().insert(url, refs);
        });
    }
}

fn revoke_object_url(url: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        use crate::app::promise;
        use wasm_bindgen::JsValue;
        if let Some(window) = picker::window() {
            if let Some(url_api) = promise::get(&window, "URL") {
                let _ = promise::call(&url_api, "revokeObjectURL", &[JsValue::from_str(url)]);
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = url;
}

/// Holds a picked file under a fresh random ID and describes it.
/// The caller routes to `route`; name and size stay in memory.
pub fn register_device_file(picked: PickedDeviceFile) -> RegisteredDeviceFile {
    let id = mint_id();
    let held = HeldFile {
        meta: picked.meta,
        #[cfg(target_arch = "wasm32")]
        file: picked.file,
        object_url: None,
        refs: 0,
    };
    let described = describe(&id, &held);
    REGISTRY.with(|registry| {
        registry.borrow_mut().insert(id, held);
    });
    described
}

/// Whether the page still holds this file (core `still_opens`).
pub fn holds_device_file(id: &str) -> bool {
    REGISTRY.with(|registry| registry.borrow().contains_key(id))
}

/// IDs of every held file, for the prompt's Recent rows.
pub fn held_device_file_ids() -> Vec<String> {
    REGISTRY.with(|registry| registry.borrow().keys().cloned().collect())
}

/// Safe display metadata for a held file, or `None`.
pub fn peek_device_file(id: &str) -> Option<RegisteredDeviceFile> {
    REGISTRY.with(|registry| registry.borrow().get(id).map(|held| describe(id, held)))
}

/// Rebinds an ID to a file picked again after File Gone, so the
/// route already on screen plays again. The old object URL is
/// revoked once the player holding it releases.
pub fn rebind_device_file(id: &str, picked: PickedDeviceFile) -> Option<RegisteredDeviceFile> {
    if !is_device_file_id(id) {
        return None;
    }
    let held = HeldFile {
        meta: picked.meta,
        #[cfg(target_arch = "wasm32")]
        file: picked.file,
        object_url: None,
        refs: 0,
    };
    let described = describe(id, &held);
    let old = REGISTRY.with(|registry| registry.borrow_mut().insert(id.to_owned(), held));
    if let Some(old) = old {
        revoke_when_free(old.object_url, old.refs);
    }
    Some(described)
}

/// Drops a held file; its object URL is revoked now or when the
/// last player holding it releases, never mid-stream.
pub fn forget_device_file(id: &str) {
    let old = REGISTRY.with(|registry| registry.borrow_mut().remove(id));
    if let Some(old) = old {
        revoke_when_free(old.object_url, old.refs);
    }
}

/// Drops every held file, e.g. when the profile or the incognito
/// session ends.
pub fn clear_device_files() {
    for id in held_device_file_ids() {
        forget_device_file(&id);
    }
}

/// Why a `local:<id>` address does not play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceFileGoneReason {
    /// Not a `local:<id>` address at all (a path, a name, junk).
    Invalid,
    /// The page never held it or no longer does (reload, other
    /// tab, shared link). Recent may still know its name.
    Unknown,
    /// Held, but no engine plays this kind; it opened to say so.
    Unplayable,
}

/// A resolved `local:<id>` address. A `Ready` result holds one
/// reference to the object URL: call [`release_device_file_url`]
/// when its player unloads or switches.
#[derive(Clone, Debug, PartialEq)]
pub enum DeviceFileResolution {
    Ready {
        id: String,
        title: String,
        name: String,
        size: u64,
        mime_type: &'static str,
        /// `blob:` URL for the direct player source; `None` only
        /// off wasm, where no `File` exists to name.
        object_url: Option<String>,
    },
    FileGone {
        id: Option<String>,
        reason: DeviceFileGoneReason,
        title: Option<String>,
    },
}

/// Resolves a `local:<id>` address to a playable direct source or
/// a File Gone state. The object URL is created once per entry
/// and shared by holders; the browser streams and seeks the
/// `File` behind it (including past 2 GB) without reading it
/// into memory. The MIME type comes from the core table, never
/// the browser-reported `File.type`.
pub fn resolve_device_file(address: &str) -> DeviceFileResolution {
    let Some(id) = device_file_id(address) else {
        return DeviceFileResolution::FileGone {
            id: None,
            reason: DeviceFileGoneReason::Invalid,
            title: None,
        };
    };
    let id = id.to_owned();
    REGISTRY.with(|registry| {
        let mut registry = registry.borrow_mut();
        let Some(held) = registry.get_mut(&id) else {
            return DeviceFileResolution::FileGone {
                id: Some(id),
                reason: DeviceFileGoneReason::Unknown,
                title: None,
            };
        };
        let title = device_file_title(&held.meta.name).to_owned();
        let DeviceFileKind::Playable(mime_type) = device_file_kind(&held.meta.name) else {
            return DeviceFileResolution::FileGone {
                id: Some(id),
                reason: DeviceFileGoneReason::Unplayable,
                title: Some(title),
            };
        };
        #[cfg(target_arch = "wasm32")]
        if held.object_url.is_none() {
            use crate::app::promise;
            held.object_url = picker::window()
                .and_then(|window| promise::get(&window, "URL"))
                .and_then(|url_api| {
                    promise::call(&url_api, "createObjectURL", &[held.file.clone()]).ok()
                })
                .and_then(|url| url.as_string());
        }
        held.refs += 1;
        DeviceFileResolution::Ready {
            id,
            title,
            name: held.meta.name.clone(),
            size: held.meta.size,
            mime_type,
            object_url: held.object_url.clone(),
        }
    })
}

/// Releases one holder's reference to an object URL from
/// [`resolve_device_file`]; revokes it when the last holder of a
/// forgotten or rebound entry lets go.
pub fn release_device_file_url(url: &str) {
    let revoke = PENDING_REVOKES.with(|pending| {
        let mut pending = pending.borrow_mut();
        match pending.get_mut(url) {
            Some(refs) if *refs > 1 => {
                *refs -= 1;
                false
            }
            Some(_) => {
                pending.remove(url);
                true
            }
            None => false,
        }
    });
    if revoke {
        revoke_object_url(url);
    }
}

// ---------------------------------------------------------------------
// Recent records: separate per-profile localStorage key, never
// AppData/history/sync/share/log. The gate is core
// `saves_device_files(remember_history, incognito)`, enforced
// inside load/save; loading is defensive and capped.
// ---------------------------------------------------------------------

/// The localStorage key holding one profile's Recent records.
pub fn recent_device_files_key(profile_id: &str) -> String {
    format!("opentubex.deviceFiles.recent.{profile_id}")
}

/// Encodes Recent records for storage. Names and sizes only:
/// what matching a picked-again file needs, nothing else.
pub fn encode_recent_device_files(records: &[RecentDeviceFile]) -> String {
    let rows: Vec<serde_json::Value> = records
        .iter()
        .take(MAX_RECENT_FILES)
        .map(|record| {
            serde_json::json!({
                "id": record.id,
                "name": record.name,
                "size": record.size,
                "position": record.position,
                "duration": record.duration,
                "playedAt": record.played_at,
            })
        })
        .collect();
    serde_json::Value::Array(rows).to_string()
}

/// Decodes stored Recent records defensively: junk rows are
/// dropped, IDs must be device-file IDs, the list is capped.
pub fn decode_recent_device_files(text: &str) -> Vec<RecentDeviceFile> {
    let Ok(serde_json::Value::Array(rows)) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|row| {
            let id = row.get("id")?.as_str()?;
            if !is_device_file_id(id) {
                return None;
            }
            Some(RecentDeviceFile {
                id: id.to_owned(),
                name: row.get("name")?.as_str()?.to_owned(),
                size: row.get("size")?.as_u64()?,
                position: row
                    .get("position")
                    .and_then(serde_json::Value::as_f64)
                    .filter(|position| position.is_finite() && *position >= 0.0)
                    .unwrap_or(0.0),
                duration: row
                    .get("duration")
                    .and_then(serde_json::Value::as_f64)
                    .filter(|duration| duration.is_finite() && *duration > 0.0),
                played_at: row
                    .get("playedAt")
                    .and_then(serde_json::Value::as_i64)
                    .unwrap_or(0),
            })
        })
        .take(MAX_RECENT_FILES)
        .collect()
}

/// One profile's Recent records from localStorage (empty off
/// wasm, when nothing valid is stored, or when the core
/// `saves_device_files(remember_history, incognito)` gate is
/// closed: incognito and history-off sessions see no Recent).
pub fn load_recent_device_files(
    profile_id: &str,
    remember_history: bool,
    incognito: bool,
) -> Vec<RecentDeviceFile> {
    if !opentubex_core::device_files::saves_device_files(remember_history, incognito) {
        return Vec::new();
    }
    #[cfg(target_arch = "wasm32")]
    {
        use crate::app::promise;
        use wasm_bindgen::JsValue;
        let text = picker::window()
            .and_then(|window| promise::get(&window, "localStorage"))
            .and_then(|storage| {
                promise::call(
                    &storage,
                    "getItem",
                    &[JsValue::from_str(&recent_device_files_key(profile_id))],
                )
                .ok()
            })
            .and_then(|value| value.as_string());
        return text.map_or_else(Vec::new, |text| decode_recent_device_files(&text));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = profile_id;
        Vec::new()
    }
}

/// Stores one profile's Recent records, unless the core
/// `saves_device_files(remember_history, incognito)` gate is
/// closed, in which case nothing is written or removed. With
/// the gate open, an empty list removes the key.
pub fn save_recent_device_files(
    profile_id: &str,
    records: &[RecentDeviceFile],
    remember_history: bool,
    incognito: bool,
) {
    if !opentubex_core::device_files::saves_device_files(remember_history, incognito) {
        return;
    }
    #[cfg(target_arch = "wasm32")]
    {
        use crate::app::promise;
        use wasm_bindgen::JsValue;
        let Some(storage) =
            picker::window().and_then(|window| promise::get(&window, "localStorage"))
        else {
            return;
        };
        let key = JsValue::from_str(&recent_device_files_key(profile_id));
        if records.is_empty() {
            let _ = promise::call(&storage, "removeItem", &[key]);
        } else {
            let _ = promise::call(
                &storage,
                "setItem",
                &[key, JsValue::from_str(&encode_recent_device_files(records))],
            );
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (profile_id, records);
}

// ---------------------------------------------------------------------
// File Gone view: the route outlived the held file (reload, other
// tab, shared link). Choosing the file again restores the kept
// position by name and size (core `previous_file_id`).
// ---------------------------------------------------------------------

#[component]
pub fn DeviceFileGone(
    /// Title from the Recent record, when one is known.
    #[prop(optional)]
    title: Option<String>,
    /// Kept resume position in seconds, when a record kept one.
    #[prop(optional)]
    position: Option<f64>,
    #[prop(optional)] on_choose_again: Option<Callback<()>>,
) -> impl IntoView {
    let resume = position.filter(|position| *position > 0.0).map(|position| {
        tr_format(
            "Downloads.Device Files.Resume At",
            "Resume at {position}",
            &[("position", &format_position(position))],
        )
    });
    view! {
        <section class="deviceFilesGone" role="alert">
            <h3>{tr("Downloads.Device Files.File Gone Title", "File gone")}</h3>
            {title.map(|title| view! { <p class="deviceFilesGoneTitle">{title}</p> })}
            <p>
                {tr(
                    "Downloads.Device Files.File Gone Hint",
                    "This file was held by a previous tab session and is no longer \
                     available. Choose it again to keep watching.",
                )}
            </p>
            {resume.map(|text| view! { <p class="deviceFilesGoneResume">{text}</p> })}
            {on_choose_again.map(|on_choose_again| {
                view! {
                    <button
                        type="button"
                        on:click=move |_| on_choose_again.run(())
                    >
                        {tr("Downloads.Device Files.Choose Again", "Choose again")}
                    </button>
                }
            })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picked(name: &str, size: u64) -> PickedDeviceFile {
        PickedDeviceFile {
            meta: FolderFile {
                name: name.to_owned(),
                folder: String::new(),
                size,
            },
            #[cfg(target_arch = "wasm32")]
            file: wasm_bindgen::JsValue::NULL,
        }
    }

    #[test]
    fn registry_names_files_by_id_only_and_resolves_them() {
        clear_device_files();
        let registered = register_device_file(picked("Movie Night.mkv", 42));
        assert!(is_device_file_id(&registered.id));
        assert_eq!(registered.address, format!("local:{}", registered.id));
        assert_eq!(
            registered.route,
            format!("/external-media?url=local:{}", registered.id)
        );
        assert_eq!(registered.title, "Movie Night");
        assert!(holds_device_file(&registered.id));
        assert_eq!(peek_device_file(&registered.id), Some(registered.clone()));
        match resolve_device_file(&registered.address) {
            DeviceFileResolution::Ready {
                mime_type, title, ..
            } => {
                assert_eq!(mime_type, "video/x-matroska");
                assert_eq!(title, "Movie Night");
            }
            other => panic!("expected Ready, got {other:?}"),
        }
        forget_device_file(&registered.id);
        assert!(!holds_device_file(&registered.id));
        assert!(matches!(
            resolve_device_file(&registered.address),
            DeviceFileResolution::FileGone {
                reason: DeviceFileGoneReason::Unknown,
                ..
            }
        ));
    }

    #[test]
    fn resolve_refuses_paths_and_unplayable_kinds() {
        clear_device_files();
        for address in [
            "/home/user/movie.mkv",
            "file:///movie.mkv",
            "local:../x",
            "",
        ] {
            assert!(matches!(
                resolve_device_file(address),
                DeviceFileResolution::FileGone {
                    id: None,
                    reason: DeviceFileGoneReason::Invalid,
                    ..
                }
            ));
        }
        let registered = register_device_file(picked("clip.avi", 7));
        assert!(matches!(
            resolve_device_file(&registered.address),
            DeviceFileResolution::FileGone {
                reason: DeviceFileGoneReason::Unplayable,
                ..
            }
        ));
        clear_device_files();
    }

    #[test]
    fn rebind_restores_a_gone_id_and_rejects_junk_ids() {
        clear_device_files();
        assert!(rebind_device_file("../x", picked("a.mp4", 1)).is_none());
        let rebound = rebind_device_file("gone-id_1", picked("a.mp4", 1)).unwrap();
        assert_eq!(rebound.id, "gone-id_1");
        assert!(holds_device_file("gone-id_1"));
        clear_device_files();
        assert!(held_device_file_ids().is_empty());
    }

    #[test]
    fn recent_records_round_trip_and_drop_junk() {
        let records = vec![RecentDeviceFile {
            id: "abc-123".to_owned(),
            name: "Movie.mkv".to_owned(),
            size: 99,
            position: 12.5,
            duration: Some(100.0),
            played_at: 1_700_000_000_000,
        }];
        assert_eq!(
            decode_recent_device_files(&encode_recent_device_files(&records)),
            records
        );
        assert!(decode_recent_device_files("not json").is_empty());
        assert!(decode_recent_device_files(
            r#"[{"id":"../x","name":"a.mp4","size":1},{"id":"ok","name":"b.mp4","size":2}]"#
        )
        .iter()
        .all(|record| record.id == "ok"));
    }
}
