dupes 0.1.1
Duplicate file finder using SHA256 content hashing. Finds identical files
across directories.

A fast duplicate file detector that uses SHA256 hashing to find identical
files anywhere on your filesystem. Uses a two-pass strategy: first groups
files by size (cheap), then hashes only same-size candidates (expensive).
Reports wasted disk space. Respects hidden file skipping, depth limits, and
minimum size thresholds. Essential for reclaiming disk space in large photo,
backup, or document collections.

  Version:   0.1.1
  Language:  Rust
  Platform:  Linux x86-64 (static binary)
  Licence:   MIT
  Manual:    https://labs.stech-sol.com/tools/dupes
  Source:    https://github.com/s-tech-labs/dupes

FEATURES
  - Two-pass dedup: size grouping (fast) then SHA256 hashing (accurate)
  - Reports wasted disk space per duplicate group and in total
  - Minimum file size filter (-s)
  - Directory depth limits (-d, -D)
  - Colour-coded output with group summaries

INSTALL
  curl -LO https://labs.stech-sol.com/downloads/dupes/0.1.1/dupes_linux_amd64
  chmod +x dupes_linux_amd64
  sudo mv dupes_linux_amd64 /usr/local/bin/dupes

  Check the download against the published SHA-256 checksums:
    curl -LO https://labs.stech-sol.com/downloads/dupes/0.1.1/dupes_0.1.1_checksums.txt
    sha256sum --check --ignore-missing dupes_0.1.1_checksums.txt

USAGE
  dupes v0.1.1 — Duplicate file finder using SHA256 content hashing. Finds identical files across directories.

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

REQUIREMENTS
  - None for the binary. Building needs a stable Rust toolchain with Cargo.
  - Dependencies: sha2 and walkdir crates — single Rust binary, no runtime
    needed

BUILD FROM SOURCE
  git clone https://github.com/s-tech-labs/dupes.git
  cd dupes
  cargo build --release --locked
  ./target/release/dupes --version

TEST
  cargo test --locked

LICENCE
  MIT. Copyright (c) 2026 S-Tech Solutions. See LICENSE.

---
Part of S-Tech Labs (https://labs.stech-sol.com), the open source side of
S-Tech Solutions (https://stech-sol.com). For work bigger than a small tool,
Corporate IO (https://corporate-io.com) is S-Tech's custom software house.
