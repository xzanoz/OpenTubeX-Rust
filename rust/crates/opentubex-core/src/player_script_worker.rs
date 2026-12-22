//! Port of the message gate of
//! `src/renderer/helpers/api/player-script-worker.js`.
//!
//! Caller boundary: the caller owns the dedicated worker and its message
//! channel. A dedicated worker receives messages only through its owner's
//! `Worker` object, and the interpreted code has no access to this worker
//! or its channel. The caller evaluates accepted code with
//! `evaluatePlayerCode` from `player-script-runtime.js` and posts the
//! reply back; this module only decides whether a message is a request at
//! all, and shapes the reply.

/// A JavaScript value as far as the gate can tell. `Other` covers objects,
/// arrays, symbols, bigints and functions: anything that is neither a
/// number nor a string.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JsValue<'a> {
    Null,
    Undefined,
    Bool(bool),
    Number(f64),
    String(&'a str),
    Other,
}

/// The `data` of a message event.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MessageData<'a> {
    /// Falsy data: `null`, `undefined`, `false`, `0`, `NaN` or `''`, which
    /// the original's `!data` rejects outright.
    Falsy,
    /// Truthy non-object data, such as a string or a number: reading
    /// `.id` and `.code` gives `undefined`, so the gate rejects it.
    NonObject,
    /// An object with `id` and `code` fields, either possibly missing.
    Object { id: JsValue<'a>, code: JsValue<'a> },
}

/// A request the worker should evaluate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Request<'a> {
    /// Kept as `f64` so a `-0` id round-trips exactly, as it does through
    /// `postMessage`.
    pub id: f64,
    pub code: &'a str,
}

/// `Number.isSafeInteger`: an integer within ±(2^53 − 1). Non-numbers,
/// fractions, `NaN` and infinities are not safe integers.
pub fn is_safe_integer(value: JsValue<'_>) -> bool {
    match value {
        JsValue::Number(number) => {
            number.is_finite() && number.fract() == 0.0 && number.abs() <= 9_007_199_254_740_991.0
        }
        _ => false,
    }
}

/// The handler's guard: `if (!data || !Number.isSafeInteger(data.id) ||
/// typeof data.code !== 'string') return`. Rejected messages get no reply.
pub fn accept(data: MessageData<'_>) -> Option<Request<'_>> {
    let MessageData::Object { id, code } = data else {
        return None;
    };
    if !is_safe_integer(id) {
        return None;
    }
    let (JsValue::Number(id), JsValue::String(code)) = (id, code) else {
        return None;
    };
    Some(Request { id, code })
}

/// The success reply `{ id, result }`. The result value is whatever
/// evaluating the code returned, carried through untouched.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SuccessReply<T> {
    pub id: f64,
    pub result: T,
}

/// The failure reply `{ id, error }`, where the original posts
/// `String(error)`. The caller formats the thrown value; an `Error`
/// stringifies to `"<name>: <message>"`.
#[derive(Debug, Clone, PartialEq)]
pub struct ErrorReply {
    pub id: f64,
    pub error: String,
}

pub fn success_reply<T>(request: Request<'_>, result: T) -> SuccessReply<T> {
    SuccessReply {
        id: request.id,
        result,
    }
}

pub fn error_reply(request: Request<'_>, error: String) -> ErrorReply {
    ErrorReply {
        id: request.id,
        error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object<'a>(id: JsValue<'a>, code: JsValue<'a>) -> MessageData<'a> {
        MessageData::Object { id, code }
    }

    #[test]
    fn accepts_safe_integer_id_and_string_code() {
        let request = accept(object(JsValue::Number(7.0), JsValue::String("1 + 1"))).unwrap();
        assert_eq!(request.id, 7.0);
        assert_eq!(request.code, "1 + 1");
        // Empty code is still a string.
        assert!(accept(object(JsValue::Number(0.0), JsValue::String(""))).is_some());
    }

    #[test]
    fn safe_integer_bounds() {
        assert!(is_safe_integer(JsValue::Number(9_007_199_254_740_991.0)));
        assert!(is_safe_integer(JsValue::Number(-9_007_199_254_740_991.0)));
        // 2^53 is an integer but not a safe one.
        assert!(!is_safe_integer(JsValue::Number(9_007_199_254_740_992.0)));
        assert!(!is_safe_integer(JsValue::Number(-9_007_199_254_740_992.0)));
    }

    #[test]
    fn rejects_fractional_and_non_finite_ids() {
        for id in [1.5, -0.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                accept(object(JsValue::Number(id), JsValue::String("x"))),
                None,
                "id {id}"
            );
        }
    }

    #[test]
    fn negative_zero_id_is_safe_and_preserved() {
        let request = accept(object(JsValue::Number(-0.0), JsValue::String("x"))).unwrap();
        assert_eq!(request.id, 0.0);
        assert!(request.id.is_sign_negative());
    }

    #[test]
    fn rejects_non_number_ids() {
        for id in [
            JsValue::String("7"),
            JsValue::Bool(true),
            JsValue::Null,
            JsValue::Undefined,
            JsValue::Other,
        ] {
            assert_eq!(accept(object(id, JsValue::String("x"))), None, "id {id:?}");
        }
    }

    #[test]
    fn rejects_non_string_code() {
        for code in [
            JsValue::Number(1.0),
            JsValue::Bool(false),
            JsValue::Null,
            JsValue::Undefined,
            JsValue::Other,
        ] {
            assert_eq!(
                accept(object(JsValue::Number(1.0), code)),
                None,
                "code {code:?}"
            );
        }
    }

    #[test]
    fn rejects_falsy_and_non_object_data() {
        assert_eq!(accept(MessageData::Falsy), None);
        assert_eq!(accept(MessageData::NonObject), None);
    }

    #[test]
    fn replies_carry_the_request_id() {
        let request = accept(object(JsValue::Number(42.0), JsValue::String("x"))).unwrap();
        let success = success_reply(request, "done");
        assert_eq!(success.id, 42.0);
        assert_eq!(success.result, "done");
        let error = error_reply(request, "Error: boom".to_owned());
        assert_eq!(error.id, 42.0);
        assert_eq!(error.error, "Error: boom");
    }
}
