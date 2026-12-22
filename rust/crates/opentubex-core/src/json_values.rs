//! Deep equality of JSON-shaped values, ported from
//! `src/renderer/helpers/jsonValues.js`.
//! The JavaScript module has no direct unit test (tests only pass it into
//! sync harnesses), so the tests below cover each branch of the source
//! instead.
//!
//! Caller boundary: values arrive already parsed into [`JsonValue`], with
//! object keys unique as in a JavaScript object. `Undefined` stands for a
//! missing JavaScript value, which the original compares by identity only;
//! other non-JSON JavaScript values (functions, symbols, bigints) have no
//! variant here.

/// A JSON-shaped value, plus the missing-value case the original can meet.
#[derive(Debug, Clone)]
pub enum JsonValue {
    Null,
    Undefined,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

/// Whether two JSON-shaped values are deeply equal, with JavaScript
/// `Object.is` semantics for the leaves: `NaN` equals `NaN`, and `0.0`
/// does not equal `-0.0`.
pub fn are_json_values_equal(left: &JsonValue, right: &JsonValue) -> bool {
    match (left, right) {
        (JsonValue::Null, JsonValue::Null) | (JsonValue::Undefined, JsonValue::Undefined) => true,
        (JsonValue::Bool(left), JsonValue::Bool(right)) => left == right,
        (JsonValue::Number(left), JsonValue::Number(right)) => {
            (left == right && left.is_sign_positive() == right.is_sign_positive())
                || (left.is_nan() && right.is_nan())
        }
        (JsonValue::String(left), JsonValue::String(right)) => left == right,
        (JsonValue::Array(left), JsonValue::Array(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| are_json_values_equal(left, right))
        }
        (JsonValue::Object(left), JsonValue::Object(right)) => {
            left.len() == right.len()
                && left.iter().all(|(key, value)| {
                    right
                        .iter()
                        .find(|(right_key, _)| right_key == key)
                        .is_some_and(|(_, right_value)| are_json_values_equal(value, right_value))
                })
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::JsonValue::*;
    use super::*;

    fn object(entries: Vec<(&str, JsonValue)>) -> JsonValue {
        Object(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    #[test]
    fn leaves_use_object_is_semantics() {
        assert!(are_json_values_equal(&Null, &Null));
        assert!(are_json_values_equal(&Undefined, &Undefined));
        assert!(are_json_values_equal(&Bool(true), &Bool(true)));
        assert!(!are_json_values_equal(&Bool(true), &Bool(false)));
        assert!(are_json_values_equal(&Number(f64::NAN), &Number(f64::NAN)));
        assert!(!are_json_values_equal(&Number(0.0), &Number(-0.0)));
        assert!(are_json_values_equal(
            &String("a".to_string()),
            &String("a".to_string())
        ));
        assert!(!are_json_values_equal(&Null, &Undefined));
        assert!(!are_json_values_equal(
            &Number(1.0),
            &String("1".to_string())
        ));
    }

    #[test]
    fn arrays_compare_element_by_element() {
        let left = Array(vec![Number(1.0), Array(vec![Bool(false)])]);
        let same = Array(vec![Number(1.0), Array(vec![Bool(false)])]);
        let shorter = Array(vec![Number(1.0)]);
        assert!(are_json_values_equal(&left, &same));
        assert!(!are_json_values_equal(&left, &shorter));
        assert!(!are_json_values_equal(&left, &object(vec![])));
    }

    #[test]
    fn objects_compare_by_key_regardless_of_order() {
        let left = object(vec![("a", Number(1.0)), ("b", Null)]);
        let reordered = object(vec![("b", Null), ("a", Number(1.0))]);
        let other_key = object(vec![("a", Number(1.0)), ("c", Null)]);
        let other_value = object(vec![("a", Number(2.0)), ("b", Null)]);
        assert!(are_json_values_equal(&left, &reordered));
        assert!(!are_json_values_equal(&left, &other_key));
        assert!(!are_json_values_equal(&left, &other_value));
    }
}
