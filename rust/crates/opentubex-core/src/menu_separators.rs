//! Port of `src/renderer/helpers/menuSeparators.js`.
//! The unit test below mirrors `tests/unit/menu-separators.test.mjs`.

/// Drops separators that would not sit between two items: leading, trailing,
/// and repeated ones. `is_separator` stands in for the JavaScript original's
/// `row.type === 'separator'` check.
pub fn collapse_separators<T>(rows: &[T], is_separator: impl Fn(&T) -> bool) -> Vec<&T> {
    rows.iter()
        .enumerate()
        .filter(|(index, row)| {
            !is_separator(row)
                || (*index > 0
                    && !is_separator(&rows[index - 1])
                    && rows[index + 1..].iter().any(|next| !is_separator(next)))
        })
        .map(|(_, row)| row)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct Row {
        type_: Option<&'static str>,
        label: Option<&'static str>,
    }

    const SEP: Row = Row {
        type_: Some("separator"),
        label: None,
    };

    fn item(label: &'static str) -> Row {
        Row {
            type_: None,
            label: Some(label),
        }
    }

    fn labels(rows: Vec<&Row>) -> Vec<&str> {
        rows.iter()
            .map(|row| {
                if row.type_ == Some("separator") {
                    "-"
                } else {
                    row.label.unwrap()
                }
            })
            .collect()
    }

    #[test]
    fn keeps_one_separator_between_groups() {
        let rows = [item("a"), SEP, SEP, item("b")];
        assert_eq!(
            labels(collapse_separators(&rows, |row| row.type_ == Some("separator"))),
            ["a", "-", "b"]
        );
    }
}
