//! Port of the pure logic in `src/datastores/handlers/electron.js`:
//! `plainCopy`/`toPlain` (stripping Vue reactivity proxies and anything
//! JSON would change before Electron IPC), `stringifyArgs` joining, and
//! the `createSender` send-now-or-queue decision with each datastore
//! sender's ordered/scoped flags.
//!
//! Caller boundary: values arrive as [`JsValue`], which keeps the cases
//! the original distinguishes (proxies, non-plain prototypes, `toJSON`,
//! functions, bigints, symbols, `undefined`). Sharing is not preserved:
//! the original shares every plain part with its input and copies only
//! along changed paths, while this port returns an owned copy with the
//! same contents. IPC, worker stringification, data-scope lookup, and
//! error rebuilding stay with the caller. There is no JS unit test for
//! this module; the tests below come from the source branches.

/// A JavaScript value as `plainCopy` distinguishes it.
#[derive(Clone, Debug, PartialEq)]
pub enum JsValue {
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsValue>),
    /// A plain object (`Object.prototype` or `null` prototype, no
    /// `toJSON`), keys in `Object.keys` order.
    Object(Vec<(String, JsValue)>),
    /// A Vue reactivity proxy around the value; the original unwraps it
    /// with `toRaw` before looking inside.
    Proxy(Box<JsValue>),
    /// Anything with another prototype (dates, class instances, maps):
    /// only JSON turns it into plain data.
    NonPlainObject,
    /// A plain object with a `toJSON` function.
    ObjectWithToJson,
    Function,
    BigInt,
    Symbol,
}

/// `plainCopy`: `data` without reactivity proxies, or `None` (the
/// original's `NOT_PLAIN`) when it holds anything that JSON would change,
/// such as dates, functions, `undefined` in arrays or numbers that are
/// not finite. Keys whose value is `undefined` are left out, as JSON
/// does.
pub fn plain_copy(data: &JsValue) -> Option<JsValue> {
    match data {
        JsValue::Number(number) => {
            if number.is_finite() {
                Some(data.clone())
            } else {
                None
            }
        }
        JsValue::Undefined | JsValue::Null | JsValue::Bool(_) | JsValue::String(_) => {
            Some(data.clone())
        }
        JsValue::Function | JsValue::BigInt | JsValue::Symbol => None,
        JsValue::Proxy(raw) => plain_copy(raw),
        JsValue::Array(items) => {
            let mut copied = Vec::with_capacity(items.len());
            for item in items {
                if matches!(item, JsValue::Undefined) {
                    return None;
                }
                copied.push(plain_copy(item)?);
            }
            Some(JsValue::Array(copied))
        }
        JsValue::Object(entries) => {
            let mut copied = Vec::with_capacity(entries.len());
            for (key, value) in entries {
                if matches!(value, JsValue::Undefined) {
                    continue;
                }
                copied.push((key.clone(), plain_copy(value)?));
            }
            Some(JsValue::Object(copied))
        }
        JsValue::NonPlainObject | JsValue::ObjectWithToJson => None,
    }
}

/// What `toPlain` does with a payload.
#[derive(Clone, Debug, PartialEq)]
pub enum ToPlain {
    /// `undefined` passes through as `undefined`.
    Undefined,
    /// Plain data. `copy` mirrors the original's `structuredClone` for
    /// data sent later, as callers can change it in the meantime; data
    /// sent right away skips the copy because the context bridge copies
    /// it when it is sent.
    Plain { value: JsValue, copy: bool },
    /// Not plain: the caller runs the JSON round trip
    /// (`JSON.parse(JSON.stringify(data))`).
    JsonRoundTrip,
}

/// `toPlain`: datastore payloads are plain JSON documents, so reactivity
/// is stripped once here at the process boundary instead of in every
/// caller. Plain data skips the JSON round trip, which copies large
/// payloads twice.
pub fn to_plain(data: &JsValue, copy: bool) -> ToPlain {
    if matches!(data, JsValue::Undefined) {
        return ToPlain::Undefined;
    }
    match plain_copy(data) {
        Some(value) => ToPlain::Plain { value, copy },
        None => ToPlain::JsonRoundTrip,
    }
}

/// `stringifyArgs`'s join: each argument serialized in the worker on its
/// own, which transfers large documents and lists in chunks; a part the
/// worker returned nothing for (`part ?? 'null'`) becomes `null`.
pub fn join_stringified_args(parts: &[Option<String>]) -> String {
    let joined: Vec<&str> = parts
        .iter()
        .map(|part| part.as_deref().unwrap_or("null"))
        .collect();
    format!("[{}]", joined.join(","))
}

/// How a sender's payload is prepared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SenderPayload {
    /// Sent as-is (`raw`).
    Raw,
    /// Through `toPlain`; `copy` for data sent later.
    Plain { copy: bool },
    /// Serialized as JSON text in a worker (`inWorker`).
    WorkerStringify,
    /// Each argument serialized in the worker on its own (`inWorker`
    /// with `args`).
    WorkerStringifyArgs,
}

