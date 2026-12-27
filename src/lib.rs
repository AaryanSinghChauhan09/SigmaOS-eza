//! eza — modern `ls` engine for SigmaOS.
//!
//! Directory listing with long/grid/one-per-line formats, sorting by
//! name/size/mtime/extension, hidden-file filtering, `-F`-style
//! classification, optional ANSI colors, human sizes, recursive mode,
//! and `/etc/passwd`-backed owner/group name resolution.
//!
//! Inspired by `eza(1)` / `ls(1)`; clean-room Rust.

#![warn(missing_docs)]

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// eza errors.
#[derive(Debug, thiserror::Error)]
pub enum EzaError {
    /// I/O failure.
    #[error("io: {0}")]
    Io(#[from] io::Error),
}

/// File kind for display purposes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Regular file.
    File,
    /// Directory.
    Dir,
    /// Symbolic link.
    Symlink,
    /// FIFO (named pipe).
    Fifo,
    /// Socket.
    Socket,
    /// Block device.
    Block,
    /// Character device.
    Char,
    /// Solaris door (unused on Linux, kept for parity).
    Door,
}

/// One directory entry.
#[derive(Debug, Clone)]
pub struct Entry {
    /// File name (no path).
    pub name: String,
    /// Full path.
    pub path: PathBuf,
    /// Kind.
    pub kind: Kind,
    /// Size in bytes (symlink = target path length).
    pub size: u64,
    /// Modification time.
    pub mtime: SystemTime,
    /// Permission bits (lower 12).
    pub mode: u32,
    /// Hard link count.
    pub nlink: u64,
    /// Owner uid.
    pub uid: u32,
    /// Group gid.
    pub gid: u32,
    /// Symlink target (when kind == Symlink).
    pub link_target: Option<String>,
}

impl Entry {
    /// Is this a directory (following the entry itself, not links).
    pub fn is_dir(&self) -> bool {
        self.kind == Kind::Dir
    }

    /// Executable bit set (any of user/group/other x).
    pub fn is_executable(&self) -> bool {
        self.mode & 0o111 != 0
    }

    /// Hidden (name starts with `.`).
    pub fn is_hidden(&self) -> bool {
        self.name.starts_with('.')
    }
}

/// Sort order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    /// By name (default).
    #[default]
    Name,
    /// By size descending? No — ascending like `ls -S` reversed below.
    Size,
    /// By mtime (newest first like `ls -t`).
    Mtime,
    /// By extension then name.
    Ext,
}

/// Output format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    /// Columns/grid.
    #[default]
    Grid,
    /// Long listing (`ls -l`).
    Long,
    /// One per line.
    Oneline,
}

/// Color policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorMode {
    /// Never colorize.
    Never,
    /// Always colorize.
    Always,
    /// Auto: colorize when stdout is a terminal.
    #[default]
    Auto,
}

/// Listing options.
#[derive(Debug, Clone)]
pub struct Opts {
    /// Include hidden entries (`-a`).
    pub all: bool,
    /// Long format (`-l`).
    pub long: bool,
    /// One per line (`-1`).
    pub oneline: bool,
    /// Classify with trailing char (`-F`).
    pub classify: bool,
    /// Human-readable sizes (`-h`).
    pub human: bool,
    /// Reverse sort (`-r`).
    pub reverse: bool,
    /// Sort key.
    pub sort: SortKey,
    /// Color mode.
    pub color: ColorMode,
    /// Recursive (`-R`).
    pub recursive: bool,
    /// Follow symlinks for classification/size (`-L` partial).
    pub dereference: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Self {
            all: false,
            long: false,
            oneline: false,
            classify: false,
            human: false,
            reverse: false,
            sort: SortKey::Name,
            color: ColorMode::Auto,
            recursive: false,
            dereference: false,
        }
    }
}

/// `/etc/passwd` + `/etc/group` name maps.
#[derive(Debug, Default)]
pub struct IdMaps {
    /// uid → user name.
    pub users: BTreeMap<u32, String>,
    /// gid → group name.
    pub groups: BTreeMap<u32, String>,
}

