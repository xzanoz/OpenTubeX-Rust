//! Port of `src/main/writeFileAtomic.js`.
//!
//! Caller boundary: the filesystem itself stays with the caller behind
//! [`AtomicFileOps`] (the `node:fs/promises` handle in the JavaScript).
//! This module owns the order of operations and the cleanup: write the
//! temporary file, sync it, close it, rename it over the target, and on
//! any failure remove the temporary file, ignoring removal errors, and
//! report the original failure. String data arrives already encoded.

/// The filesystem operations one atomic write needs, in the order
/// [`write_file_atomic`] calls them. `open` creates or truncates the
/// temporary file for writing; the handle it opens is the one `chmod`,
/// `write`, `sync` and `close` act on.
pub trait AtomicFileOps {
    type Error;

    fn open(&mut self, temporary_file: &str, mode: Option<u32>) -> Result<(), Self::Error>;
    fn chmod(&mut self, mode: u32) -> Result<(), Self::Error>;
    fn write(&mut self, data: &[u8]) -> Result<(), Self::Error>;
    fn sync(&mut self) -> Result<(), Self::Error>;
    fn close(&mut self) -> Result<(), Self::Error>;
    fn rename(&mut self, temporary_file: &str, file: &str) -> Result<(), Self::Error>;
    fn unlink(&mut self, temporary_file: &str) -> Result<(), Self::Error>;
}

/// Replaces a file so that a crash or power loss leaves either its old or
/// its new content. Writers of the same file share the temporary file,
/// so they must not overlap. `mode` sets the permissions of the written
/// file, which does not keep the replaced file's; the temporary file
/// defaults to the target path with `.tmp` appended.
pub fn write_file_atomic<O: AtomicFileOps>(
    ops: &mut O,
    file: &str,
    data: &[u8],
    mode: Option<u32>,
    temporary_file: Option<&str>,
) -> Result<(), O::Error> {
    let default_temporary;
    let temporary_file = match temporary_file {
        Some(temporary_file) => temporary_file,
        None => {
            default_temporary = format!("{file}.tmp");
            &default_temporary
        }
    };

    let result = write_temporary(ops, temporary_file, data, mode)
        .and_then(|()| ops.rename(temporary_file, file));
    if result.is_err() {
        // The JavaScript swallows removal errors: the original failure
        // is the one that propagates.
        let _ = ops.unlink(temporary_file);
    }
    result
}