/// The `createSender` decision for one request.
#[derive(Clone, Debug, PartialEq)]
pub struct SenderPlan {
    /// Sent right away, so the context bridge copies the data without an
    /// extra structuredClone; otherwise it waits for earlier ordered
    /// requests and/or worker serialization.
    pub immediate: bool,
    pub payload: SenderPayload,
    /// The data scope active when the request was made, for scoped
    /// requests; `None` otherwise.
    pub scope: Option<String>,
    /// `serialized` in the invoke options: the payload is JSON text.
    pub serialized: bool,
    /// Whether this request joins the ordered chain (`pendingOrdered`
    /// grows until it has been sent).
    pub joins_ordered_chain: bool,
}

/// One `createSender` call. `pending_ordered` is how many ordered
/// requests are still being prepared; `active_scope` is the caller's
/// `getDataScope()` result, read only for scoped requests.
#[allow(clippy::too_many_arguments)]
pub fn sender_plan(
    ordered: bool,
    scoped: bool,
    pending_ordered: usize,
    in_worker: bool,
    raw: bool,
    args: bool,
    scoped_request: Option<bool>,
    active_scope: Option<String>,
) -> SenderPlan {
    let scoped_request = scoped_request.unwrap_or(scoped);
    let scope = if scoped_request { active_scope } else { None };
    // Ordered datastores send requests in call order, even while an
    // earlier large payload is still being serialized in a worker, so it
    // cannot overwrite a later write.
    let immediate = !in_worker && (!ordered || pending_ordered == 0);
    let payload = if in_worker {
        if args {
            SenderPayload::WorkerStringifyArgs
        } else {
            SenderPayload::WorkerStringify
        }
    } else if raw {
        SenderPayload::Raw
    } else {
        // Sent after earlier requests, so it takes a copy.
        SenderPayload::Plain { copy: !immediate }
    };
    SenderPlan {
        immediate,
        payload,
        scope,
        serialized: in_worker,
        joins_ordered_chain: ordered && !immediate,
    }
}

/// One datastore sender: the `window.ftElectron` method it calls and its
/// `createSender` flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DatastoreSender {
    pub electron_method: &'static str,
    pub ordered: bool,
    pub scoped: bool,
}

/// Every `createSender` in the module, in source order. History and
/// playlists are ordered and scoped; watch stats, recommendations, search
/// history, and comment pins are scoped only.
pub const DATASTORE_SENDERS: &[DatastoreSender] = &[
    DatastoreSender {
        electron_method: "dbSettings",
        ordered: false,
        scoped: false,
    },
    DatastoreSender {
        electron_method: "dbHistory",
        ordered: true,
        scoped: true,
    },
    DatastoreSender {
        electron_method: "dbWatchStats",
        ordered: false,
        scoped: true,
    },
    DatastoreSender {
        electron_method: "dbRecommendations",
        ordered: false,
        scoped: true,
    },
    DatastoreSender {
        electron_method: "dbProfiles",
        ordered: false,
        scoped: false,
    },
    DatastoreSender {
        electron_method: "dbPlaylists",
        ordered: true,
        scoped: true,
    },
    DatastoreSender {
        electron_method: "dbSearchHistory",
        ordered: false,
        scoped: true,
    },
    DatastoreSender {
        electron_method: "dbSubscriptionCache",
        ordered: false,
        scoped: false,
    },
    DatastoreSender {
        electron_method: "dbFeedCache",
        ordered: false,
        scoped: false,
    },
    DatastoreSender {
        electron_method: "dbChannelIndex",
        ordered: false,
        scoped: false,
    },
    DatastoreSender {
        electron_method: "dbCommentPins",
        ordered: false,
        scoped: true,
    },
    DatastoreSender {
        electron_method: "dbAccountRatings",
        ordered: false,
        scoped: false,
    },
];

#[cfg(test)]
mod tests {
    use super::JsValue::*;
    use super::*;