/// Parse `/etc/passwd`-format text (`name:x:uid:gid:...`).
pub fn parse_passwd(text: &str) -> BTreeMap<u32, String> {
    let mut m = BTreeMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(':').collect();
        if f.len() >= 3 {
            if let Ok(uid) = f[2].parse::<u32>() {
                m.insert(uid, f[0].to_string());
            }
        }
    }
    m
}

/// Parse `/etc/group`-format text (`name:x:gid:...`).
pub fn parse_group(text: &str) -> BTreeMap<u32, String> {
    let mut m = BTreeMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(':').collect();
        if f.len() >= 3 {
            if let Ok(gid) = f[2].parse::<u32>() {
                m.insert(gid, f[0].to_string());
            }
        }
    }
    m
}

/// Load id maps from `etc_dir` (files `passwd`, `group`).
pub fn load_id_maps(etc_dir: &Path) -> IdMaps {
    IdMaps {
        users: fs::read_to_string(etc_dir.join("passwd"))
            .map(|t| parse_passwd(&t))
            .unwrap_or_default(),
        groups: fs::read_to_string(etc_dir.join("group"))
            .map(|t| parse_group(&t))
            .unwrap_or_default(),
    }
}

fn kind_of(ft: &fs::FileType) -> Kind {
    if ft.is_symlink() {
        return Kind::Symlink;
    }
    if ft.is_dir() {
        Kind::Dir
    } else if ft.is_file() {
        Kind::File
    } else if ft.is_fifo() {
        Kind::Fifo
    } else if ft.is_socket() {
        Kind::Socket
    } else if ft.is_block_device() {
        Kind::Block
    } else if ft.is_char_device() {
        Kind::Char
    } else {
        Kind::File
    }
}

/// Stat one path into an Entry (symlink_metadata; target read only
/// for the display string).
pub fn stat_entry(path: &Path, dereference: bool) -> io::Result<Entry> {
    let meta = if dereference {
        fs::metadata(path)?
    } else {
        fs::symlink_metadata(path)?
    };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let link_target = if meta.file_type().is_symlink() {
        fs::read_link(path).ok().map(|t| t.display().to_string())
    } else {
        None
    };
    let ft = meta.file_type();
    // When dereferenced, ft describes the target — symlink display
    // still uses the link itself for the -> annotation.
    let kind = if !dereference && ft.is_symlink() {
        Kind::Symlink
    } else {
        kind_of(&ft)
    };
    let size = if kind == Kind::Symlink && !dereference {
        link_target.as_ref().map(|t| t.len() as u64).unwrap_or(0)
    } else {
        meta.len()
    };
    Ok(Entry {
        name,
        path: path.to_path_buf(),
        kind,
        size,
        mtime: meta.modified().unwrap_or(UNIX_EPOCH),
        mode: meta.mode() & 0o7777,
        nlink: meta.nlink(),
        uid: meta.uid(),
        gid: meta.gid(),
        link_target,
    })
}

/// List `dir` into sorted Entries. Hidden entries excluded unless
/// `opts.all` (`.`/`..` never included — `almost_all` semantics).
pub fn list_dir(dir: &Path, opts: &Opts) -> io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir)? {
        let e = e?;
        let entry = stat_entry(&e.path(), opts.dereference)?;
        if !opts.all && entry.is_hidden() {
            continue;
        }
        out.push(entry);
    }
    sort_entries(&mut out, opts);
    Ok(out)
}

/// Sort entries in place per opts (reverse applied last).
pub fn sort_entries(v: &mut [Entry], opts: &Opts) {
    match opts.sort {
        SortKey::Name => v.sort_by_key(|a| a.name.to_lowercase()),
        SortKey::Size => v.sort_by_key(|a| std::cmp::Reverse(a.size)),
        SortKey::Mtime => v.sort_by_key(|a| std::cmp::Reverse(a.mtime)),
        SortKey::Ext => v.sort_by(|a, b| {
            ext_of(&a.name)
                .cmp(ext_of(&b.name))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }),
    }
    if opts.reverse {
        v.reverse();
    }
}

fn ext_of(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 => &name[i..],
        _ => "",
    }
}

