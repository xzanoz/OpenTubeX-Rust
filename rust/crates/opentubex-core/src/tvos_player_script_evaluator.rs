//! Port of `src/tvos/platform/player-script-evaluator.js`: the tvOS
//! `PlayerScriptEvaluator`, which interprets youtubei.js player
//! code in a separate JSContext with no host objects, network
//! access, or app data. It replaces the renderer's worker-based
//! evaluator ([`crate::player_script_evaluator`]); the constructor's
//! worker factory goes unused because the app evaluates natively.
//!
//! Caller boundary: the native isolated evaluation itself
//! (`native.evaluateIsolated`) and JSON parsing of its result stay
//! with the caller. This module owns the input validation, the
//! function-body wrapping, and interpreting the native result:
//! `undefined` (value or string) means no result, anything else is
//! a JSON text for the caller to parse. No JavaScript unit test
//! covers this file, so tests follow its code. Preserved quirk:
//! the size limit compares against the JS string length, counted
//! in UTF-16 code units, not bytes or characters.

/// Maximum player code size: `4 * 1024 * 1024` UTF-16 code units.
/// Code strictly longer than this is rejected.
pub const MAX_CODE_UTF16_UNITS: usize = 4 * 1024 * 1024;

/// Why evaluation was refused before reaching the native context.
/// Messages match the source errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvaluateError {
    /// `TypeError: Player code must be a string`
    NotAString,
    /// `Error: Player code is too large`
    TooLarge,
}

impl EvaluateError {
    pub fn message(self) -> &'static str {
        match self {
            Self::NotAString => "Player code must be a string",
            Self::TooLarge => "Player code is too large",
        }
    }
}

/// The native context's result, interpreted: no value, or a JSON
/// text the caller parses (the source `JSON.parse`s it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Evaluated {
    Undefined,
    Json(String),
}

/// Validate player code and wrap it for isolated evaluation:
/// `(function () {\n<code>\n})()`, where `code` is a function body
/// including its final return statement. `None` is a non-string
/// input, mirroring the source type check.
pub fn prepare(code: Option<&str>) -> Result<String, EvaluateError> {
    let code = code.ok_or(EvaluateError::NotAString)?;
    if code.encode_utf16().count() > MAX_CODE_UTF16_UNITS {
        return Err(EvaluateError::TooLarge);
    }
    Ok(format!("(function () {{\n{code}\n}})()"))
}

/// Interpret the native result: `undefined` and the string
/// `"undefined"` both mean no result; anything else is JSON text.
pub fn interpret(result: Option<&str>) -> Evaluated {
    match result {
        None | Some("undefined") => Evaluated::Undefined,
        Some(json) => Evaluated::Json(json.to_string()),
    }
}

/// Evaluate player code through the caller's native isolated
/// evaluator, with the source validation and result handling.
pub fn evaluate(
    code: Option<&str>,
    evaluate_isolated: impl FnOnce(&str) -> Option<String>,
) -> Result<Evaluated, EvaluateError> {
    let wrapped = prepare(code)?;
    Ok(interpret(evaluate_isolated(&wrapped).as_deref()))
}

/// Prewarming is a no-op: the app evaluates natively, so there is
/// no worker to start.
pub fn prewarm() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_a_function_body() {
        assert_eq!(
            prepare(Some("return 1;")),
            Ok("(function () {\nreturn 1;\n})()".to_string())
        );
        assert_eq!(prepare(Some("")), Ok("(function () {\n\n})()".to_string()));
    }

    #[test]
    fn rejects_non_string_and_oversized_code() {
        assert_eq!(prepare(None), Err(EvaluateError::NotAString));
        assert_eq!(
            EvaluateError::NotAString.message(),
            "Player code must be a string"
        );
        let at_limit = "a".repeat(MAX_CODE_UTF16_UNITS);
        assert!(prepare(Some(&at_limit)).is_ok());
        let over_limit = "a".repeat(MAX_CODE_UTF16_UNITS + 1);
        assert_eq!(prepare(Some(&over_limit)), Err(EvaluateError::TooLarge));
    }

    #[test]
    fn size_limit_counts_utf16_units() {
        // Each astral character is two UTF-16 code units.
        let code = "\u{1F600}".repeat(MAX_CODE_UTF16_UNITS / 2 + 1);
        assert_eq!(prepare(Some(&code)), Err(EvaluateError::TooLarge));
    }

    #[test]
    fn interprets_native_results() {
        assert_eq!(interpret(None), Evaluated::Undefined);
        assert_eq!(interpret(Some("undefined")), Evaluated::Undefined);
        assert_eq!(
            interpret(Some("{\"a\":1}")),
            Evaluated::Json("{\"a\":1}".to_string())
        );
        assert_eq!(interpret(Some("null")), Evaluated::Json("null".to_string()));
    }

    #[test]
    fn evaluate_runs_the_wrapped_code() {
        let result = evaluate(Some("return 2;"), |wrapped| {
            assert_eq!(wrapped, "(function () {\nreturn 2;\n})()");
            Some("2".to_string())
        });
        assert_eq!(result, Ok(Evaluated::Json("2".to_string())));
        assert_eq!(
            evaluate(None, |_| panic!("must not evaluate")),
            Err(EvaluateError::NotAString)
        );
        prewarm();
    }
}
