//! `structuredClone` from `src/tvos/runtime/index.js`, as a graph
//! transform.
//!
//! Caller boundary: turning JavaScript values into this node graph
//! (including the intrinsic typed-array getters that keep a subclass
//! from choosing other bytes) and back stays with the caller. This
//! module owns which shapes clone, which throw `DataCloneError`, and
//! how shared references and cycles stay shared in the clone: nodes
//! are addressed by index, and a node referenced twice clones once.

use std::collections::HashMap;

pub type NodeId = usize;

/// One JavaScript value. Container children are node indexes, so
/// sharing and cycles are explicit.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    /// A `BigInt`, kept as its decimal digits.
    BigInt(String),
    String(String),
    Function,
    Symbol,
    /// Milliseconds since the epoch; `NaN` is an invalid date.
    Date(f64),
    /// `lastIndex` is not carried over, as in the source.
    RegExp {
        source: String,
        flags: String,
    },
    ArrayBuffer(Vec<u8>),
    /// A typed array or `DataView` over another node (its buffer).
    /// `kind` is the built-in name (`Uint8Array`, `DataView`, ...).
    View {
        kind: String,
        buffer: NodeId,
        byte_offset: usize,
        byte_length: usize,
    },
    Map(Vec<(NodeId, NodeId)>),
    Set(Vec<NodeId>),
    /// Only message, name, stack, and cause survive, as in the source.
    Error {
        message: String,
        name: String,
        stack: Option<String>,
        cause: Option<NodeId>,
    },
    Array(Vec<NodeId>),
    /// Own enumerable string keys in `Object.keys` order; a
    /// `__proto__` entry stays an entry.
    Object(Vec<(String, NodeId)>),
}

/// Bytes per element for the typed arrays the source registers;
/// `DataView` and unknown kinds report `None`.
pub fn bytes_per_element(kind: &str) -> Option<usize> {
    Some(match kind {
        "Int8Array" | "Uint8Array" | "Uint8ClampedArray" => 1,
        "Int16Array" | "Uint16Array" => 2,
        "Int32Array" | "Uint32Array" | "Float32Array" => 4,
        "Float64Array" | "BigInt64Array" | "BigUint64Array" => 8,
        _ => return None,
    })
}

/// Element count the source passes the typed-array constructor:
/// `byteLength / BYTES_PER_ELEMENT`, truncated by the constructor.
pub fn view_element_count(kind: &str, byte_length: usize) -> Option<usize> {
    bytes_per_element(kind).map(|size| byte_length / size)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataCloneError;

impl std::fmt::Display for DataCloneError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("The object could not be cloned.")
    }
}

struct Cloner<'a> {
    source: &'a [Node],
    cloned: Vec<Option<Node>>,
    seen: HashMap<NodeId, NodeId>,
}

impl Cloner<'_> {
    fn reserve(&mut self, id: NodeId) -> NodeId {
        let new_id = self.cloned.len();
        self.cloned.push(None);
        self.seen.insert(id, new_id);
        new_id
    }

    fn clone_node(&mut self, id: NodeId) -> Result<NodeId, DataCloneError> {
        if let Some(&existing) = self.seen.get(&id) {
            return Ok(existing);
        }
        let node = self.source.get(id).ok_or(DataCloneError)?.clone();
        let cloned = match node {
            Node::Function | Node::Symbol => return Err(DataCloneError),
            Node::View {
                kind,
                buffer,
                byte_offset,
                byte_length,
            } => {
                // The buffer clones first; views of one buffer stay
                // views of one cloned buffer.
                let buffer = self.clone_node(buffer)?;
                let new_id = self.reserve(id);
                self.cloned[new_id] = Some(Node::View {
                    kind,
                    buffer,
                    byte_offset,
                    byte_length,
                });
                return Ok(new_id);
            }
            Node::Map(entries) => {
                let new_id = self.reserve(id);
                let mut cloned_entries = Vec::with_capacity(entries.len());
                for (key, value) in entries {
                    cloned_entries.push((self.clone_node(key)?, self.clone_node(value)?));
                }
                self.cloned[new_id] = Some(Node::Map(cloned_entries));
                return Ok(new_id);
            }
            Node::Set(items) => {
                let new_id = self.reserve(id);
                let mut cloned_items = Vec::with_capacity(items.len());
                for item in items {
                    cloned_items.push(self.clone_node(item)?);
                }
                self.cloned[new_id] = Some(Node::Set(cloned_items));
                return Ok(new_id);
            }
            Node::Error {
                message,
                name,
                stack,
                cause,
            } => {
                let new_id = self.reserve(id);
                let cause = cause.map(|cause| self.clone_node(cause)).transpose()?;
                self.cloned[new_id] = Some(Node::Error {
                    message,
                    name,
                    stack,
                    cause,
                });
                return Ok(new_id);
            }
            Node::Array(items) => {
                let new_id = self.reserve(id);
                let mut cloned_items = Vec::with_capacity(items.len());
                for item in items {
                    cloned_items.push(self.clone_node(item)?);
                }
                self.cloned[new_id] = Some(Node::Array(cloned_items));
                return Ok(new_id);
            }
            Node::Object(entries) => {
                let new_id = self.reserve(id);
                let mut cloned_entries = Vec::with_capacity(entries.len());
                for (key, value) in entries {
                    // The source rejects a function-valued field before
                    // recursing into it; either way it throws.
                    if matches!(self.source.get(value), Some(Node::Function)) {
                        return Err(DataCloneError);
                    }
                    cloned_entries.push((key, self.clone_node(value)?));
                }
                self.cloned[new_id] = Some(Node::Object(cloned_entries));
                return Ok(new_id);
            }
            // Primitives, Date, RegExp, and ArrayBuffer clone by value.
            other => other,
        };
        let new_id = self.reserve(id);
        self.cloned[new_id] = Some(cloned);
        Ok(new_id)
    }
}