fn write_temporary<O: AtomicFileOps>(
    ops: &mut O,
    temporary_file: &str,
    data: &[u8],
    mode: Option<u32>,
) -> Result<(), O::Error> {
    ops.open(temporary_file, mode)?;
    // The handle is closed even when a step fails, and a close failure
    // replaces the earlier one, as a throwing `finally` block does.
    let written = (|| {
        // A temporary file left by a crash keeps its permissions
        // otherwise.
        if let Some(mode) = mode {
            ops.chmod(mode)?;
        }
        ops.write(data)?;
        // Otherwise the rename can reach the disk before the data,
        // leaving an empty or partial file after a power loss.
        ops.sync()
    })();
    match ops.close() {
        Ok(()) => written,
        Err(close_error) => Err(close_error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct MockOps {
        calls: Vec<String>,
        fail_at: Option<&'static str>,
    }

    impl MockOps {
        fn step(&mut self, name: &'static str, detail: String) -> Result<(), String> {
            self.calls.push(detail);
            if self.fail_at == Some(name) {
                Err(format!("{name} failed"))
            } else {
                Ok(())
            }
        }
    }

    impl AtomicFileOps for MockOps {
        type Error = String;

        fn open(&mut self, temporary_file: &str, mode: Option<u32>) -> Result<(), String> {
            self.step("open", format!("open {temporary_file} {mode:?}"))
        }
        fn chmod(&mut self, mode: u32) -> Result<(), String> {
            self.step("chmod", format!("chmod {mode:o}"))
        }
        fn write(&mut self, data: &[u8]) -> Result<(), String> {
            self.step("write", format!("write {}", data.len()))
        }
        fn sync(&mut self) -> Result<(), String> {
            self.step("sync", "sync".to_string())
        }
        fn close(&mut self) -> Result<(), String> {
            self.step("close", "close".to_string())
        }
        fn rename(&mut self, temporary_file: &str, file: &str) -> Result<(), String> {
            self.step("rename", format!("rename {temporary_file} {file}"))
        }
        fn unlink(&mut self, temporary_file: &str) -> Result<(), String> {
            self.step("unlink", format!("unlink {temporary_file}"))
        }
    }

    #[test]
    fn writes_syncs_closes_then_renames_the_default_temporary() {
        let mut ops = MockOps::default();
        write_file_atomic(&mut ops, "/data/file.json", b"{}", Some(0o600), None).unwrap();
        assert_eq!(
            ops.calls,
            [
                "open /data/file.json.tmp Some(384)",
                "chmod 600",
                "write 2",
                "sync",
                "close",
                "rename /data/file.json.tmp /data/file.json",
            ]
        );
    }

    #[test]
    fn without_mode_there_is_no_chmod_and_a_named_temporary_is_used() {
        let mut ops = MockOps::default();
        write_file_atomic(&mut ops, "file", b"x", None, Some("scratch")).unwrap();
        assert_eq!(
            ops.calls,
            [
                "open scratch None",
                "write 1",
                "sync",
                "close",
                "rename scratch file",
            ]
        );
    }

    #[test]
    fn every_failure_removes_the_temporary_and_reports_itself() {
        for fail_at in ["open", "chmod", "write", "sync", "close", "rename"] {
            let mut ops = MockOps {
                fail_at: Some(fail_at),
                ..Default::default()
            };
            let error = write_file_atomic(&mut ops, "file", b"x", Some(0o644), None).unwrap_err();
            assert_eq!(error, format!("{fail_at} failed"), "failing at {fail_at}");
            assert_eq!(
                ops.calls.last().map(String::as_str),
                Some("unlink file.tmp"),
                "failing at {fail_at}"
            );
            if fail_at != "rename" {
                assert!(
                    !ops.calls.iter().any(|call| call.starts_with("rename")),
                    "failing at {fail_at} must not rename"
                );
            }
        }
    }

    #[test]
    fn handle_closes_after_a_write_failure_and_close_failure_wins() {
        let mut ops = MockOps {
            fail_at: Some("write"),
            ..Default::default()
        };
        let _ = write_file_atomic(&mut ops, "file", b"x", None, None);
        assert!(ops.calls.iter().any(|call| call == "close"));

        // Both write and close fail: the close error propagates, as a
        // throwing `finally` replaces the original exception.
        struct WriteAndCloseFail;
        impl AtomicFileOps for WriteAndCloseFail {
            type Error = &'static str;
            fn open(&mut self, _: &str, _: Option<u32>) -> Result<(), &'static str> {
                Ok(())
            }
            fn chmod(&mut self, _: u32) -> Result<(), &'static str> {
                Ok(())
            }
            fn write(&mut self, _: &[u8]) -> Result<(), &'static str> {
                Err("write failed")
            }
            fn sync(&mut self) -> Result<(), &'static str> {
                Ok(())
            }
            fn close(&mut self) -> Result<(), &'static str> {
                Err("close failed")
            }
            fn rename(&mut self, _: &str, _: &str) -> Result<(), &'static str> {
                Ok(())
            }
            fn unlink(&mut self, _: &str) -> Result<(), &'static str> {
                Err("unlink failed")
            }
        }
        // The unlink error is swallowed too.
        assert_eq!(
            write_file_atomic(&mut WriteAndCloseFail, "file", b"x", None, None),
            Err("close failed")
        );
    }
}