/// `-F` classification suffix.
pub fn classify_char(e: &Entry) -> &'static str {
    match e.kind {
        Kind::Dir => "/",
        Kind::Symlink => "@",
        Kind::Fifo => "|",
        Kind::Socket => "=",
        Kind::Block => "%",
        Kind::Char => ",",
        Kind::Door => ">",
        Kind::File => {
            if e.is_executable() {
                "*"
            } else {
                ""
            }
        }
    }
}

/// ANSI color for an entry (LS_COLORS-lite): dirs bold blue, links
/// cyan, executables green, devices yellow, sockets purple.
pub fn color_code(e: &Entry) -> &'static str {
    match e.kind {
        Kind::Dir => "\x1b[1;34m",
        Kind::Symlink => "\x1b[36m",
        Kind::Socket => "\x1b[35m",
        Kind::Block | Kind::Char | Kind::Door => "\x1b[33m",
        Kind::Fifo => "\x1b[33m",
        Kind::File => {
            if e.is_executable() {
                "\x1b[32m"
            } else {
                ""
            }
        }
    }
}

const RESET: &str = "\x1b[0m";

/// Display name with optional classify suffix and color.
pub fn display_name(e: &Entry, opts: &Opts, color: bool) -> String {
    let mut s = e.name.clone();
    if let Some(t) = &e.link_target {
        s.push_str(" -> ");
        s.push_str(t);
    }
    if opts.classify {
        s.push_str(classify_char(e));
    }
    if color {
        let c = color_code(e);
        if !c.is_empty() {
            return format!("{c}{s}{RESET}");
        }
    }
    s
}

/// Human-readable size (`-h`).
pub fn human_size(n: u64) -> String {
    const U: [&str; 6] = ["B", "K", "M", "G", "T", "P"];
    if n < 1024 {
        return format!("{n}");
    }
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i + 1 < U.len() {
        v /= 1024.0;
        i += 1;
    }
    format!("{v:.1}{}", U[i])
}

/// `rwxr-xr-x` permission string with type char.
pub fn perms_string(e: &Entry) -> String {
    let t = match e.kind {
        Kind::Dir => 'd',
        Kind::Symlink => 'l',
        Kind::Fifo => 'p',
        Kind::Socket => 's',
        Kind::Block => 'b',
        Kind::Char => 'c',
        Kind::Door => 'D',
        Kind::File => '-',
    };
    let mut s = String::with_capacity(10);
    s.push(t);
    for shift in [6, 3, 0] {
        let bits = (e.mode >> shift) & 7;
        s.push(if bits & 4 != 0 { 'r' } else { '-' });
        s.push(if bits & 2 != 0 { 'w' } else { '-' });
        s.push(if bits & 1 != 0 { 'x' } else { '-' });
    }
    s
}

/// Days-since-epoch → (year, month 1-12, day) via civil-from-days.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

/// `ls`-style timestamp: "Dec 27 22:48" current year, else year.
pub fn format_mtime(t: SystemTime) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let secs = t
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (year, m, d) = civil(secs.div_euclid(86400));
    let rem = secs.rem_euclid(86400);
    let (now_year, _, _) = civil(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
            .div_euclid(86400),
    );
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    if year == now_year {
        format!("{} {:>2} {:02}:{:02}", MONTHS[(m - 1) as usize], d, hh, mm)
    } else {
        format!("{} {:>2}  {:04}", MONTHS[(m - 1) as usize], d, year)
    }
}

