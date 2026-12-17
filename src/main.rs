// dupes — Duplicate file finder using SHA256 content hashing. Finds identical files across directories.
//
// Copyright (c) 2026 S-Tech Solutions — https://stech-sol.com
// SPDX-License-Identifier: MIT
// https://github.com/s-tech-labs/dupes · https://labs.stech-sol.com/tools/dupes

use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs;
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process;
use walkdir::{DirEntry, WalkDir};

const VERSION: &str = "0.1.1";
const DESCRIPTION: &str =
    "Duplicate file finder using SHA256 content hashing. Finds identical files across directories.";

const HELP: &str = "\
Usage:
  dupes [options] <PATH>...

Options:
  -s, --min-size <SIZE>   Minimum file size, e.g. 500, 1KB, 1MB, 2GB
  -d, --min-depth <N>     Minimum directory depth; the given path is depth 0
                          (default: 0)
  -D, --max-depth <N>     Maximum directory depth (default: no limit)
      --hidden            Include hidden files and directories
  -q, --quiet             Suppress progress output
  -h, --help              Show this help and exit
  -V, --version           Show version and licence and exit

Examples:
  dupes .
  dupes --min-size 1MB ~/photos
  dupes ~/documents ~/backups
  dupes -q --hidden -D 2 ~/downloads

Notes:
  Files are grouped by size first, and only same-size files are hashed
  (SHA-256). Empty files and symlinks are always skipped; hidden files and
  directories are skipped unless --hidden is given. 1 KB is 1024 bytes.
  Progress goes to stderr and results to stdout. With options but no PATH,
  the current directory is scanned.

Exit status:
  0  The scan finished, whether or not duplicates were found
  1  Some files or paths could not be read
  2  Usage error (bad option or argument)

Manual: https://labs.stech-sol.com/tools/dupes
";

/// The --version banner, built from VERSION and DESCRIPTION so it cannot drift.
fn version_text() -> String {
    format!(
        "==> S-Tech Labs / dupes v{VERSION} <==

  Description:  {DESCRIPTION}
  Repo:         https://github.com/s-tech-labs/dupes
  License:      MIT
  Copyright:    (c) 2026 S-Tech Solutions — https://stech-sol.com

  Part of S-Tech Labs — https://labs.stech-sol.com
"
    )
}

fn help_text() -> String {
    format!("dupes v{VERSION} — {DESCRIPTION}\n\n{HELP}")
}

/// Prints help or version text. A closed pipe (`dupes --help | head`) is not an error.
fn print_stdout(text: &str) {
    let mut out = io::stdout().lock();
    let _ = out.write_all(text.as_bytes()).and_then(|_| out.flush());
}

/// Reports a usage error and exits with status 2.
fn usage_error(msg: &str) -> ! {
    eprintln!("dupes: {msg}");
    eprintln!("Run 'dupes --help' for usage.");
    process::exit(2);
}

#[derive(Debug, PartialEq)]
enum Command {
    Help,
    Version,
    Scan(Options),
}

#[derive(Debug, Default, PartialEq)]
struct Options {
    min_size: Option<u64>,
    min_depth: Option<usize>,
    max_depth: Option<usize>,
    hidden: bool,
    quiet: bool,
    paths: Vec<String>,
}

/// Parses the arguments that follow the program name.
fn parse_args(args: &[String]) -> Result<Command, String> {
    let mut opts = Options::default();
    let mut only_paths = false;

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if only_paths || !arg.starts_with('-') || arg == "-" {
            opts.paths.push(arg.to_string());
            i += 1;
            continue;
        }
        let mut value = || {
            i += 1;
            args.get(i)
                .map(|s| s.as_str())
                .ok_or_else(|| format!("option '{arg}' requires a value"))
        };
        match arg {
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "-s" | "--min-size" => {
                let v = value()?;
                opts.min_size = Some(parse_size(v).ok_or(format!("invalid size '{v}'"))?);
            }
            "-d" | "--min-depth" => {
                let v = value()?;
                opts.min_depth = Some(v.parse().map_err(|_| format!("invalid depth '{v}'"))?);
            }
            "-D" | "--max-depth" => {
                let v = value()?;
                opts.max_depth = Some(v.parse().map_err(|_| format!("invalid depth '{v}'"))?);
            }
            "--hidden" => opts.hidden = true,
            "-q" | "--quiet" => opts.quiet = true,
            "--" => only_paths = true,
            _ => return Err(format!("unknown option '{arg}'")),
        }
        i += 1;
    }

    if opts.paths.is_empty() {
        opts.paths.push(".".to_string());
    }
    Ok(Command::Scan(opts))
}

