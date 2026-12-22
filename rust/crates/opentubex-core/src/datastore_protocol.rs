//! Datastore IPC protocol, ported from
//! `src/datastores/opentubex/protocol.js`.
//!
//! How Electron windows reach the datastore methods that OpenTubeX
//! added: each method is one table entry, from which this module
//! builds the window's proxy plan, the main process's dispatcher
//! lookup, and the mutations other windows apply. Requests carry the
//! method's arguments as an array, and the method's name as the
//! action. Upstream's own methods keep their `DBActions` and the
//! `case`s in `src/main/datastoreIpc.js`, which hand the other actions
//! to this module.
//!
//! Caller boundary: sending requests, running methods against a store,
//! broadcasting, and JSON parsing stay with the caller, which carries
//! each method's callbacks as its entry data. This module owns the
//! table shape and the pure decisions: argument trimming, dispatch
//! validation, sync-event routing, error serialization, and the stored
//! document date reviver. No JavaScript unit test covers this file
//! directly, so the tests below are derived from the branches of the
//! source.

/// The event other windows apply when a seen-marks setting merged
/// marks.
pub const SEEN_MARKS_SYNC_EVENT: &str = "mergeSeenMarks";

/// A method's action: its name, or one of upstream's `DBActions` for
/// the methods that must use those, such as full reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DatastoreAction {
    Name(String),
    Number(i64),
}

impl DatastoreAction {
    pub fn name(name: &str) -> Self {
        DatastoreAction::Name(name.to_string())
    }
}

/// One table entry. `data` carries the caller's callbacks for the
/// method (`send`, `options`, `parse`, `validate`, `run`, `broadcast`,
/// `seenMarks`, `reply`), which this module never calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatastoreMethod<D> {
    pub action: Option<DatastoreAction>,
    /// Whether the proxy leaves the method out, for requests the proxy
    /// sends itself.
    pub internal: bool,
    pub data: D,
}

impl<D> DatastoreMethod<D> {
    pub fn new(data: D) -> Self {
        Self {
            action: None,
            internal: false,
            data,
        }
    }
}

/// How another window applies an event: a store commit by name, or a
/// custom mutation the caller carries by id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncMutation {
    Commit(String),
    Custom(u64),
}

/// A datastore API table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatastoreApi<D> {
    /// Used in error messages.
    pub name: String,
    pub methods: Vec<(String, DatastoreMethod<D>)>,
    /// How other windows apply the events of these methods, by event.
    pub mutations: Vec<(DatastoreAction, SyncMutation)>,
    /// Action to method index. A repeated action keeps its first
    /// position with the last method, as a JavaScript `Map` does.
    by_action: Vec<(DatastoreAction, usize)>,
}

pub fn define_datastore_api<D>(
    name: &str,
    methods: Vec<(String, DatastoreMethod<D>)>,
    mutations: Vec<(DatastoreAction, SyncMutation)>,
) -> DatastoreApi<D> {
    let mut by_action: Vec<(DatastoreAction, usize)> = Vec::new();
    for (index, (method, entry)) in methods.iter().enumerate() {
        let action = entry
            .action
            .clone()
            .unwrap_or_else(|| DatastoreAction::name(method));
        match by_action.iter_mut().find(|(known, _)| *known == action) {
            Some(existing) => existing.1 = index,
            None => by_action.push((action, index)),
        }
    }
    DatastoreApi {
        name: name.to_string(),
        methods,
        mutations,
        by_action,
    }
}

impl<D> DatastoreApi<D> {
    /// The method an action dispatches to.
    pub fn method_for_action(
        &self,
        action: &DatastoreAction,
    ) -> Option<(&str, &DatastoreMethod<D>)> {
        let index = self
            .by_action
            .iter()
            .find(|(known, _)| known == action)
            .map(|(_, index)| *index)?;
        let (method, entry) = &self.methods[index];
        Some((method.as_str(), entry))
    }
}

/// A `TypeError` with its message, as `check` throws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatastoreTypeError(pub String);

/// Throws a `TypeError` with `message` unless `condition` holds.
pub fn check(condition: bool, message: &str) -> Result<(), DatastoreTypeError> {
    if condition {
        Ok(())
    } else {
        Err(DatastoreTypeError(message.to_string()))
    }
}

