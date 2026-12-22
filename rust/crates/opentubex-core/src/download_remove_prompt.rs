//! Port of the pure decisions in
//! `src/renderer/components/DownloadRemovePrompt/DownloadRemovePrompt.vue`.
//! There is no JavaScript unit test for this component, so the tests
//! below follow the branches of the source instead.
//!
//! Caller boundary: Vue rendering, i18n (including interpolating the
//! download's title into the extra label), `ytDlpRemoveDownload`,
//! refreshing the download records, committing `removeYtDlpDownload`
//! to the store, and showing the toast stay with the caller.

/// Translation key of the prompt's label on every platform.
pub const LABEL_KEY: &str = "Downloads.Remove File Confirmation";
/// Translation key of the cancel option.
pub const CANCEL_KEY: &str = "Cancel";
/// Event emitted to close the prompt, before anything else happens.
pub const CLOSE_EVENT: &str = "close";

/// One option of the prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PromptOption {
    /// Value handed back when the option is chosen.
    pub value: &'static str,
    /// Translation key of the option's name.
    pub name_key: &'static str,
    /// The option's icon.
    pub icon: (&'static str, &'static str),
}

/// The prompt as configured for one platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemovePrompt {
    /// Translation key of the extra label (the caller interpolates
    /// the download's title).
    pub extra_label_key: &'static str,
    pub options: Vec<PromptOption>,
    /// The prompt sizes itself to its content on every platform.
    pub autosize: bool,
    /// Capacitor marks the first (only destructive) option.
    pub is_first_option_destructive: bool,
    /// Desktop counts its two destructive options instead.
    pub destructive_option_count: Option<u32>,
}

/// The remove prompt. Android and iOS have no trash, so Capacitor
/// offers only permanent removal; desktop systems have a trash, which
/// deleting permanently skips.
pub fn remove_prompt(is_capacitor: bool) -> RemovePrompt {
    if is_capacitor {
        RemovePrompt {
            extra_label_key: "Downloads.Remove File Permanently Warning",
            options: vec![
                PromptOption {
                    value: "permanent",
                    name_key: "Downloads.Remove File",
                    icon: ("fas", "trash"),
                },
                PromptOption {
                    value: "cancel",
                    name_key: CANCEL_KEY,
                    icon: ("fas", "xmark"),
                },
            ],
            autosize: true,
            is_first_option_destructive: true,
            destructive_option_count: None,
        }
    } else {
        RemovePrompt {
            extra_label_key: "Downloads.Remove File Choice",
            options: vec![
                PromptOption {
                    value: "trash",
                    name_key: "Downloads.Move to Trash",
                    icon: ("fas", "trash"),
                },
                PromptOption {
                    value: "permanent",
                    name_key: "Downloads.Delete Permanently",
                    icon: ("fas", "delete-forever"),
                },
                PromptOption {
                    value: "cancel",
                    name_key: CANCEL_KEY,
                    icon: ("fas", "xmark"),
                },
            ],
            autosize: true,
            is_first_option_destructive: false,
            destructive_option_count: Some(2),
        }
    }
}

/// What choosing an option does. The caller emits `close` first either
/// way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoveChoice {
    /// Remove the download, permanently or to the trash.
    Remove { permanent: bool },
    /// Cancel (or a dismissed prompt): nothing further happens.
    Ignore,
}

/// The choice for a chosen option value (`None` mirrors a dismissed
/// prompt's `null`).
pub fn remove_choice(option: Option<&str>) -> RemoveChoice {
    match option {
        Some("trash") => RemoveChoice::Remove { permanent: false },
        Some("permanent") => RemoveChoice::Remove { permanent: true },
        _ => RemoveChoice::Ignore,
    }
}

/// What follows the caller's removal attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoveOutcome {
    /// Removed: drop the download from the store.
    RemoveRecord,
    /// Not removed: toast this translation key with this icon.
    Toast {
        message_key: &'static str,
        icon: (&'static str, &'static str),
    },
}

/// The outcome of a removal attempt. On failure the caller refreshes
/// the records and passes the download's refreshed availability
/// (`None` when the record is gone); files that remain mean the
/// removal failed, anything else that the file was not found.
pub fn remove_outcome(removed: bool, refreshed_availability: Option<&str>) -> RemoveOutcome {
    if removed {
        return RemoveOutcome::RemoveRecord;
    }
    let files_remain = matches!(refreshed_availability, Some("available" | "partial"));
    RemoveOutcome::Toast {
        message_key: if files_remain {
            "Downloads.Remove File Failed"
        } else {
            "Downloads.File Not Found"
        },
        icon: ("fas", "circle-exclamation"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacitor_offers_only_permanent_removal() {
        let prompt = remove_prompt(true);
        assert_eq!(
            prompt.extra_label_key,
            "Downloads.Remove File Permanently Warning"
        );
        let values: Vec<_> = prompt.options.iter().map(|option| option.value).collect();
        assert_eq!(values, ["permanent", "cancel"]);
        assert!(prompt.autosize);
        assert!(prompt.is_first_option_destructive);
        assert_eq!(prompt.destructive_option_count, None);
    }

    #[test]
    fn desktop_offers_trash_before_permanent() {
        let prompt = remove_prompt(false);
        assert_eq!(prompt.extra_label_key, "Downloads.Remove File Choice");
        let values: Vec<_> = prompt.options.iter().map(|option| option.value).collect();
        assert_eq!(values, ["trash", "permanent", "cancel"]);
        assert_eq!(prompt.options[1].icon, ("fas", "delete-forever"));
        assert!(prompt.autosize);
        assert!(!prompt.is_first_option_destructive);
        assert_eq!(prompt.destructive_option_count, Some(2));
    }

    #[test]
    fn only_trash_and_permanent_remove() {
        assert_eq!(
            remove_choice(Some("trash")),
            RemoveChoice::Remove { permanent: false }
        );
        assert_eq!(
            remove_choice(Some("permanent")),
            RemoveChoice::Remove { permanent: true }
        );
        assert_eq!(remove_choice(Some("cancel")), RemoveChoice::Ignore);
        assert_eq!(remove_choice(None), RemoveChoice::Ignore);
    }

    #[test]
    fn successful_removal_drops_the_record() {
        assert_eq!(remove_outcome(true, None), RemoveOutcome::RemoveRecord);
        assert_eq!(
            remove_outcome(true, Some("available")),
            RemoveOutcome::RemoveRecord
        );
    }

    #[test]
    fn remaining_files_mean_the_removal_failed() {
        for availability in ["available", "partial"] {
            assert_eq!(
                remove_outcome(false, Some(availability)),
                RemoveOutcome::Toast {
                    message_key: "Downloads.Remove File Failed",
                    icon: ("fas", "circle-exclamation"),
                }
            );
        }
    }

    #[test]
    fn gone_files_mean_not_found() {
        for availability in [None, Some("missing"), Some("")] {
            assert_eq!(
                remove_outcome(false, availability),
                RemoveOutcome::Toast {
                    message_key: "Downloads.File Not Found",
                    icon: ("fas", "circle-exclamation"),
                }
            );
        }
    }
}
