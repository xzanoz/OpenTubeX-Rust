//! Port of `src/renderer/helpers/assigned-json.js`.

/// Extracts the JSON object assigned to a named JavaScript variable.
pub fn extract_assigned_json_object<'a>(source: &'a str, variable_name: &str) -> Option<&'a str> {
    if variable_name.is_empty() {
        return None;
    }
    let mut search_from = 0;
    let object_start = loop {
        let assignment_start = search_from + source[search_from..].find(variable_name)?;
        let mut cursor = assignment_start + variable_name.len();
        let rest = &source[cursor..];
        cursor += rest.len() - rest.trim_start().len();

        if source[cursor..].starts_with('=') {
            cursor += 1;
            let rest = &source[cursor..];
            cursor += rest.len() - rest.trim_start().len();
            if source[cursor..].starts_with('{') {
                break cursor;
            }
        }
        search_from = assignment_start + variable_name.len();
    };

    let mut depth = 0usize;
    let mut escaped = false;
    let mut in_string = false;

    for (offset, character) in source[object_start..].char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
            continue;
        }
        match character {
            '"' => in_string = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&source[object_start..object_start + offset + 1]);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/assigned-json.test.mjs.
    #[test]
    fn extracts_a_multiline_assigned_json_object() {
        let json = "{\n    \"videoDetails\": {\n      \"isLive\": true,\n      \"isLiveContent\": false\n    }\n  }";
        assert_eq!(
            extract_assigned_json_object(
                &format!("ytInitialPlayerResponse = {json};"),
                "ytInitialPlayerResponse"
            ),
            Some(json)
        );
    }

    #[test]
    fn ignores_braces_and_assignment_terminators_inside_json_strings() {
        let json = r#"{"message":"contains }; and { braces","escaped":"a quote: \" and a slash: \\","nested":{"isLive":true}}"#;
        assert_eq!(
            extract_assigned_json_object(
                &format!("ytInitialPlayerResponse = {json}; nextCall();"),
                "ytInitialPlayerResponse"
            ),
            Some(json)
        );
    }

    #[test]
    fn returns_no_object_for_missing_or_incomplete_assignments() {
        assert_eq!(
            extract_assigned_json_object("const other = {};", "ytInitialPlayerResponse"),
            None
        );
        assert_eq!(
            extract_assigned_json_object(
                "ytInitialPlayerResponse = {\"open\": true",
                "ytInitialPlayerResponse"
            ),
            None
        );
    }

    #[test]
    fn skips_non_assignment_occurrences_before_the_player_response() {
        let json = "{\"videoDetails\":{\"isLive\":true}}";
        let source = format!(
            "\"ytInitialPlayerResponse is documented here\"; ytInitialPlayerResponse = {json};"
        );
        assert_eq!(
            extract_assigned_json_object(&source, "ytInitialPlayerResponse"),
            Some(json)
        );
    }
}