/// The arguments with trailing `undefined` values dropped, which the
/// caller models as `None`. Interior ones stay.
pub fn trim_args<T>(args: &[Option<T>]) -> &[Option<T>] {
    let mut length = args.len();
    while length > 0 && args[length - 1].is_none() {
        length -= 1;
    }
    &args[..length]
}

/// One method the window's proxy gains.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyMethod {
    pub method: String,
    pub action: DatastoreAction,
}

/// The methods to add to a proxy target: every non-internal method,
/// refusing a name the target already has, as installing the proxy
/// does.
pub fn proxy_methods<D>(
    api: &DatastoreApi<D>,
    existing: &[&str],
) -> Result<Vec<ProxyMethod>, String> {
    let mut planned = Vec::new();
    for (method, entry) in &api.methods {
        if entry.internal {
            continue;
        }
        if existing.contains(&method.as_str()) {
            return Err(format!("{}.{method} is defined twice", api.name));
        }
        planned.push(ProxyMethod {
            method: method.clone(),
            action: entry
                .action
                .clone()
                .unwrap_or_else(|| DatastoreAction::name(method)),
        });
    }
    Ok(planned)
}

/// The options a proxy request carries. The caller fills the rest from
/// the method's `options`; `args` is always set, marking the data as
/// the arguments of one of the methods here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SendOptions {
    /// Serialize the request in a worker first, for large payloads.
    pub in_worker: bool,
    /// Whether a full read replaces what the window shows.
    pub replaces_state: bool,
    /// Send the active data scope.
    pub scoped: bool,
    /// The arguments are already plain data that IPC may copy as they
    /// are, keeping `undefined` values that JSON would drop.
    pub raw: bool,
    /// The data is the arguments of one of the methods here.
    pub args: bool,
}

impl SendOptions {
    /// The options as the proxy sends them, with `args` marked.
    pub fn for_proxy_request(self) -> Self {
        Self { args: true, ..self }
    }
}

/// A request's arguments as they arrive: absent, an array, or anything
/// else, which dispatch refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchData<'a, T> {
    Undefined,
    Args(&'a [T]),
    Invalid,
}

/// A validated dispatch: the method to run and its arguments. The
/// caller validates, runs, broadcasts the change, forwards merged
/// seen marks, and replies, in that order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DispatchPlan<'a, T> {
    pub method: &'a str,
    pub args: &'a [T],
}

pub fn resolve_dispatch<'a, D, T>(
    api: &'a DatastoreApi<D>,
    action: Option<&DatastoreAction>,
    data: DispatchData<'a, T>,
) -> Result<DispatchPlan<'a, T>, DatastoreTypeError> {
    let found = action.and_then(|action| api.method_for_action(action));
    check(found.is_some(), &format!("invalid {} db action", api.name))?;
    let args = match data {
        DispatchData::Undefined => &[],
        DispatchData::Args(args) => args,
        DispatchData::Invalid => {
            return Err(DatastoreTypeError(format!(
                "invalid {} db arguments",
                api.name
            )))
        }
    };
    Ok(DispatchPlan {
        method: found.map(|(method, _)| method).unwrap_or_default(),
        args,
    })
}

/// What applying a sync event asks of the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncEventAction {
    /// The event is not one of the API's.
    NotOurs,
    /// Commit the mutation by name with the event's data.
    Commit(String),
    /// Run the custom mutation the caller carries by id.
    Custom(u64),
}

/// Applies a change of another window, when it is one of the API's
/// events.
pub fn apply_sync_event<D>(api: &DatastoreApi<D>, event: &DatastoreAction) -> SyncEventAction {
    match api
        .mutations
        .iter()
        .find(|(known, _)| known == event)
        .map(|(_, mutation)| mutation)
    {
        None => SyncEventAction::NotOurs,
        Some(SyncMutation::Commit(name)) => SyncEventAction::Commit(name.clone()),
        Some(SyncMutation::Custom(id)) => SyncEventAction::Custom(*id),
    }
}

/// An error as it crosses IPC. Electron passes on only the message of
/// errors that handlers throw.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SerializedError {
    pub name: String,
    pub message: String,
    pub code: Option<String>,
    pub error_type: Option<String>,
}

/// A thrown value as serialization reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThrownError {
    /// Not an object: its `String(error)` form.
    NonObject(String),
    Object {
        name: Option<String>,
        message: Option<String>,
        code: Option<String>,
        error_type: Option<String>,
        /// `String(error)`, for when the message is not a string.
        string_repr: String,
    },
}

