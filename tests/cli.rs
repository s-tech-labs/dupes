// Tests for dupes: every website example and flag, help, version and exit status, end to end.
//
// Copyright (c) 2026 S-Tech Solutions — https://stech-sol.com
// SPDX-License-Identifier: MIT

use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

const DESCRIPTION: &str =
    "Duplicate file finder using SHA256 content hashing. Finds identical files across directories.";

/// ```text
/// photos/beach.jpg     \
/// photos/beach (1).jpg  > identical, 1.5 MB each
/// backups/beach.jpg    /
/// documents/report.txt  \ identical, small
/// backups/report.txt    /
/// documents/notes.txt   unique
/// .trash/beach.jpg      identical to the photos, but hidden
/// ```
fn library() -> TempDir {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    for d in ["photos", "backups", "documents", ".trash"] {
        fs::create_dir(root.join(d)).unwrap();
    }
    let photo = vec![42u8; 3 * 512 * 1024];
    fs::write(root.join("photos/beach.jpg"), &photo).unwrap();
    fs::write(root.join("photos/beach (1).jpg"), &photo).unwrap();
    fs::write(root.join("backups/beach.jpg"), &photo).unwrap();
    fs::write(root.join(".trash/beach.jpg"), &photo).unwrap();
    fs::write(root.join("documents/report.txt"), "quarterly report\n").unwrap();
    fs::write(root.join("backups/report.txt"), "quarterly report\n").unwrap();
    fs::write(root.join("documents/notes.txt"), "different notes!\n").unwrap();
    dir
}