/// Parses sizes such as `500`, `500B`, `1KB`, `1.5MB`, `2G` (1 KB = 1024 bytes).
fn parse_size(s: &str) -> Option<u64> {
    let s = s.trim().to_lowercase();
    let split = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    let (number, unit) = s.split_at(split);
    let multiplier: u64 = match unit.trim() {
        "" | "b" => 1,
        "k" | "kb" | "kib" => 1 << 10,
        "m" | "mb" | "mib" => 1 << 20,
        "g" | "gb" | "gib" => 1 << 30,
        "t" | "tb" | "tib" => 1 << 40,
        _ => return None,
    };
    if number.is_empty() {
        return None;
    }
    if let Ok(whole) = number.parse::<u64>() {
        return whole.checked_mul(multiplier);
    }
    let value = number.parse::<f64>().ok()? * multiplier as f64;
    if !value.is_finite() || value < 0.0 || value > u64::MAX as f64 {
        return None;
    }
    Some(value.round() as u64)
}

fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

fn hash_file(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn is_hidden(entry: &DirEntry) -> bool {
    // The paths given on the command line are always scanned, even `.` or `~/.config`.
    entry.depth() > 0 && entry.file_name().to_string_lossy().starts_with('.')
}

/// Identifies a file on disk so the same file reached twice (overlapping
/// paths, hard links) is not reported as a duplicate of itself.
#[cfg(unix)]
fn file_id(meta: &fs::Metadata, _path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    Some((meta.dev(), meta.ino()))
}

#[cfg(not(unix))]
fn file_id(_meta: &fs::Metadata, _path: &Path) -> Option<(u64, u64)> {
    None
}

/// The outcome of a scan.
#[derive(Debug, Default)]
struct Report {
    files_scanned: u64,
    /// Groups of identical files, largest first; each group's paths are sorted.
    groups: Vec<(u64, Vec<PathBuf>)>,
    errors: u64,
}

impl Report {
    fn duplicate_files(&self) -> u64 {
        self.groups.iter().map(|(_, f)| f.len() as u64 - 1).sum()
    }

    fn wasted_bytes(&self) -> u64 {
        self.groups
            .iter()
            .map(|(size, f)| size * (f.len() as u64 - 1))
            .sum()
    }
}

fn scan(opts: &Options, progress: &mut dyn FnMut(&str)) -> Report {
    let mut report = Report::default();
    let mut by_size: BTreeMap<u64, Vec<PathBuf>> = BTreeMap::new();
    let mut seen: HashSet<(u64, u64)> = HashSet::new();
    let mut seen_paths: HashSet<PathBuf> = HashSet::new();

    // First pass: group files by size (cheap).
    for root in &opts.paths {
        progress(&format!("Scanning {root} ..."));
        // min_depth is applied below rather than with WalkDir::min_depth,
        // because entries WalkDir skips for depth never reach filter_entry,
        // which would let hidden directories through.
        let walker = WalkDir::new(root)
            .max_depth(opts.max_depth.unwrap_or(usize::MAX))
            .follow_links(false)
            .sort_by_file_name()
            .into_iter()
            .filter_entry(|e| opts.hidden || !is_hidden(e));

        for entry in walker {
            let entry = match entry {
                Ok(e) => e,
                Err(e) => {
                    eprintln!("dupes: {e}");
                    report.errors += 1;
                    continue;
                }
            };
            if !entry.file_type().is_file() || entry.depth() < opts.min_depth.unwrap_or(0) {
                continue;
            }
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(e) => {
                    eprintln!("dupes: {e}");
                    report.errors += 1;
                    continue;
                }
            };
            let path = entry.into_path();
            let first_sighting = match file_id(&meta, &path) {
                Some(id) => seen.insert(id),
                None => seen_paths.insert(fs::canonicalize(&path).unwrap_or(path.clone())),
            };
            if !first_sighting {
                continue;
            }
            let size = meta.len();
            if size == 0 || opts.min_size.is_some_and(|min| size < min) {
                continue;
            }
            report.files_scanned += 1;
            by_size.entry(size).or_default().push(path);
        }
    }

    // Second pass: hash only files that share a size with another file.
    let candidates: Vec<(u64, Vec<PathBuf>)> = by_size
        .into_iter()
        .filter(|(_, files)| files.len() > 1)
        .collect();
    let to_hash: usize = candidates.iter().map(|(_, f)| f.len()).sum();
    progress(&format!(
        "Found {} files; hashing {to_hash} same-size candidates ...",
        report.files_scanned
    ));

    let mut by_hash: BTreeMap<(u64, String), Vec<PathBuf>> = BTreeMap::new();
    for (size, files) in candidates {
        for path in files {
            match hash_file(&path) {
                Ok(hash) => by_hash.entry((size, hash)).or_default().push(path),
                Err(e) => {
                    eprintln!("dupes: cannot read '{}': {e}", path.display());
                    report.errors += 1;
                }
            }
        }
    }

    report.groups = by_hash
        .into_iter()
        .filter(|(_, files)| files.len() > 1)
        .map(|((size, _), mut files)| {
            files.sort();
            (size, files)
        })
        .collect();
    // Biggest savings first.
    report
        .groups
        .sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    report
}

