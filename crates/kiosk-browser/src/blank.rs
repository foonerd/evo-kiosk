// Copyright (c) 2026 Just a Nerd
// SPDX-License-Identifier: BUSL-1.1

//! Screen blank flag.
//!
//! `evo-kiosk-screen` puts the screen to sleep in one of two ways.
//! When it blanks instead of powering the output off, it creates a
//! flag file and removes it again on wake. While the file exists
//! the kiosk shell covers the page with a black surface; the output
//! itself stays driven, so neither sleep nor wake is a modeset.
//!
//! The flag lives in the session runtime directory, which both
//! processes share and which does not outlive the session.
//!
//! The shell answers with a second file, present for exactly as long
//! as the cover is on screen. `evo-kiosk-screen` reads it to tell a
//! blank screen from a blank request nobody honoured.

use std::path::{Path, PathBuf};

/// File name of the blank flag inside the runtime directory.
pub const BLANK_FLAG_NAME: &str = "evo-kiosk-blank";

/// File name of the "cover is on screen" answer.
pub const BLANK_SHOWN_NAME: &str = "evo-kiosk-blank.shown";

/// Directory used when `XDG_RUNTIME_DIR` is unset or empty. Matches
/// the fallback in `evo-kiosk-screen`.
pub const RUNTIME_DIR_FALLBACK: &str = "/tmp";

/// Path of the blank flag for the given `XDG_RUNTIME_DIR` value.
pub fn blank_flag_path_in(runtime_dir: Option<&str>) -> PathBuf {
    let dir = runtime_dir
        .filter(|d| !d.is_empty())
        .unwrap_or(RUNTIME_DIR_FALLBACK);
    Path::new(dir).join(BLANK_FLAG_NAME)
}

/// Path of the blank flag for this process's environment.
pub fn blank_flag_path() -> PathBuf {
    blank_flag_path_in(std::env::var("XDG_RUNTIME_DIR").ok().as_deref())
}

/// Whether the screen is asked to be blank right now.
pub fn blank_requested(flag: &Path) -> bool {
    flag.symlink_metadata().is_ok()
}

/// Path of the "cover is on screen" answer that belongs to `flag`.
pub fn blank_shown_path(flag: &Path) -> PathBuf {
    flag.with_file_name(BLANK_SHOWN_NAME)
}

/// Record whether the cover is on screen. Best effort: the cover
/// works without the answer file, only the report of it is lost.
pub fn record_cover_shown(shown_file: &Path, shown: bool) -> std::io::Result<()> {
    if shown {
        std::fs::write(shown_file, b"")
    } else {
        match std::fs::remove_file(shown_file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_sits_in_the_runtime_dir() {
        assert_eq!(
            blank_flag_path_in(Some("/run/user/1000")),
            PathBuf::from("/run/user/1000/evo-kiosk-blank")
        );
    }

    #[test]
    fn unset_or_empty_runtime_dir_falls_back() {
        assert_eq!(
            blank_flag_path_in(None),
            PathBuf::from("/tmp/evo-kiosk-blank")
        );
        assert_eq!(
            blank_flag_path_in(Some("")),
            PathBuf::from("/tmp/evo-kiosk-blank")
        );
    }

    #[test]
    fn requested_follows_the_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let flag = blank_flag_path_in(dir.path().to_str());
        assert!(!blank_requested(&flag));
        std::fs::write(&flag, b"").expect("create flag");
        assert!(blank_requested(&flag));
        std::fs::remove_file(&flag).expect("remove flag");
        assert!(!blank_requested(&flag));
    }

    #[test]
    fn the_answer_file_sits_beside_the_flag() {
        let flag = blank_flag_path_in(Some("/run/user/1000"));
        assert_eq!(
            blank_shown_path(&flag),
            PathBuf::from("/run/user/1000/evo-kiosk-blank.shown")
        );
    }

    #[test]
    fn recording_the_cover_creates_and_removes_the_answer() {
        let dir = tempfile::tempdir().expect("tempdir");
        let shown = blank_shown_path(&blank_flag_path_in(dir.path().to_str()));
        // Hiding a cover that was never shown is not an error.
        record_cover_shown(&shown, false).expect("remove absent");
        record_cover_shown(&shown, true).expect("create");
        assert!(shown.exists());
        record_cover_shown(&shown, true).expect("create again");
        record_cover_shown(&shown, false).expect("remove");
        assert!(!shown.exists());
    }

    #[test]
    fn the_screen_helper_uses_the_same_flag() {
        // The shell script and this module must agree on the name
        // and on the fallback directory, or a blank request is
        // written where nobody reads it.
        let helper = include_str!("../../../layer/bin/evo-kiosk-screen");
        assert!(
            helper.contains(&format!("BLANK_FLAG=\"${{RUN_DIR}}/{BLANK_FLAG_NAME}\"")),
            "evo-kiosk-screen writes a different flag file"
        );
        assert!(
            helper.contains(&format!(
                "RUN_DIR=\"${{XDG_RUNTIME_DIR:-{RUNTIME_DIR_FALLBACK}}}\""
            )),
            "evo-kiosk-screen falls back to a different directory"
        );
        assert!(
            helper.contains(&format!("BLANK_SHOWN=\"${{RUN_DIR}}/{BLANK_SHOWN_NAME}\"")),
            "evo-kiosk-screen reads a different answer file"
        );
    }
}
