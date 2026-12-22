//! Port of `src/renderer/helpers/background-job-transfer.js`.
//!
//! Caller boundary: posting each message, cloning `Date`/`Blob` values
//! (carried here as [`JobValue::Opaque`]), and yielding to the event loop
//! every few milliseconds stay with the caller; this module only decides
//! the message sequence and reassembles it. String chunks count Unicode
//! scalar values where the original counts UTF-16 code units, so a chunk
//! boundary never splits a surrogate pair. No JavaScript unit test covers
//! this file directly, so the tests follow the branches of the source.

/// Items or entries per chunk message, as in the original.
pub const CHUNK_SIZE: usize = 256;
/// Characters per chunk of a long string, as in the original.
pub const STRING_CHUNK_SIZE: usize = 65_536;

/// A value that can cross to a background job. `Opaque` stands for a
/// `Date` or `Blob`, which the caller clones as one piece.
#[derive(Clone, Debug, PartialEq)]
pub enum JobValue {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    Array(Vec<JobValue>),
    Object(Vec<(String, JobValue)>),
    Opaque(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum JobMessageKind {
    Value(JobValue),
    TextChunk(String),
    ItemsChunk(Vec<JobValue>),
    EntriesChunk(Vec<(String, JobValue)>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct JobMessage {
    pub id: String,
    pub path: Vec<String>,
    pub kind: JobMessageKind,
}

/// The messages `sendJobValue` posts for `value`, in order.
pub fn send_job_value(id: &str, value: &JobValue) -> Vec<JobMessage> {
    let mut messages = Vec::new();
    send(id, Vec::new(), value, &mut messages);
    messages
}

fn push(messages: &mut Vec<JobMessage>, id: &str, path: &[String], kind: JobMessageKind) {
    messages.push(JobMessage {
        id: id.to_string(),
        path: path.to_vec(),
        kind,
    });
}

fn send(id: &str, path: Vec<String>, value: &JobValue, messages: &mut Vec<JobMessage>) {
    match value {
        JobValue::Text(text) if text.chars().count() > STRING_CHUNK_SIZE => {
            push(
                messages,
                id,
                &path,
                JobMessageKind::Value(JobValue::Text(String::new())),
            );
            let chars: Vec<char> = text.chars().collect();
            for chunk in chars.chunks(STRING_CHUNK_SIZE) {
                push(
                    messages,
                    id,
                    &path,
                    JobMessageKind::TextChunk(chunk.iter().collect()),
                );
            }
        }
        JobValue::Array(items) => {
            push(
                messages,
                id,
                &path,
                JobMessageKind::Value(JobValue::Array(Vec::new())),
            );
            for chunk in items.chunks(CHUNK_SIZE) {
                push(
                    messages,
                    id,
                    &path,
                    JobMessageKind::ItemsChunk(chunk.to_vec()),
                );
            }
        }
        JobValue::Object(entries) => {
            push(
                messages,
                id,
                &path,
                JobMessageKind::Value(JobValue::Object(Vec::new())),
            );
            if path.len() < 2 && entries.len() <= CHUNK_SIZE {
                for (key, entry) in entries {
                    let mut child = path.clone();
                    child.push(key.clone());
                    send(id, child, entry, messages);
                }
            } else {
                for chunk in entries.chunks(CHUNK_SIZE) {
                    push(
                        messages,
                        id,
                        &path,
                        JobMessageKind::EntriesChunk(chunk.to_vec()),
                    );
                }
            }
        }
        _ => push(messages, id, &path, JobMessageKind::Value(value.clone())),
    }
}

/// Reassembly state, the original's `{ value }` object.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JobValueState {
    pub value: Option<JobValue>,
}

fn set_entry(entries: &mut Vec<(String, JobValue)>, key: &str, value: JobValue) {
    // Object.defineProperty in the original: an existing key is replaced
    // in place, a new one is appended, whatever its name.
    if let Some(entry) = entries.iter_mut().find(|(name, _)| name == key) {
        entry.1 = value;
    } else {
        entries.push((key.to_string(), value));
    }
}

fn navigate_mut<'a>(value: &'a mut JobValue, path: &[String]) -> Option<&'a mut JobValue> {
    let mut target = value;
    for key in path {
        target = match target {
            JobValue::Object(entries) => &mut entries.iter_mut().find(|(name, _)| name == key)?.1,
            JobValue::Array(items) => items.get_mut(key.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(target)
}

/// Applies one message, as `receiveJobValue` does. Messages whose path
/// does not resolve are ignored instead of throwing, which only malformed
/// input can reach; well-formed sequences always resolve.
pub fn receive_job_value(state: &mut JobValueState, message: &JobMessage) {
    if let JobMessageKind::TextChunk(text) = &message.kind {
        if message.path.is_empty() {
            if let Some(JobValue::Text(current)) = &mut state.value {
                current.push_str(text);
            }
            return;
        }
    }
    if message.path.is_empty() {
        match &message.kind {
            JobMessageKind::Value(value) => state.value = Some(value.clone()),
            JobMessageKind::ItemsChunk(items) => {
                if let Some(JobValue::Array(current)) = &mut state.value {
                    current.extend(items.iter().cloned());
                }
            }
            JobMessageKind::EntriesChunk(entries) => {
                if let Some(JobValue::Object(current)) = &mut state.value {
                    for (key, value) in entries {
                        set_entry(current, key, value.clone());
                    }
                }
            }
            JobMessageKind::TextChunk(_) => {}
        }
        return;
    }
    let Some(root) = &mut state.value else {
        return;
    };
    let (last, parents) = message.path.split_last().expect("path is not empty");
    match &message.kind {
        JobMessageKind::Value(value) => {
            if let Some(JobValue::Object(entries)) = navigate_mut(root, parents) {
                set_entry(entries, last, value.clone());
            }
        }
        JobMessageKind::TextChunk(text) => {
            if let Some(JobValue::Text(current)) = navigate_mut(root, &message.path) {
                current.push_str(text);
            }
        }
        JobMessageKind::ItemsChunk(items) => {
            if let Some(JobValue::Array(current)) = navigate_mut(root, &message.path) {
                current.extend(items.iter().cloned());
            }
        }
        JobMessageKind::EntriesChunk(entries) => {
            if let Some(JobValue::Object(current)) = navigate_mut(root, &message.path) {
                for (key, value) in entries {
                    set_entry(current, key, value.clone());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(value: JobValue) -> JobValue {
        let mut state = JobValueState::default();
        for message in send_job_value("job-1", &value) {
            receive_job_value(&mut state, &message);
        }
        state.value.expect("a value was sent")
    }

    #[test]
    fn scalars_and_opaque_values_cross_as_one_message() {
        for value in [
            JobValue::Null,
            JobValue::Bool(true),
            JobValue::Number(1.5),
            JobValue::Text("short".to_string()),
            JobValue::Opaque("2026-12-22".to_string()),
        ] {
            assert_eq!(send_job_value("j", &value).len(), 1);
            assert_eq!(round_trip(value.clone()), value);
        }
    }

    #[test]
    fn nested_collections_round_trip() {
        let value = JobValue::Object(vec![
            (
                "items".to_string(),
                JobValue::Array(vec![JobValue::Number(1.0), JobValue::Text("x".into())]),
            ),
            (
                "meta".to_string(),
                JobValue::Object(vec![("deep".into(), JobValue::Bool(false))]),
            ),
        ]);
        assert_eq!(round_trip(value.clone()), value);
    }

    #[test]
    fn large_collections_and_strings_are_chunked() {
        let items = JobValue::Array((0..600).map(|n| JobValue::Number(n as f64)).collect());
        let messages = send_job_value("j", &items);
        assert_eq!(messages.len(), 1 + 3);
        assert_eq!(round_trip(items.clone()), items);

        let text = JobValue::Text("a".repeat(STRING_CHUNK_SIZE + 1));
        let messages = send_job_value("j", &text);
        assert_eq!(messages.len(), 3);
        assert_eq!(round_trip(text.clone()), text);

        let entries: Vec<(String, JobValue)> = (0..300)
            .map(|n| (format!("k{n}"), JobValue::Number(n as f64)))
            .collect();
        let object = JobValue::Object(entries);
        // More than CHUNK_SIZE keys travel as entry chunks, not one by one.
        assert_eq!(send_job_value("j", &object).len(), 1 + 2);
        assert_eq!(round_trip(object.clone()), object);
    }

    #[test]
    fn application_controlled_keys_are_plain_entries() {
        let value = JobValue::Object(vec![(
            "__proto__".to_string(),
            JobValue::Object(vec![("polluted".into(), JobValue::Bool(true))]),
        )]);
        assert_eq!(round_trip(value.clone()), value);
    }
}