/// Render entries in the requested format. `color` enables ANSI.
pub fn render(entries: &[Entry], opts: &Opts, color: bool, maps: &IdMaps) -> String {
    let fmt = if opts.long {
        Format::Long
    } else if opts.oneline {
        Format::Oneline
    } else {
        Format::Grid
    };
    let mut out = String::new();
    match fmt {
        Format::Oneline => {
            for e in entries {
                out.push_str(&display_name(e, opts, color));
                out.push('\n');
            }
        }
        Format::Long => {
            for e in entries {
                let owner = maps
                    .users
                    .get(&e.uid)
                    .cloned()
                    .unwrap_or_else(|| e.uid.to_string());
                let group = maps
                    .groups
                    .get(&e.gid)
                    .cloned()
                    .unwrap_or_else(|| e.gid.to_string());
                let size = if opts.human {
                    human_size(e.size)
                } else {
                    e.size.to_string()
                };
                out.push_str(&format!(
                    "{} {:>3} {:<8} {:<8} {:>8} {} {}\n",
                    perms_string(e),
                    e.nlink,
                    owner,
                    group,
                    size,
                    format_mtime(e.mtime),
                    display_name(e, opts, color),
                ));
            }
        }
        Format::Grid => {
            // Grid: pad to max name width, wrap at `width` columns.
            let names: Vec<String> = entries
                .iter()
                .map(|e| display_name(e, opts, color))
                .collect();
            let width = names.iter().map(|n| n.chars().count()).max().unwrap_or(0) + 2;
            let cols = if width == 0 { 1 } else { 80 / width.max(1) };
            let cols = cols.max(1);
            for (i, n) in names.iter().enumerate() {
                out.push_str(n);
                let col = i % cols;
                if col + 1 == cols || i + 1 == names.len() {
                    out.push('\n');
                } else {
                    for _ in n.chars().count()..width {
                        out.push(' ');
                    }
                }
            }
        }
    }
    out
}

/// Tree view (`-T`): `├──`/`└──`/`│` connectors, directories recursed.
/// Entries sorted like `list_dir`; hidden filtered by `opts.all`.
pub fn render_tree(root: &Path, opts: &Opts, color: bool) -> io::Result<String> {
    let mut out = String::new();
    out.push_str(&format!("{}\n", root.display()));
    fn walk(
        dir: &Path,
        prefix: &str,
        opts: &Opts,
        color: bool,
        out: &mut String,
    ) -> io::Result<()> {
        let entries = list_dir(dir, opts)?;
        let n = entries.len();
        for (i, e) in entries.iter().enumerate() {
            let last = i + 1 == n;
            let conn = if last { "└── " } else { "├── " };
            out.push_str(prefix);
            out.push_str(conn);
            out.push_str(&display_name(e, opts, color));
            out.push('\n');
            if e.is_dir() {
                let child_prefix = format!("{}{}", prefix, if last { "    " } else { "│   " });
                walk(&e.path, &child_prefix, opts, color, out)?;
            }
        }
        Ok(())
    }
    walk(root, "", opts, color, &mut out)?;
    Ok(out)
}

