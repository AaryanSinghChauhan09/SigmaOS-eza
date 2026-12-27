//! sigmaos-eza — modern ls CLI.

#![forbid(unsafe_code)]

use sigmaos_eza_lib as eza;
use std::env;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
sigmaos-eza — modern ls (directory lister)

Usage: sigmaos-eza [OPTIONS] [PATH...]

Options:
  -a, --all           include hidden entries
  -A, --almost-all    like -a but skip . and ..
  -l                  long format
  -1                  one entry per line
  -F, --classify      append type indicator (/, @, |, =, %)
  -h                  human-readable sizes (with -l)
  -S                  sort by size (largest first)
  -t                  sort by mtime (newest first)
  -X                  sort by extension
  -r                  reverse sort order
  -R                  recursive listing
  -d, --dir           list directories themselves, not contents
  -L                  follow symlinks
      --color=WHEN    auto|always|never (default: auto)
      --icons=WHEN    accepted for compatibility (no-op)
      --etc-dir=DIR   passwd/group lookup dir (default /etc)
      --help          show this help
      --version       print version
";

fn is_tty() -> bool {
    io::stdout().is_terminal()
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut opts = eza::Opts::default();
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut etc_dir = PathBuf::from("/etc");
    let mut explicit_color: Option<eza::ColorMode> = None;
    let mut list_self = false;
    let mut tree = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-H" => {
                print!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "--version" => {
                println!("sigmaos-eza {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "-a" | "--all" | "-A" | "--almost-all" => opts.all = true,
            "-l" => opts.long = true,
            "-1" => opts.oneline = true,
            "-F" | "--classify" => opts.classify = true,
            "-h" => opts.human = true,
            "-S" => opts.sort = eza::SortKey::Size,
            "-t" => opts.sort = eza::SortKey::Mtime,
            "-X" => opts.sort = eza::SortKey::Ext,
            "-r" => opts.reverse = true,
            "-R" => opts.recursive = true,
            "-T" | "--tree" => tree = true,
            "-d" | "--dir" => list_self = true,
            "-L" => opts.dereference = true,
            "--color" => {
                i += 1;
                explicit_color = Some(match args.get(i).map(String::as_str) {
                    Some("always") => eza::ColorMode::Always,
                    Some("never") => eza::ColorMode::Never,
                    _ => eza::ColorMode::Auto,
                });
            }
            "--color=always" => explicit_color = Some(eza::ColorMode::Always),
            "--color=never" => explicit_color = Some(eza::ColorMode::Never),
            "--color=auto" => explicit_color = Some(eza::ColorMode::Auto),
            a if a.starts_with("--icons") => {}
            "--etc-dir" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("sigmaos-eza: --etc-dir requires a directory");
                    return ExitCode::from(2);
                }
                etc_dir = PathBuf::from(&args[i]);
            }
            a if a.starts_with("--etc-dir=") => {
                etc_dir = PathBuf::from(&a[11..]);
            }
            other if !other.starts_with('-') => paths.push(PathBuf::from(other)),
            other => {
                eprintln!("sigmaos-eza: unknown option: {other}");
                return ExitCode::from(2);
            }
        }
        i += 1;
    }

    if let Some(c) = explicit_color {
        opts.color = c;
    }
    let color = match opts.color {
        eza::ColorMode::Always => true,
        eza::ColorMode::Never => false,
        eza::ColorMode::Auto => is_tty(),
    };
    let maps = eza::load_id_maps(&etc_dir);

    if paths.is_empty() {
        paths.push(PathBuf::from("."));
    }

    // ls semantics: with multiple path args that are all directories,
    // print a "path:" header before each section.
    let multi = paths.len() > 1;
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let mut rc = ExitCode::SUCCESS;

    for (idx, p) in paths.iter().enumerate() {
        if list_self {
            // -d: list the path entry itself
            match eza::stat_entry(p, opts.dereference) {
                Ok(e) => {
                    if multi {
                        let _ = writeln!(out, "{}:", p.display());
                    }
                    let _ = write!(out, "{}", eza::render(&[e], &opts, color, &maps));
                }
                Err(e) => {
                    eprintln!("sigmaos-eza: {}: {e}", p.display());
                    rc = ExitCode::from(1);
                }
            }
            continue;
        }
        let meta = match std::fs::metadata(p) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("sigmaos-eza: {}: {e}", p.display());
                rc = ExitCode::from(1);
                continue;
            }
        };
        if !meta.is_dir() {
            // file arg: list it directly
            if let Ok(e) = eza::stat_entry(p, opts.dereference) {
                let _ = write!(out, "{}", eza::render(&[e], &opts, color, &maps));
            }
            continue;
        }
        if multi {
            let _ = writeln!(out, "{}:", p.display());
        }
        if tree {
            match eza::render_tree(p, &opts, color) {
                Ok(s) => {
                    let _ = write!(out, "{s}");
                }
                Err(e) => {
                    eprintln!("sigmaos-eza: {}: {e}", p.display());
                    rc = ExitCode::from(1);
                }
            }
        } else if opts.recursive {
            match eza::render_recursive(p, &opts, color, &maps) {
                Ok(s) => {
                    let _ = write!(out, "{s}");
                }
                Err(e) => {
                    eprintln!("sigmaos-eza: {}: {e}", p.display());
                    rc = ExitCode::from(1);
                }
            }
        } else {
            match eza::list_dir(p, &opts) {
                Ok(v) => {
                    let _ = write!(out, "{}", eza::render(&v, &opts, color, &maps));
                }
                Err(e) => {
                    eprintln!("sigmaos-eza: {}: {e}", p.display());
                    rc = ExitCode::from(1);
                }
            }
        }
        if idx + 1 < paths.len() {
            let _ = writeln!(out);
        }
    }
    let _ = out.flush();
    rc
}