fn print_report(out: &mut dyn Write, report: &Report, color: bool) -> io::Result<()> {
    let (cyan, yellow, reset) = if color {
        ("\x1b[36m", "\x1b[33m", "\x1b[0m")
    } else {
        ("", "", "")
    };
    if report.groups.is_empty() {
        return writeln!(
            out,
            "No duplicate files found (scanned {} files)",
            report.files_scanned
        );
    }
    for (size, files) in &report.groups {
        let wasted = size * (files.len() as u64 - 1);
        writeln!(
            out,
            "{cyan}{} copies ({} each, {} wasted){reset}",
            files.len(),
            format_size(*size),
            format_size(wasted)
        )?;
        for f in files {
            writeln!(out, "  {}", f.display())?;
        }
        writeln!(out)?;
    }
    writeln!(
        out,
        "{yellow}Summary: {} duplicate groups, {} duplicate files, {:.2} MB wasted{reset}",
        report.groups.len(),
        report.duplicate_files(),
        report.wasted_bytes() as f64 / (1024.0 * 1024.0)
    )
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();

    // With no arguments at all, show the help rather than scanning.
    if args.is_empty() {
        print_stdout(&help_text());
        return;
    }

    let opts = match parse_args(&args) {
        Ok(Command::Help) => {
            print_stdout(&help_text());
            return;
        }
        Ok(Command::Version) => {
            print_stdout(&version_text());
            return;
        }
        Ok(Command::Scan(opts)) => opts,
        Err(e) => usage_error(&e),
    };

    let quiet = opts.quiet;
    let mut progress = |msg: &str| {
        if !quiet {
            eprintln!("{msg}");
        }
    };
    let report = scan(&opts, &mut progress);

    let color = io::stdout().is_terminal() && env::var_os("NO_COLOR").is_none_or(|v| v.is_empty());
    let mut stdout = io::stdout().lock();
    if let Err(e) = print_report(&mut stdout, &report, color).and_then(|_| stdout.flush()) {
        if e.kind() != io::ErrorKind::BrokenPipe {
            eprintln!("dupes: {e}");
            process::exit(1);
        }
    }
    if report.errors > 0 {
        process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn opts(list: &[&str]) -> Options {
        match parse_args(&args(list)) {
            Ok(Command::Scan(o)) => o,
            other => panic!("expected options, got {other:?}"),
        }
    }

    fn scan_quietly(opts: &Options) -> Report {
        scan(opts, &mut |_| {})
    }

    fn names(dir: &TempDir, report: &Report) -> Vec<Vec<String>> {
        report
            .groups
            .iter()
            .map(|(_, files)| {
                files
                    .iter()
                    .map(|f| {
                        f.strip_prefix(dir.path())
                            .unwrap()
                            .to_string_lossy()
                            .into_owned()
                    })
                    .collect()
            })
            .collect()
    }

    /// photos/a.jpg == photos/copy.jpg == backup/a.jpg (3 x 2000 bytes)
    /// docs/x.txt == docs/deep/y.txt (2 x 10 bytes)
    /// .hidden/a.jpg == photos/a.jpg (hidden), unique.txt, empty1 == empty2
    fn tree() -> TempDir {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        for d in ["photos", "backup", "docs/deep", ".hidden"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        let photo = vec![7u8; 2000];
        fs::write(root.join("photos/a.jpg"), &photo).unwrap();
        fs::write(root.join("photos/copy.jpg"), &photo).unwrap();
        fs::write(root.join("backup/a.jpg"), &photo).unwrap();
        fs::write(root.join(".hidden/a.jpg"), &photo).unwrap();
        fs::write(root.join("docs/x.txt"), b"0123456789").unwrap();
        fs::write(root.join("docs/deep/y.txt"), b"0123456789").unwrap();
        fs::write(root.join("docs/z.txt"), b"9876543210").unwrap();
        fs::write(root.join("unique.txt"), b"only one").unwrap();
        fs::write(root.join("empty1"), b"").unwrap();
        fs::write(root.join("empty2"), b"").unwrap();
        dir
    }

    fn scan_dir(dir: &TempDir, extra: &[&str]) -> Report {
        let mut list = extra.to_vec();
        let root = dir.path().to_str().unwrap().to_string();
        list.push(&root);
        scan_quietly(&opts(&list))
    }

    #[test]
    fn version_constant_matches_manifest() {
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn parse_every_flag() {
        assert_eq!(parse_args(&args(&["-V"])), Ok(Command::Version));
        assert_eq!(parse_args(&args(&["--version"])), Ok(Command::Version));
        assert_eq!(parse_args(&args(&["-h"])), Ok(Command::Help));
        assert_eq!(parse_args(&args(&["--help"])), Ok(Command::Help));

        let o = opts(&[
            "--min-size",
            "1MB",
            "--min-depth",
            "1",
            "--max-depth",
            "3",
            "--hidden",
            "--quiet",
            "a",
            "b",
        ]);
        assert_eq!(o.min_size, Some(1024 * 1024));
        assert_eq!((o.min_depth, o.max_depth), (Some(1), Some(3)));
        assert!(o.hidden && o.quiet);
        assert_eq!(o.paths, vec!["a", "b"]);

        let o = opts(&["-s", "1KB", "-d", "2", "-D", "4", "-q"]);
        assert_eq!(o.min_size, Some(1024));
        assert_eq!((o.min_depth, o.max_depth), (Some(2), Some(4)));
        assert!(o.quiet && !o.hidden);
        assert_eq!(o.paths, vec!["."]);
    }

    #[test]
    fn parse_errors() {
        for bad in [
            &["-s"][..],
            &["-s", "big"],
            &["-d", "x"],
            &["-D"],
            &["-D", "-1"],
            &["--bogus"],
        ] {
            assert!(parse_args(&args(bad)).is_err(), "{bad:?} should fail");
        }
    }

    #[test]
    fn parse_sizes() {
        assert_eq!(parse_size("1024"), Some(1024));
        assert_eq!(parse_size("500B"), Some(500));
        assert_eq!(parse_size("1KB"), Some(1024));
        assert_eq!(parse_size("1kb"), Some(1024));
        assert_eq!(parse_size("2MB"), Some(2 * 1024 * 1024));
        assert_eq!(parse_size("2M"), Some(2 * 1024 * 1024));
        assert_eq!(parse_size("1.5MB"), Some(1024 * 1024 * 3 / 2));
        assert_eq!(parse_size("1GB"), Some(1024 * 1024 * 1024));
        assert_eq!(parse_size("1 GB"), Some(1024 * 1024 * 1024));
        assert_eq!(parse_size("abc"), None);
        assert_eq!(parse_size("MB"), None);
        assert_eq!(parse_size("5XB"), None);
        assert_eq!(parse_size("99999999999999999999GB"), None);
        assert_eq!(parse_size("20000000000TB"), None);
    }

    #[test]
    fn format_sizes() {
        assert_eq!(format_size(10), "10 B");
        assert_eq!(format_size(2048), "2.00 KB");
        assert_eq!(format_size(3 * 1024 * 1024 / 2), "1.50 MB");
    }

    #[test]
    fn hashes() -> io::Result<()> {
        let dir = TempDir::new()?;
        let (a, b, c) = (
            dir.path().join("a"),
            dir.path().join("b"),
            dir.path().join("c"),
        );
        fs::write(&a, b"hello world")?;
        fs::write(&b, b"hello world")?;
        fs::write(&c, b"hello")?;
        assert_eq!(hash_file(&a)?, hash_file(&b)?);
        assert_ne!(hash_file(&a)?, hash_file(&c)?);
        assert_eq!(
            hash_file(&a)?,
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
        );
        Ok(())
    }

    #[test]
    fn finds_groups_largest_first_and_skips_hidden_and_empty() {
        let dir = tree();
        let report = scan_dir(&dir, &[]);
        assert_eq!(
            names(&dir, &report),
            vec![
                vec!["backup/a.jpg", "photos/a.jpg", "photos/copy.jpg"],
                vec!["docs/deep/y.txt", "docs/x.txt"],
            ]
        );
        assert_eq!(report.duplicate_files(), 3);
        assert_eq!(report.wasted_bytes(), 2 * 2000 + 10);
        // 3 photos + 3 docs + unique.txt; hidden and empty files are not counted.
        assert_eq!(report.files_scanned, 7);
    }

    #[test]
    fn hidden_flag_includes_dot_directories() {
        let dir = tree();
        let report = scan_dir(&dir, &["--hidden"]);
        assert_eq!(report.groups[0].1.len(), 4);
    }

    #[test]
    fn min_size_filter() {
        let dir = tree();
        let report = scan_dir(&dir, &["--min-size", "1KB"]);
        assert_eq!(names(&dir, &report).len(), 1);
        assert_eq!(report.groups[0].0, 2000);
    }

    #[test]
    fn depth_limits() {
        let dir = tree();
        // Depth 1 is the top level of the scanned folder; depth 2 is one folder down.
        let report = scan_dir(&dir, &["--max-depth", "2"]);
        assert_eq!(
            names(&dir, &report),
            vec![vec!["backup/a.jpg", "photos/a.jpg", "photos/copy.jpg"]]
        );
        let report = scan_dir(&dir, &["--min-depth", "3"]);
        assert!(report.groups.is_empty());
        assert_eq!(report.files_scanned, 1);
    }

    #[test]
    fn min_depth_still_skips_hidden_directories() {
        let dir = tree();
        let report = scan_dir(&dir, &["--min-depth", "2"]);
        assert_eq!(report.groups[0].1.len(), 3);
    }

    #[test]
    fn overlapping_paths_do_not_duplicate_a_file() {
        let dir = tree();
        let docs = dir.path().join("docs");
        let report = scan_quietly(&opts(&[
            dir.path().to_str().unwrap(),
            docs.to_str().unwrap(),
        ]));
        assert_eq!(report.duplicate_files(), 3);
    }

    #[cfg(unix)]
    #[test]
    fn hard_links_and_symlinks_are_not_duplicates() {
        let dir = TempDir::new().unwrap();
        let a = dir.path().join("a.bin");
        fs::write(&a, vec![1u8; 100]).unwrap();
        fs::hard_link(&a, dir.path().join("hard.bin")).unwrap();
        std::os::unix::fs::symlink(&a, dir.path().join("soft.bin")).unwrap();
        let report = scan_dir(&dir, &[]);
        assert!(report.groups.is_empty());
    }

    #[test]
    fn report_output() {
        let dir = tree();
        let report = scan_dir(&dir, &[]);
        let mut out = Vec::new();
        print_report(&mut out, &report, false).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("3 copies (1.95 KB each, 3.91 KB wasted)\n"));
        assert!(text.contains("2 copies (10 B each, 10 B wasted)\n"));
        assert!(text.ends_with("Summary: 2 duplicate groups, 3 duplicate files, 0.00 MB wasted\n"));
        assert!(!text.contains('\x1b'));

        let mut out = Vec::new();
        print_report(&mut out, &Report::default(), true).unwrap();
        assert_eq!(out, b"No duplicate files found (scanned 0 files)\n");
    }
}