/// Recursive listing (`-R`): headers `path:` per directory, blank
/// line between sections. Returns rendered text.
pub fn render_recursive(
    root: &Path,
    opts: &Opts,
    color: bool,
    maps: &IdMaps,
) -> io::Result<String> {
    let mut out = String::new();
    let mut first = true;
    fn walk(
        dir: &Path,
        opts: &Opts,
        color: bool,
        maps: &IdMaps,
        out: &mut String,
        first: &mut bool,
    ) -> io::Result<()> {
        let entries = list_dir(dir, opts)?;
        if !*first {
            out.push('\n');
        }
        *first = false;
        out.push_str(&format!("{}:\n", dir.display()));
        out.push_str(&render(&entries, opts, color, maps));
        for e in &entries {
            if e.is_dir() {
                walk(&e.path, opts, color, maps, out, first)?;
            }
        }
        Ok(())
    }
    walk(root, opts, color, maps, &mut out, &mut first)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("eza-fix-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("sub/deep")).unwrap();
        fs::write(d.join("alpha.txt"), "a").unwrap();
        fs::write(d.join("beta.rs"), "bb").unwrap();
        fs::write(d.join(".hidden"), "h").unwrap();
        fs::write(d.join("sub/gamma.md"), "g").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(d.join("run.sh"), fs::Permissions::from_mode(0o755)).ok();
        }
        fs::write(d.join("run.sh"), "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("alpha.txt", d.join("link")).unwrap();
        }
        d
    }

    #[test]
    fn list_hides_hidden_by_default() {
        let d = fixture("list_hides_h");
        let opts = Opts::default();
        let v = list_dir(&d, &opts).unwrap();
        assert!(v.iter().all(|e| !e.is_hidden()));
        assert!(v.iter().any(|e| e.name == "alpha.txt"));
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn list_all_shows_hidden() {
        let d = fixture("list_all_sho");
        let opts = Opts {
            all: true,
            ..Default::default()
        };
        let v = list_dir(&d, &opts).unwrap();
        assert!(v.iter().any(|e| e.name == ".hidden"));
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn kinds_detected() {
        let d = fixture("kinds_detect");
        let opts = Opts::default();
        let v = list_dir(&d, &opts).unwrap();
        let get = |n: &str| v.iter().find(|e| e.name == n).unwrap();
        assert_eq!(get("sub").kind, Kind::Dir);
        assert_eq!(get("alpha.txt").kind, Kind::File);
        #[cfg(unix)]
        assert_eq!(get("link").kind, Kind::Symlink);
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn sort_by_size_and_reverse() {
        let d = fixture("sort_by_size");
        let mut opts = Opts {
            sort: SortKey::Size,
            ..Default::default()
        };
        let v = list_dir(&d, &opts).unwrap();
        // ls -S: largest first
        assert!(v.windows(2).all(|w| w[0].size >= w[1].size));
        // -r flips to ascending
        opts.reverse = true;
        let v_rev = list_dir(&d, &opts).unwrap();
        assert!(v_rev.windows(2).all(|w| w[0].size <= w[1].size));
        opts.sort = SortKey::Name;
        opts.reverse = false;
        let v2 = list_dir(&d, &opts).unwrap();
        let names: Vec<_> = v2.iter().map(|e| e.name.clone()).collect();
        assert_eq!(names, {
            let mut n = names.clone();
            n.sort_by_key(|a| a.to_lowercase());
            n
        });

        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn classify_chars() {
        let e = |k: Kind, x: bool| Entry {
            name: "x".into(),
            path: "/x".into(),
            kind: k,
            size: 0,
            mtime: UNIX_EPOCH,
            mode: if x { 0o755 } else { 0o644 },
            nlink: 1,
            uid: 0,
            gid: 0,
            link_target: None,
        };
        assert_eq!(classify_char(&e(Kind::Dir, false)), "/");
        assert_eq!(classify_char(&e(Kind::Symlink, false)), "@");
        assert_eq!(classify_char(&e(Kind::File, true)), "*");
        assert_eq!(classify_char(&e(Kind::File, false)), "");
        assert_eq!(classify_char(&e(Kind::Fifo, false)), "|");
    }

    #[test]
    fn perms_and_human() {
        let e = Entry {
            name: "x".into(),
            path: "/x".into(),
            kind: Kind::Dir,
            size: 0,
            mtime: UNIX_EPOCH,
            mode: 0o40755,
            nlink: 2,
            uid: 0,
            gid: 0,
            link_target: None,
        };
        assert_eq!(perms_string(&e), "drwxr-xr-x");
        assert_eq!(human_size(500), "500");
        assert_eq!(human_size(2048), "2.0K");
        assert_eq!(human_size(5 * 1024 * 1024), "5.0M");
    }

    #[test]
    fn id_maps_parse() {
        let p = parse_passwd("root:x:0:0:root:/root:/bin/bash\nu:x:1000:1000::/home/u:/bin/sh\n");
        assert_eq!(p.get(&0).unwrap(), "root");
        assert_eq!(p.get(&1000).unwrap(), "u");
        let g = parse_group("root:x:0:\nusers:x:100:\n");
        assert_eq!(g.get(&100).unwrap(), "users");
    }

    #[test]
    fn render_long_contains_fields() {
        let d = fixture("render_long_");
        let opts = Opts {
            long: true,
            ..Default::default()
        };
        let maps = IdMaps::default();
        let v = list_dir(&d, &Opts::default()).unwrap();
        let out = render(&v, &opts, false, &maps);
        assert!(out.contains("alpha.txt"));
        assert!(out.contains("-rw"));
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn render_recursive_has_headers() {
        let d = fixture("render_recur");
        let opts = Opts {
            recursive: true,
            oneline: true,
            ..Default::default()
        };
        let maps = IdMaps::default();
        let out = render_recursive(&d, &opts, false, &maps).unwrap();
        assert!(out.contains("sub:"));
        assert!(out.contains("deep:"));
        assert!(out.contains("gamma.md"));
        std::fs::remove_dir_all(&d).ok();
    }
}