    fn object(entries: Vec<(&str, JsValue)>) -> JsValue {
        Object(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    #[test]
    fn plain_scalars_pass_through() {
        for value in [
            Undefined,
            Null,
            Bool(true),
            Number(1.5),
            String("x".to_string()),
        ] {
            assert_eq!(plain_copy(&value), Some(value));
        }
        assert_eq!(plain_copy(&Number(f64::NAN)), None);
        assert_eq!(plain_copy(&Number(f64::INFINITY)), None);
        assert_eq!(plain_copy(&Function), None);
        assert_eq!(plain_copy(&BigInt), None);
        assert_eq!(plain_copy(&Symbol), None);
    }

    #[test]
    fn plain_containers_drop_undefined_keys_only() {
        let data = object(vec![
            ("keep", Number(1.0)),
            ("drop", Undefined),
            (
                "nested",
                Array(vec![object(vec![("a", Bool(false)), ("b", Undefined)])]),
            ),
        ]);
        assert_eq!(
            plain_copy(&data),
            Some(object(vec![
                ("keep", Number(1.0)),
                ("nested", Array(vec![object(vec![("a", Bool(false))])])),
            ]))
        );
        // Undefined in an array is something JSON would change.
        assert_eq!(plain_copy(&Array(vec![Undefined])), None);
        assert_eq!(plain_copy(&object(vec![("when", NonPlainObject)])), None);
        assert_eq!(plain_copy(&ObjectWithToJson), None);
        assert_eq!(plain_copy(&Array(vec![Number(f64::NEG_INFINITY)])), None);
    }

    #[test]
    fn proxies_are_unwrapped() {
        let data = Proxy(Box::new(object(vec![(
            "items",
            Proxy(Box::new(Array(vec![Proxy(Box::new(Number(2.0)))]))),
        )])));
        assert_eq!(
            plain_copy(&data),
            Some(object(vec![("items", Array(vec![Number(2.0)]))]))
        );
        assert_eq!(plain_copy(&Proxy(Box::new(Function))), None);
    }

    #[test]
    fn to_plain_outcomes() {
        assert_eq!(to_plain(&Undefined, false), ToPlain::Undefined);
        assert_eq!(to_plain(&Undefined, true), ToPlain::Undefined);
        assert_eq!(
            to_plain(&Number(1.0), false),
            ToPlain::Plain {
                value: Number(1.0),
                copy: false
            }
        );
        assert_eq!(
            to_plain(&Number(1.0), true),
            ToPlain::Plain {
                value: Number(1.0),
                copy: true
            }
        );
        assert_eq!(to_plain(&NonPlainObject, false), ToPlain::JsonRoundTrip);
    }

    #[test]
    fn stringified_args_join_with_nulls() {
        assert_eq!(join_stringified_args(&[]), "[]");
        assert_eq!(
            join_stringified_args(&[Some("1".to_string()), None, Some("\"a\"".to_string())]),
            "[1,null,\"a\"]"
        );
    }

    #[test]
    fn sender_sends_right_away_when_nothing_is_pending() {
        let plan = sender_plan(false, false, 0, false, false, false, None, None);
        assert!(plan.immediate);
        assert_eq!(plan.payload, SenderPayload::Plain { copy: false });
        assert_eq!(plan.scope, None);
        assert!(!plan.serialized);
        assert!(!plan.joins_ordered_chain);
        // Ordered but idle also sends right away.
        let plan = sender_plan(true, true, 0, false, false, false, None, Some("p".into()));
        assert!(plan.immediate);
        assert_eq!(plan.scope.as_deref(), Some("p"));
        // Raw payloads skip toPlain entirely.
        let plan = sender_plan(false, false, 0, false, true, false, None, None);
        assert_eq!(plan.payload, SenderPayload::Raw);
    }

    #[test]
    fn sender_queues_behind_ordered_requests_and_workers() {
        let plan = sender_plan(true, true, 2, false, false, false, None, Some("p".into()));
        assert!(!plan.immediate);
        assert_eq!(plan.payload, SenderPayload::Plain { copy: true });
        assert!(plan.joins_ordered_chain);
        // Worker serialization always defers, ordered or not.
        let plan = sender_plan(false, false, 0, true, false, false, None, None);
        assert!(!plan.immediate);
        assert_eq!(plan.payload, SenderPayload::WorkerStringify);
        assert!(plan.serialized);
        assert!(!plan.joins_ordered_chain);
        let plan = sender_plan(true, false, 0, true, false, true, None, None);
        assert_eq!(plan.payload, SenderPayload::WorkerStringifyArgs);
        assert!(plan.joins_ordered_chain);
        // A per-request scoped override beats the sender default.
        let plan = sender_plan(
            false,
            true,
            0,
            false,
            false,
            false,
            Some(false),
            Some("p".into()),
        );
        assert_eq!(plan.scope, None);
        let plan = sender_plan(
            false,
            false,
            0,
            false,
            false,
            false,
            Some(true),
            Some("p".into()),
        );
        assert_eq!(plan.scope.as_deref(), Some("p"));
    }

    #[test]
    fn sender_registry_flags() {
        let history = DATASTORE_SENDERS
            .iter()
            .find(|sender| sender.electron_method == "dbHistory")
            .expect("history sender");
        assert!(history.ordered && history.scoped);
        assert_eq!(DATASTORE_SENDERS.len(), 12);
        assert_eq!(
            DATASTORE_SENDERS
                .iter()
                .filter(|sender| sender.ordered)
                .count(),
            2
        );
        assert_eq!(
            DATASTORE_SENDERS
                .iter()
                .filter(|sender| sender.scoped)
                .count(),
            6
        );
    }
}
