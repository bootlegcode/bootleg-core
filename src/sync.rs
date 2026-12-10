//! Experimental file-sync v1 messages, separate from the base agent protocol.
use crate::{BuildCommit, SmugglerSessionId};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const SUBPROTOCOL: &str = "bootleg-sync-v1";
/// Supports complete, build-relative overlays in addition to raw uploads.
pub const OVERLAY_SUBPROTOCOL: &str = "bootleg-sync-overlay-v1";
pub const MAX_UPLOAD_BYTES: usize = 12 * 1024;

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    Put {
        path: String,
        expected_sha256: Option<String>,
        text: String,
    },
    Delete {
        path: String,
        expected_sha256: String,
    },
}
impl Change {
    pub fn path(&self) -> &str {
        match self {
            Self::Put { path, .. } | Self::Delete { path, .. } => path,
        }
    }
    pub fn expected(&self) -> Option<&str> {
        match self {
            Self::Put {
                expected_sha256, ..
            } => expected_sha256.as_deref(),
            Self::Delete {
                expected_sha256, ..
            } => Some(expected_sha256),
        }
    }
}

pub fn valid_changes(changes: &[Change]) -> bool {
    let mut paths = HashSet::new();
    (1..=64).contains(&changes.len())
        && changes.iter().all(|change| {
            let path = change.path();
            path.len() <= 1024
                && !path.contains('\\')
                && !path.chars().any(char::is_control)
                && path.split('/').all(|part| {
                    !matches!(part, "" | "." | "..") && !part.eq_ignore_ascii_case(".git")
                })
                && change.expected().is_none_or(|hash| {
                    hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
                })
                && paths.insert(path)
        })
        && paths.iter().all(|path| {
            path.match_indices('/')
                .all(|(i, _)| !paths.contains(&path[..i]))
        })
}

#[derive(Serialize)]
pub struct Upload<'a> {
    pub smuggler_session_id: &'a SmugglerSessionId,
    pub changes: &'a [Change],
}

/// Empty changes restore the original build files, including removing previous additions.
#[derive(Serialize)]
pub struct OverlayUpload<'a> {
    pub smuggler_session_id: &'a SmugglerSessionId,
    pub build_commit: &'a BuildCommit,
    pub changes: &'a [Change],
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Dispatch {
    Sync {
        sync_id: String,
        smuggler_session_id: SmugglerSessionId,
        #[serde(default)]
        build_commit: Option<BuildCommit>,
        changes: Vec<Change>,
    },
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ApplyStatus {
    Applied,
    Rejected,
    Unknown,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Reply<'a> {
    SyncResult {
        sync_id: &'a str,
        smuggler_session_id: &'a SmugglerSessionId,
        status: ApplyStatus,
    },
}

#[derive(Deserialize, Serialize)]
pub struct Receipt {
    pub sync_id: String,
    pub status: ReceiptStatus,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptStatus {
    Applied,
    Rejected,
    NotDispatched,
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_paths_and_digests() {
        let put = |path: &str| Change::Put {
            path: path.into(),
            expected_sha256: None,
            text: "".into(),
        };
        assert!(valid_changes(&[put("app/a"), put("app/b")]));
        for invalid in ["", "../a", "/a", "a//b", "a/.GIT/b", "a\\b", "a\nb"] {
            assert!(!valid_changes(&[put(invalid)]));
        }
        assert!(!valid_changes(&[put("a/b"), put("a")]));
        assert!(!valid_changes(&[put("a"), put("a")]));
        assert!(!valid_changes(&[Change::Delete {
            path: "a".into(),
            expected_sha256: "A".repeat(64)
        }]));
    }
}