pub fn serialize_datastore_error(error: &ThrownError) -> SerializedError {
    match error {
        ThrownError::NonObject(text) => SerializedError {
            name: "Error".to_string(),
            message: text.clone(),
            code: None,
            error_type: None,
        },
        ThrownError::Object {
            name,
            message,
            code,
            error_type,
            string_repr,
        } => SerializedError {
            name: name.clone().unwrap_or_else(|| "Error".to_string()),
            message: message.clone().unwrap_or_else(|| string_repr.clone()),
            code: code.clone(),
            error_type: error_type.clone(),
        },
    }
}

/// A field of a serialized error as it arrives: absent, or present
/// with a value the rebuild assigns as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorField {
    Undefined,
    Text(String),
    /// Present but not a string, such as `null` or a number, carried
    /// as its written form.
    Other(String),
}

/// An error rebuilt from its serialized form, so callers can check its
/// type. `kind` is the constructor name it rebuilds with; an unknown
/// name rebuilds as a plain `Error` keeping its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebuiltError {
    pub kind: String,
    pub name: String,
    pub message: String,
    pub code: Option<ErrorField>,
    pub error_type: Option<ErrorField>,
}

/// A plain object as the rebuild reads it. Anything else, including an
/// error of another realm, is not a plain object and rethrows as it
/// is, which the caller models by passing `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlainErrorObject {
    pub name: Option<String>,
    pub message: Option<String>,
    pub code: ErrorField,
    pub error_type: ErrorField,
}

const ERROR_TYPES: [&str; 7] = [
    "Error",
    "TypeError",
    "RangeError",
    "SyntaxError",
    "ReferenceError",
    "EvalError",
    "URIError",
];

#[allow(clippy::result_unit_err)]
/// Rebuilds an error from `serialize_datastore_error`. `Err(())` means
/// the original value rethrows unchanged.
pub fn rebuild_datastore_error(error: Option<&PlainErrorObject>) -> Result<RebuiltError, ()> {
    let error = error.ok_or(())?;
    let name = error.name.clone().ok_or(())?;
    let message = error.message.clone().ok_or(())?;
    let kind = if ERROR_TYPES.contains(&name.as_str()) {
        name.clone()
    } else {
        "Error".to_string()
    };
    let present = |field: &ErrorField| match field {
        ErrorField::Undefined => None,
        field => Some(field.clone()),
    };
    Ok(RebuiltError {
        kind,
        name,
        message,
        code: present(&error.code),
        error_type: present(&error.error_type),
    })
}

/// Whether a stored document's JSON text holds NeDB dates, which the
/// parse revives. Documents saved with dates keep them in
/// `{ "$$date": … }` form.
pub fn stored_document_has_dates(text: &str) -> bool {
    text.contains("\"$$date\"")
}

/// A value of a stored document, as far as the date reviver reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredValue {
    /// Any value the reviver leaves alone, in its written form.
    Other(String),
    /// An object, by its fields.
    Object(Vec<(String, StoredValue)>),
    /// A revived date, from the value `$$date` held.
    Date(String),
}

