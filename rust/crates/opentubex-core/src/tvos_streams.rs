//! Pure queue logic of `src/tvos/runtime/streams.js`: the small
//! Streams API subset (ReadableStream, WritableStream,
//! TransformStream, Compression/DecompressionStream) for tvOS.
//!
//! Caller boundary: promises, async iteration, the pull source, and
//! native zlib (`native.transformCompression`) stay with the
//! caller; this module models chunk queueing, close/error state,
//! locking, byte concatenation, and format validation. No JS unit
//! test exists, so tests follow the source rules. Preserved
//! quirks: enqueue after close/error is dropped, `desiredSize` is
//! always 1, reads drain queued chunks before reporting close, and
//! compression buffers every chunk until flush.

use std::collections::VecDeque;

/// `controller.desiredSize` is fixed.
pub const DESIRED_SIZE: i64 = 1;
/// Error thrown by `getReader` on a locked stream.
pub const LOCKED_ERROR: &str = "The stream is locked";
/// Formats accepted by Compression/DecompressionStream.
pub const COMPRESSION_FORMATS: &[&str] = &["gzip", "deflate", "deflate-raw"];

pub fn is_supported_format(format: &str) -> bool {
    COMPRESSION_FORMATS.contains(&format)
}

/// Result of one read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read<T> {
    Chunk(T),
    Done,
    /// No chunk yet and the stream is open: the caller waits and
    /// pulls from the source.
    Waiting,
    Failed(String),
}

/// Chunk queue with close/error/lock state, mirroring the JS class
/// minus its promise plumbing.
#[derive(Debug, Clone)]
pub struct ReadableQueue<T> {
    queue: VecDeque<T>,
    closed: bool,
    error: Option<String>,
    pub locked: bool,
}

impl<T> Default for ReadableQueue<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> ReadableQueue<T> {
    pub fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            closed: false,
            error: None,
            locked: false,
        }
    }

    /// Enqueue a chunk; dropped after close or error (a pull that
    /// was still running when the stream was canceled).
    pub fn enqueue(&mut self, chunk: T) {
        if self.closed || self.error.is_some() {
            return;
        }
        self.queue.push_back(chunk);
    }

    pub fn close(&mut self) {
        self.closed = true;
    }

    pub fn error(&mut self, error: String) {
        self.error = Some(error);
    }

    /// Cancel: closed, queue discarded.
    pub fn cancel(&mut self) {
        self.closed = true;
        self.queue.clear();
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    pub fn is_failed(&self) -> bool {
        self.error.is_some()
    }

    /// One read: queued chunks first, then failure, then done.
    pub fn read(&mut self) -> Read<T> {
        if let Some(chunk) = self.queue.pop_front() {
            return Read::Chunk(chunk);
        }
        if let Some(error) = &self.error {
            return Read::Failed(error.clone());
        }
        if self.closed {
            Read::Done
        } else {
            Read::Waiting
        }
    }

    /// `getReader`: locking twice is a TypeError.
    pub fn get_reader(&mut self) -> Result<(), &'static str> {
        if self.locked {
            return Err(LOCKED_ERROR);
        }
        self.locked = true;
        Ok(())
    }

    pub fn release_lock(&mut self) {
        self.locked = false;
    }
}

/// `readAllBytes` / compression flush concatenation.
pub fn concat_bytes(chunks: &[Vec<u8>]) -> Vec<u8> {
    let mut result = Vec::with_capacity(chunks.iter().map(Vec::len).sum());
    for chunk in chunks {
        result.extend_from_slice(chunk);
    }
    result
}

/// Whether a pull must run again after the current one finishes:
/// only when a read or chunk arrived during it and reads still
/// wait on an open stream, so a not-yet-ready source never
/// busy-loops.
pub fn should_pull_again(
    pull_again: bool,
    waiting_reads: usize,
    closed: bool,
    failed: bool,
) -> bool {
    pull_again && waiting_reads > 0 && !closed && !failed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_drain_queue_before_done() {
        let mut stream = ReadableQueue::new();
        stream.enqueue(1);
        stream.enqueue(2);
        stream.close();
        stream.enqueue(3);
        assert_eq!(stream.read(), Read::Chunk(1));
        assert_eq!(stream.read(), Read::Chunk(2));
        assert_eq!(stream.read(), Read::Done);
    }

    #[test]
    fn open_empty_stream_waits_and_error_wins() {
        let mut stream: ReadableQueue<i32> = ReadableQueue::new();
        assert_eq!(stream.read(), Read::Waiting);
        stream.error("boom".to_string());
        stream.enqueue(1);
        assert_eq!(stream.read(), Read::Failed("boom".to_string()));
        assert!(stream.is_failed());
    }

    #[test]
    fn cancel_discards_queue() {
        let mut stream = ReadableQueue::new();
        stream.enqueue(1);
        stream.cancel();
        assert!(stream.is_closed());
        assert_eq!(stream.read(), Read::Done);
    }

    #[test]
    fn locking_is_exclusive() {
        let mut stream: ReadableQueue<i32> = ReadableQueue::new();
        assert_eq!(stream.get_reader(), Ok(()));
        assert_eq!(stream.get_reader(), Err(LOCKED_ERROR));
        stream.release_lock();
        assert_eq!(stream.get_reader(), Ok(()));
    }

    #[test]
    fn formats_and_concat() {
        assert!(is_supported_format("gzip"));
        assert!(is_supported_format("deflate-raw"));
        assert!(!is_supported_format("br"));
        assert_eq!(concat_bytes(&[vec![1, 2], vec![], vec![3]]), vec![1, 2, 3]);
        assert_eq!(concat_bytes(&[]), Vec::<u8>::new());
    }

    #[test]
    fn pull_again_needs_waiting_reads() {
        assert!(should_pull_again(true, 1, false, false));
        assert!(!should_pull_again(true, 0, false, false));
        assert!(!should_pull_again(false, 1, false, false));
        assert!(!should_pull_again(true, 1, true, false));
        assert!(!should_pull_again(true, 1, false, true));
    }
}