fn dupes(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dupes"))
        .args(args)
        .current_dir(cwd)
        .output()
        .expect("run dupes")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn example_current_directory() {
    // dupes .
    let lib = library();
    let out = dupes(lib.path(), &["."]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "3 copies (1.50 MB each, 3.00 MB wasted)\n\
         \x20 ./backups/beach.jpg\n\
         \x20 ./photos/beach (1).jpg\n\
         \x20 ./photos/beach.jpg\n\
         \n\
         2 copies (17 B each, 17 B wasted)\n\
         \x20 ./backups/report.txt\n\
         \x20 ./documents/report.txt\n\
         \n\
         Summary: 2 duplicate groups, 3 duplicate files, 3.00 MB wasted\n"
    );
    // Progress goes to stderr so stdout stays clean for scripts.
    assert!(stderr(&out).contains("Scanning ."));
}

#[test]
fn example_min_size() {
    // dupes --min-size 1MB ~/photos
    let lib = library();
    let out = dupes(lib.path(), &["--min-size", "1MB", "photos"]);
    assert!(out.status.success());
    let text = stdout(&out);
    assert!(text.starts_with("2 copies (1.50 MB each, 1.50 MB wasted)\n"));
    assert!(text.contains("Summary: 1 duplicate groups, 1 duplicate files, 1.50 MB wasted"));

    let out = dupes(lib.path(), &["-s", "2MB", "photos"]);
    assert_eq!(stdout(&out), "No duplicate files found (scanned 0 files)\n");
}

#[test]
fn example_across_directories() {
    // dupes ~/documents ~/backups
    let lib = library();
    let out = dupes(lib.path(), &["documents", "backups"]);
    assert!(out.status.success());
    assert_eq!(
        stdout(&out),
        "2 copies (17 B each, 17 B wasted)\n  backups/report.txt\n  documents/report.txt\n\n\
         Summary: 1 duplicate groups, 1 duplicate files, 0.00 MB wasted\n"
    );
}

#[test]
fn hidden_flag() {
    let lib = library();
    let out = dupes(lib.path(), &["--hidden", "-q", "."]);
    assert!(stdout(&out).starts_with("4 copies"));
    assert!(stdout(&out).contains("./.trash/beach.jpg"));
}

#[test]
fn depth_flags() {
    let lib = library();
    // The scanned folder is depth 0, its files depth 1, photos/x depth 2.
    let out = dupes(lib.path(), &["--max-depth", "1", "-q", "."]);
    assert_eq!(stdout(&out), "No duplicate files found (scanned 0 files)\n");
    let out = dupes(lib.path(), &["-D", "2", "-d", "2", "-q", "."]);
    assert!(stdout(&out).starts_with("3 copies"));
    let out = dupes(lib.path(), &["--min-depth", "3", "-q", "."]);
    assert_eq!(stdout(&out), "No duplicate files found (scanned 0 files)\n");
}

#[test]
fn quiet_flag_suppresses_progress() {
    let lib = library();
    for flag in ["-q", "--quiet"] {
        let out = dupes(lib.path(), &[flag, "."]);
        assert!(out.status.success());
        assert_eq!(stderr(&out), "");
    }
}

#[test]
fn version_flag_prints_the_banner() {
    let lib = library();
    let expected = format!(
        "==> S-Tech Labs / dupes v{} <==

  Description:  {DESCRIPTION}
  Repo:         https://github.com/s-tech-labs/dupes
  License:      MIT
  Copyright:    (c) 2026 S-Tech Solutions — https://stech-sol.com

  Part of S-Tech Labs — https://labs.stech-sol.com
",
        env!("CARGO_PKG_VERSION")
    );
    for flag in ["--version", "-V"] {
        let out = dupes(lib.path(), &[flag]);
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(stdout(&out), expected);
        assert_eq!(stderr(&out), "");
    }
}

#[test]
fn help_flag_documents_every_option() {
    let lib = library();
    let out = dupes(lib.path(), &["--help"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout(&dupes(lib.path(), &["-h"])), stdout(&out));
    let text = stdout(&out);

    let title = format!("dupes v{} — {DESCRIPTION}\n\n", env!("CARGO_PKG_VERSION"));
    assert!(text.starts_with(&title), "{text}");
    for option in [
        "-s, --min-size <SIZE>",
        "-d, --min-depth <N>",
        "-D, --max-depth <N>",
        "    --hidden",
        "-q, --quiet",
        "-h, --help",
        "-V, --version",
    ] {
        assert!(
            text.contains(&format!("\n  {option}  ")),
            "help is missing {option}"
        );
    }
    for example in [
        "dupes .",
        "dupes --min-size 1MB ~/photos",
        "dupes ~/documents ~/backups",
    ] {
        assert!(
            text.contains(&format!("\n  {example}\n")),
            "help is missing {example}"
        );
    }

    // Sections appear once each, in the house order.
    let mut from = 0;
    for heading in [
        "\nUsage:\n",
        "\nOptions:\n",
        "\nExamples:\n",
        "\nExit status:\n",
    ] {
        assert_eq!(text.matches(heading).count(), 1, "{heading:?}");
        let at = text.find(heading).unwrap();
        assert!(at > from, "{heading:?} is out of order");
        from = at;
    }
    assert!(text.contains("\n  2  Usage error (bad option or argument)\n"));
    assert!(text.ends_with("\n\nManual: https://labs.stech-sol.com/tools/dupes\n"));
    for line in text.lines().skip(1) {
        assert!(line.chars().count() <= 80, "line too long: {line}");
    }
}

#[test]
fn no_arguments_shows_the_help() {
    let lib = library();
    let out = dupes(lib.path(), &[]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout(&out), stdout(&dupes(lib.path(), &["--help"])));
}

#[test]
fn unknown_option_is_a_usage_error() {
    let lib = library();
    let out = dupes(lib.path(), &["--bogus"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stdout(&out), "");
    assert_eq!(
        stderr(&out),
        "dupes: unknown option '--bogus'\nRun 'dupes --help' for usage.\n"
    );
}

#[test]
fn errors() {
    let lib = library();
    for (args, message) in [
        (&["--min-size", "lots"][..], "dupes: invalid size 'lots'\n"),
        (&["-D"][..], "dupes: option '-D' requires a value\n"),
        (&["--min-depth", "x"][..], "dupes: invalid depth 'x'\n"),
    ] {
        let out = dupes(lib.path(), args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        let err = stderr(&out);
        assert!(err.starts_with(message), "{args:?}: {err}");
        assert!(
            err.ends_with("\nRun 'dupes --help' for usage.\n"),
            "{args:?}: {err}"
        );
    }

    // A path that cannot be read is reported, and the exit status is 1.
    let out = dupes(lib.path(), &["-q", "no-such-dir"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("no-such-dir"));
}
