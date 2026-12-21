//! Large ID selections for the datastores, ported from
//! `src/datastores/idQuery.js`.
//!
//! NeDB's `$in` matcher compares every candidate with every selected ID, even
//! when an index supplied the candidates. Keep indexed lookups for small
//! selections; large selections use one linear scan with constant-time
//! checks. Only use this for scalar ID fields, including entries matched by
//! `$pull`.
//!
//! JavaScript registers a large selection in a `WeakMap` keyed by its
//! `$where` function so SQLite datastores still read only their rows through
//! an index. Here the selection travels on the value itself.

use std::collections::HashSet;

/// Selections up to this size stay an indexed `$in` lookup.
pub const ID_QUERY_IN_LIMIT: usize = 250;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdQuery {
    /// `{ [field]: { $in: values } }`
    In { field: String, values: Vec<String> },
    /// `{ $where }`, with the registered selection for the SQLite path.
    Where { field: String, values: Vec<String> },
}

/// `createIdQuery`.
pub fn create_id_query(field: impl Into<String>, values: Vec<String>) -> IdQuery {
    let field = field.into();
    if values.len() <= ID_QUERY_IN_LIMIT {
        IdQuery::In { field, values }
    } else {
        IdQuery::Where { field, values }
    }
}

impl IdQuery {
    pub fn field(&self) -> &str {
        match self {
            Self::In { field, .. } | Self::Where { field, .. } => field,
        }
    }

    /// The selected IDs, as registered for the SQLite index read.
    pub fn values(&self) -> &[String] {
        match self {
            Self::In { values, .. } | Self::Where { values, .. } => values,
        }
    }

    pub fn is_where(&self) -> bool {
        matches!(self, Self::Where { .. })
    }

    /// Whether a candidate's field value is selected: the `$in` check for a
    /// small selection, the `$where` set check for a large one.
    pub fn matches(&self, value: &str) -> bool {
        match self {
            Self::In { values, .. } => values.iter().any(|selected| selected == value),
            // Built per call to stay a plain value; a scan that checks many
            // candidates should hold the checker below instead.
            Self::Where { .. } => self.checker()(value),
        }
    }

    /// The constant-time checker a large selection's scan runs, built once.
    pub fn checker(&self) -> impl Fn(&str) -> bool + '_ {
        let ids: HashSet<&str> = self.values().iter().map(String::as_str).collect();
        move |value| ids.contains(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_selections_stay_in_and_large_ones_scan() {
        let small = create_id_query("_id", vec!["k1".to_owned(), "k3".to_owned()]);
        assert!(!small.is_where());
        assert_eq!(small.field(), "_id");
        assert!(small.matches("k1"));
        assert!(!small.matches("k2"));

        // The boundary: 250 values still use $in, 251 switch to $where.
        let at_limit = create_id_query("_id", (0..250).map(|index| index.to_string()).collect());
        assert!(!at_limit.is_where());
        let over_limit = create_id_query("_id", (0..251).map(|index| index.to_string()).collect());
        assert!(over_limit.is_where());

        // The large selection tests/unit/sqlite-datastore.test.mjs reads
        // through the index: two kept rows among 300 missing ones.
        let mut values = vec!["k1".to_owned(), "k3".to_owned()];
        values.extend((0..300).map(|index| format!("missing-{index}")));
        let large = create_id_query("_id", values);
        assert!(large.is_where());
        assert_eq!(large.values().len(), 302);
        assert_eq!(large.values()[..2], ["k1", "k3"]);
        let checker = large.checker();
        assert!(checker("k1") && checker("k3") && checker("missing-299"));
        assert!(!checker("k2"));
        assert!(large.matches("k3") && !large.matches("k2"));
    }
}
