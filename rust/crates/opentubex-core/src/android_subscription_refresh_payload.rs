//! Port of `src/renderer/helpers/androidSubscriptionRefreshPayload.js`.
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of the source function.
//!
//! Caller boundary: the caller fetches the payload file's local URL and
//! parses its JSON, which Android leaves out of the result it passes
//! over the bridge, where a large response takes hundreds of
//! milliseconds. Fetch and JSON errors stay with the caller, as in the
//! source; this module decides what a response status and a parsed
//! result mean. A missing `payload` field is `None` payload here, where
//! the source returns `undefined`.

/// What a payload response means, before its body is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PayloadResponse {
    /// Read and parse the body, then check its ID.
    ReadBody,
    /// A newer result of the same feed replaced the file meanwhile,
    /// which the import reaches next.
    Replaced,
    /// The read failed; the message is the source's `Error` message.
    Failed(String),
}

pub fn payload_response(status: u16) -> PayloadResponse {
    if status == 404 {
        return PayloadResponse::Replaced;
    }
    // `response.ok` is exactly the 200–299 range.
    if !(200..=299).contains(&status) {
        return PayloadResponse::Failed(format!(
            "Unable to read the pending subscription refresh result: HTTP {status}"
        ));
    }
    PayloadResponse::ReadBody
}

/// The payload of a parsed result, or `None` when the result is missing
/// or a newer result of the same feed replaced it meanwhile.
pub fn select_payload<T>(
    result: Option<(&str, Option<T>)>,
    expected_id: &str,
) -> Option<Option<T>> {
    match result {
        Some((id, payload)) if id == expected_id => Some(payload),
        _ => None,
    }
}

/// The whole decision of the source function once the caller has the
/// status and, for a readable response, the parsed result:
/// `Ok(Some(payload))` is its return value, `Ok(None)` its `null`, and
/// `Err` the error it throws.
pub fn resolve_payload<T>(
    status: u16,
    result: Option<(&str, Option<T>)>,
    expected_id: &str,
) -> Result<Option<Option<T>>, String> {
    match payload_response(status) {
        PayloadResponse::ReadBody => Ok(select_payload(result, expected_id)),
        PayloadResponse::Replaced => Ok(None),
        PayloadResponse::Failed(message) => Err(message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_means_a_newer_result_replaced_it() {
        assert_eq!(payload_response(404), PayloadResponse::Replaced);
        assert_eq!(
            resolve_payload::<&str>(404, Some(("id-1", Some("payload"))), "id-1"),
            Ok(None)
        );
    }

    #[test]
    fn other_failure_statuses_throw_with_the_status() {
        for status in [301, 400, 403, 500] {
            assert_eq!(
                resolve_payload::<&str>(status, None, "id-1"),
                Err(format!(
                    "Unable to read the pending subscription refresh result: HTTP {status}"
                )),
                "{status}"
            );
        }
    }

    #[test]
    fn success_statuses_read_the_body() {
        for status in [200, 201, 204, 299] {
            assert_eq!(
                payload_response(status),
                PayloadResponse::ReadBody,
                "{status}"
            );
        }
    }

    #[test]
    fn the_matching_result_gives_its_payload() {
        assert_eq!(
            resolve_payload(200, Some(("id-1", Some("payload"))), "id-1"),
            Ok(Some(Some("payload")))
        );
        // A result without a payload field returns `undefined` in the source.
        assert_eq!(
            resolve_payload::<&str>(200, Some(("id-1", None)), "id-1"),
            Ok(Some(None))
        );
    }

    #[test]
    fn a_replaced_or_missing_result_gives_null() {
        assert_eq!(
            resolve_payload(200, Some(("id-2", Some("payload"))), "id-1"),
            Ok(None)
        );
        assert_eq!(resolve_payload::<&str>(200, None, "id-1"), Ok(None));
    }
}