/// Clones the graph reachable from `root`. Returns the cloned nodes
/// and the cloned root's index. Unreachable source nodes are dropped.
pub fn structured_clone(
    source: &[Node],
    root: NodeId,
) -> Result<(Vec<Node>, NodeId), DataCloneError> {
    let mut cloner = Cloner {
        source,
        cloned: Vec::new(),
        seen: HashMap::new(),
    };
    let cloned_root = cloner.clone_node(root)?;
    let nodes = cloner
        .cloned
        .into_iter()
        .map(|node| node.ok_or(DataCloneError))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((nodes, cloned_root))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primitives_and_dates_clone_by_value() {
        let source = vec![
            Node::Array(vec![1, 2, 3, 4]),
            Node::Undefined,
            Node::Number(f64::NAN),
            Node::BigInt("9007199254740993".into()),
            Node::Date(f64::NAN),
        ];
        let (cloned, root) = structured_clone(&source, 0).expect("clones");
        assert_eq!(cloned.len(), 5);
        match &cloned[root] {
            Node::Array(items) => {
                assert_eq!(cloned[items[0]], Node::Undefined);
                assert!(matches!(cloned[items[1]], Node::Number(value) if value.is_nan()));
                assert!(matches!(cloned[items[3]], Node::Date(value) if value.is_nan()));
            }
            other => panic!("expected array, got {other:?}"),
        }
    }

    #[test]
    fn shared_references_and_cycles_stay_shared() {
        // root object { self: root, a: shared, b: shared }
        let source = vec![
            Node::Object(vec![("self".into(), 0), ("a".into(), 1), ("b".into(), 1)]),
            Node::Array(vec![1]),
        ];
        let (cloned, root) = structured_clone(&source, 0).expect("clones");
        assert_eq!(cloned.len(), 2);
        match &cloned[root] {
            Node::Object(entries) => {
                assert_eq!(entries[0].1, root);
                assert_eq!(entries[1].1, entries[2].1);
                assert_eq!(cloned[entries[1].1], Node::Array(vec![entries[1].1]));
            }
            other => panic!("expected object, got {other:?}"),
        }
    }

    #[test]
    fn views_of_one_buffer_share_the_cloned_buffer() {
        let source = vec![
            Node::Array(vec![1, 2]),
            Node::View {
                kind: "Uint8Array".into(),
                buffer: 3,
                byte_offset: 0,
                byte_length: 4,
            },
            Node::View {
                kind: "DataView".into(),
                buffer: 3,
                byte_offset: 2,
                byte_length: 2,
            },
            Node::ArrayBuffer(vec![1, 2, 3, 4]),
        ];
        let (cloned, root) = structured_clone(&source, 0).expect("clones");
        let buffers: Vec<NodeId> = match &cloned[root] {
            Node::Array(items) => items
                .iter()
                .map(|item| match &cloned[*item] {
                    Node::View { buffer, .. } => *buffer,
                    other => panic!("expected view, got {other:?}"),
                })
                .collect(),
            other => panic!("expected array, got {other:?}"),
        };
        assert_eq!(buffers[0], buffers[1]);
        assert_eq!(cloned[buffers[0]], Node::ArrayBuffer(vec![1, 2, 3, 4]));
        assert_eq!(view_element_count("Float64Array", 24), Some(3));
        assert_eq!(view_element_count("DataView", 24), None);
        assert_eq!(bytes_per_element("Uint8ClampedArray"), Some(1));
    }

    #[test]
    fn functions_and_symbols_throw_anywhere_reachable() {
        for source in [
            vec![Node::Function],
            vec![Node::Symbol],
            vec![Node::Object(vec![("run".into(), 1)]), Node::Function],
            vec![
                Node::Map(vec![(1, 2)]),
                Node::String("k".into()),
                Node::Symbol,
            ],
            vec![
                Node::Error {
                    message: "boom".into(),
                    name: "Error".into(),
                    stack: None,
                    cause: Some(1),
                },
                Node::Function,
            ],
        ] {
            assert_eq!(structured_clone(&source, 0), Err(DataCloneError));
        }
        assert_eq!(
            DataCloneError.to_string(),
            "The object could not be cloned."
        );
    }

    #[test]
    fn map_set_error_and_proto_key_survive() {
        let source = vec![
            Node::Object(vec![("__proto__".into(), 1), ("error".into(), 2)]),
            Node::Map(vec![(3, 4)]),
            Node::Error {
                message: "boom".into(),
                name: "TypeError".into(),
                stack: Some("at x".into()),
                cause: Some(4),
            },
            Node::String("key".into()),
            Node::Set(vec![3]),
        ];
        let (cloned, root) = structured_clone(&source, 0).expect("clones");
        match &cloned[root] {
            Node::Object(entries) => {
                assert_eq!(entries[0].0, "__proto__");
                assert!(matches!(cloned[entries[0].1], Node::Map(_)));
                match &cloned[entries[1].1] {
                    Node::Error { name, cause, .. } => {
                        assert_eq!(name, "TypeError");
                        assert!(matches!(cloned[cause.expect("cause")], Node::Set(_)));
                    }
                    other => panic!("expected error, got {other:?}"),
                }
            }
            other => panic!("expected object, got {other:?}"),
        }
    }

    #[test]
    fn regexp_keeps_source_and_flags_only() {
        let source = vec![Node::RegExp {
            source: "a+".into(),
            flags: "gi".into(),
        }];
        let (cloned, root) = structured_clone(&source, 0).expect("clones");
        assert_eq!(cloned[root], source[0]);
    }
}
