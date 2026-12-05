//! A warm directory, not a second source of Rex state. Cache only the remote
//! session IDs and labels returned by a successful snapshot. Never persist pane
//! contents, paths, status messages, or the user's typed input.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MAX: usize = 1 << 20;
const TTL: Duration = Duration::from_secs(86_400);

#[derive(Deserialize, Serialize, PartialEq)]
struct Entry { id: String, name: String }

pub(super) struct Directory {
    path: PathBuf,
    previous: Option<Vec<Entry>>,
    verified: Option<Instant>,
}

impl Directory {
    pub fn new(base: &Path, host_id: &str) -> Option<Self> {
        // Rex's configured host ID, never a user-editable label or endpoint.
        let key = host_id.strip_prefix("host:")?;
        if key.is_empty() || key.len() > 100 || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') { return None; }
        Some(Self { path: base.join("paddock/rex-hosts").join(format!("{key}.json")), previous: None, verified: None })
    }

    pub fn read(&mut self) -> Option<Value> {
        // Opening a FIFO for a blocking read would stall the host before its
        // worker starts. Only accept regular files, never follow cache links.
        let file = OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW).open(&self.path).ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() || meta.len() > MAX as u64 || meta.modified().ok()?.elapsed().ok()? >= TTL { return None; }
        let entries: Vec<Entry> = serde_json::from_reader(file.take(MAX as u64)).ok()?;
        let rows = serde_json::to_value(&entries).ok()?;
        self.previous = Some(entries);
        Some(rows)
    }

    pub fn save(&mut self, snapshot: &Value) {
        // Rex's Lua encodes an empty array as {}. Don't replace a good cache
        // with an unrecognized or partial directory.
        let entries: Vec<Entry> = match snapshot {
            Value::Object(o) if o.is_empty() => Vec::new(),
            Value::Array(rows) => {
                let Some(entries) = rows.iter().map(|s| Some(Entry { id: s["id"].as_str()?.into(), name: s["name"].as_str()?.into() })).collect() else { return };
                entries
            }
            _ => return,
        };
        // Renew on the first live read, then at most hourly unless names
        // change. TTL means time since verification, not since the last rename.
        if self.previous.as_ref() == Some(&entries) && self.verified.is_some_and(|t| t.elapsed() < TTL / 24) { return; }
        let Ok(bytes) = serde_json::to_vec(&entries) else { return };
        if bytes.len() > MAX { return; }
        let parent = self.path.parent().unwrap();
        if DirBuilder::new().recursive(true).mode(0o700).create(parent).is_err() { return; }
        let tmp = self.path.with_extension(format!("{}.tmp", std::process::id()));
        let Ok(mut f) = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp) else { return };
        if f.write_all(&bytes).and_then(|_| fs::rename(&tmp, &self.path)).is_ok() {
            self.previous = Some(entries);
            self.verified = Some(Instant::now());
        } else {
            let _ = fs::remove_file(tmp);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn fifo_and_symlink_are_ignored_without_waiting_for_a_writer() {
        let dir = std::env::temp_dir().join(format!("paddock-cache-special-{}", std::process::id()));
        let mut d = Directory::new(&dir, "host:sample").unwrap();
        fs::create_dir_all(d.path.parent().unwrap()).unwrap();
        assert!(std::process::Command::new("mkfifo").arg(&d.path).status().unwrap().success());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || { let result = d.read(); tx.send((d, result)).unwrap(); });
        let (mut d, result) = rx.recv_timeout(Duration::from_secs(3)).expect("cache read blocked on FIFO");
        assert!(result.is_none());
        fs::remove_file(&d.path).unwrap();
        fs::write(dir.join("other"), "[]").unwrap();
        std::os::unix::fs::symlink(dir.join("other"), &d.path).unwrap();
        assert!(d.read().is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn warm_directory_persists_names_only_and_an_empty_live_list_replaces_it() {
        let dir = std::env::temp_dir().join(format!("paddock-cache-test-{}", std::process::id()));
        assert!(Directory::new(&dir, "host:../wrong").is_none());
        let mut d = Directory::new(&dir, "host:sample").unwrap();
        d.save(&json!([{"id":"session:1", "name":"build", "windows":[{"secret":"not saved"}]}]));
        let mut reopened = Directory::new(&dir, "host:sample").unwrap();
        assert_eq!(reopened.read(), Some(json!([{"id":"session:1", "name":"build"}])));
        assert_eq!(fs::metadata(&d.path).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(!fs::read_to_string(&d.path).unwrap().contains("secret"));
        fs::File::open(&d.path).unwrap().set_modified(std::time::SystemTime::now() - TTL).unwrap();
        assert!(reopened.read().is_none());
        reopened.save(&json!([{"id":"session:1", "name":"build"}]));
        assert!(reopened.read().is_some(), "unchanged live names renew their TTL");
        d.save(&json!({}));
        assert_eq!(reopened.read(), Some(json!([])));
        fs::write(&d.path, "partial").unwrap();
        assert!(reopened.read().is_none());
        fs::remove_dir_all(dir).unwrap();
    }
}