/// The reviver `parseStoredDocument` parses with, applied bottom-up as
/// `JSON.parse` does: a `$$date` field becomes a date, and an object
/// holding one becomes that date.
pub fn revive_stored_value(key: &str, value: StoredValue) -> StoredValue {
    if key == "$$date" {
        return match value {
            StoredValue::Other(text) => StoredValue::Date(text),
            StoredValue::Date(text) => StoredValue::Date(text),
            StoredValue::Object(_) => StoredValue::Date("Invalid Date".to_string()),
        };
    }
    if let StoredValue::Object(fields) = &value {
        if let Some((_, date)) = fields.iter().find(|(name, _)| name == "$$date") {
            return date.clone();
        }
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api() -> DatastoreApi<&'static str> {
        define_datastore_api(
            "history",
            vec![
                ("find".to_string(), DatastoreMethod::new("find")),
                (
                    "findAll".to_string(),
                    DatastoreMethod {
                        action: Some(DatastoreAction::Number(3)),
                        internal: false,
                        data: "findAll",
                    },
                ),
                (
                    "syncSeenMarks".to_string(),
                    DatastoreMethod {
                        action: None,
                        internal: true,
                        data: "syncSeenMarks",
                    },
                ),
            ],
            vec![
                (
                    DatastoreAction::name("insert"),
                    SyncMutation::Commit("addHistory".to_string()),
                ),
                (DatastoreAction::Number(7), SyncMutation::Custom(1)),
            ],
        )
    }

    #[test]
    fn actions_dispatch_by_name_or_number() {
        let api = api();
        assert_eq!(
            api.method_for_action(&DatastoreAction::name("find"))
                .map(|(method, _)| method),
            Some("find")
        );
        assert_eq!(
            api.method_for_action(&DatastoreAction::Number(3))
                .map(|(method, _)| method),
            Some("findAll")
        );
        // A method with a numeric action does not answer to its name.
        assert!(api
            .method_for_action(&DatastoreAction::name("findAll"))
            .is_none());
        assert!(api
            .method_for_action(&DatastoreAction::name("missing"))
            .is_none());
    }

    #[test]
    fn a_repeated_action_dispatches_to_the_last_method() {
        let api = define_datastore_api(
            "test",
            vec![
                ("first".to_string(), DatastoreMethod::new(1)),
                (
                    "second".to_string(),
                    DatastoreMethod {
                        action: Some(DatastoreAction::name("first")),
                        internal: false,
                        data: 2,
                    },
                ),
            ],
            Vec::new(),
        );
        assert_eq!(
            api.method_for_action(&DatastoreAction::name("first"))
                .map(|(method, entry)| (method, entry.data)),
            Some(("second", 2))
        );
    }

    #[test]
    fn check_throws_a_type_error() {
        assert_eq!(check(true, "nope"), Ok(()));
        assert_eq!(
            check(false, "invalid history db action"),
            Err(DatastoreTypeError("invalid history db action".to_string()))
        );
    }

    #[test]
    fn trailing_undefined_arguments_trim() {
        let args = [Some(1), None, Some(2), None, None];
        assert_eq!(trim_args(&args), &[Some(1), None, Some(2)]);
        let all_undefined: [Option<i32>; 2] = [None, None];
        assert_eq!(trim_args(&all_undefined), &[] as &[Option<i32>]);
        assert_eq!(trim_args::<i32>(&[]), &[] as &[Option<i32>]);
    }

    #[test]
    fn the_proxy_skips_internal_methods() {
        let api = api();
        assert_eq!(
            proxy_methods(&api, &[]),
            Ok(vec![
                ProxyMethod {
                    method: "find".to_string(),
                    action: DatastoreAction::name("find"),
                },
                ProxyMethod {
                    method: "findAll".to_string(),
                    action: DatastoreAction::Number(3),
                },
            ])
        );
        assert_eq!(
            proxy_methods(&api, &["find"]),
            Err("history.find is defined twice".to_string())
        );
        // An internal method's name on the target is no clash.
        assert!(proxy_methods(&api, &["syncSeenMarks"]).is_ok());
        assert!(SendOptions::default().for_proxy_request().args);
    }

    #[test]
    fn dispatch_validates_action_and_arguments() {
        let api = api();
        let args = [1, 2];
        let plan = resolve_dispatch(
            &api,
            Some(&DatastoreAction::name("find")),
            DispatchData::Args(&args),
        )
        .unwrap();
        assert_eq!(plan.method, "find");
        assert_eq!(plan.args, &[1, 2]);
        // Absent data is an empty argument list.
        let plan = resolve_dispatch::<_, i32>(
            &api,
            Some(&DatastoreAction::Number(3)),
            DispatchData::Undefined,
        )
        .unwrap();
        assert_eq!(plan.method, "findAll");
        assert!(plan.args.is_empty());

        assert_eq!(
            resolve_dispatch::<_, i32>(&api, None, DispatchData::Undefined),
            Err(DatastoreTypeError("invalid history db action".to_string()))
        );
        assert_eq!(
            resolve_dispatch::<_, i32>(
                &api,
                Some(&DatastoreAction::name("missing")),
                DispatchData::Undefined
            ),
            Err(DatastoreTypeError("invalid history db action".to_string()))
        );
        assert_eq!(
            resolve_dispatch::<_, i32>(
                &api,
                Some(&DatastoreAction::name("find")),
                DispatchData::Invalid
            ),
            Err(DatastoreTypeError(
                "invalid history db arguments".to_string()
            ))
        );
    }

    #[test]
    fn sync_events_route_to_mutations() {
        let api = api();
        assert_eq!(
            apply_sync_event(&api, &DatastoreAction::name("insert")),
            SyncEventAction::Commit("addHistory".to_string())
        );
        assert_eq!(
            apply_sync_event(&api, &DatastoreAction::Number(7)),
            SyncEventAction::Custom(1)
        );
        assert_eq!(
            apply_sync_event(&api, &DatastoreAction::name(SEEN_MARKS_SYNC_EVENT)),
            SyncEventAction::NotOurs
        );
    }

    #[test]
    fn errors_serialize_for_ipc() {
        assert_eq!(
            serialize_datastore_error(&ThrownError::NonObject("boom".to_string())),
            SerializedError {
                name: "Error".to_string(),
                message: "boom".to_string(),
                code: None,
                error_type: None,
            }
        );
        assert_eq!(
            serialize_datastore_error(&ThrownError::Object {
                name: Some("TypeError".to_string()),
                message: Some("bad args".to_string()),
                code: Some("E_BAD".to_string()),
                error_type: None,
                string_repr: "TypeError: bad args".to_string(),
            }),
            SerializedError {
                name: "TypeError".to_string(),
                message: "bad args".to_string(),
                code: Some("E_BAD".to_string()),
                error_type: None,
            }
        );
        // Non-string fields fall back, and only string codes cross.
        assert_eq!(
            serialize_datastore_error(&ThrownError::Object {
                name: None,
                message: None,
                code: None,
                error_type: Some("quota".to_string()),
                string_repr: "[object Object]".to_string(),
            }),
            SerializedError {
                name: "Error".to_string(),
                message: "[object Object]".to_string(),
                code: None,
                error_type: Some("quota".to_string()),
            }
        );
    }

    #[test]
    fn errors_rebuild_with_their_type() {
        let plain = |name: &str, code: ErrorField| PlainErrorObject {
            name: Some(name.to_string()),
            message: Some("bad args".to_string()),
            code,
            error_type: ErrorField::Undefined,
        };
        let rebuilt =
            rebuild_datastore_error(Some(&plain("TypeError", ErrorField::Text("E_BAD".into()))))
                .unwrap();
        assert_eq!(rebuilt.kind, "TypeError");
        assert_eq!(rebuilt.name, "TypeError");
        assert_eq!(rebuilt.code, Some(ErrorField::Text("E_BAD".to_string())));
        assert_eq!(rebuilt.error_type, None);
        // An unknown name rebuilds as a plain Error keeping its name,
        // and a present non-string code is assigned as it is.
        let rebuilt =
            rebuild_datastore_error(Some(&plain("QuotaError", ErrorField::Other("null".into()))))
                .unwrap();
        assert_eq!(rebuilt.kind, "Error");
        assert_eq!(rebuilt.name, "QuotaError");
        assert_eq!(rebuilt.code, Some(ErrorField::Other("null".to_string())));
        // Anything that is not a plain serialized error rethrows.
        assert_eq!(rebuild_datastore_error(None), Err(()));
        let mut nameless = plain("Error", ErrorField::Undefined);
        nameless.name = None;
        assert_eq!(rebuild_datastore_error(Some(&nameless)), Err(()));
        let mut messageless = plain("Error", ErrorField::Undefined);
        messageless.message = None;
        assert_eq!(rebuild_datastore_error(Some(&messageless)), Err(()));
    }

    #[test]
    fn stored_dates_revive() {
        assert!(stored_document_has_dates(
            "{\"createdAt\":{\"$$date\":123}}"
        ));
        assert!(!stored_document_has_dates("{\"createdAt\":123}"));
        // Bottom-up: the field becomes a date, then its object does.
        let date = revive_stored_value("$$date", StoredValue::Other("123".to_string()));
        assert_eq!(date, StoredValue::Date("123".to_string()));
        let created = revive_stored_value(
            "createdAt",
            StoredValue::Object(vec![("$$date".to_string(), date)]),
        );
        assert_eq!(created, StoredValue::Date("123".to_string()));
        // Other values and objects pass through.
        assert_eq!(
            revive_stored_value("title", StoredValue::Other("x".to_string())),
            StoredValue::Other("x".to_string())
        );
        let object = StoredValue::Object(vec![(
            "title".to_string(),
            StoredValue::Other("x".to_string()),
        )]);
        assert_eq!(revive_stored_value("", object.clone()), object);
    }
}
