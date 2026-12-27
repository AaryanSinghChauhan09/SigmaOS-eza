//! CLI-level tests for sigmaos-eza (AAA).

use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_sigmaos-eza")
}

fn fixture(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("eza-cli-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("sub")).unwrap();
    std::fs::write(d.join("b.txt"), "bb").unwrap();
    std::fs::write(d.join("a.rs"), "a").unwrap();
    std::fs::write(d.join(".hid"), "h").unwrap();
    std::fs::write(d.join("sub/c.md"), "ccc").unwrap();
    d
}

#[test]
fn help_exits_zero() {
    let out = Command::new(bin()).arg("--help").output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("directory lister"));
}

#[test]
fn version_exits_zero() {
    let out = Command::new(bin()).arg("--version").output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("sigmaos-eza"));
}

#[test]
fn unknown_option_fails() {
    let out = Command::new(bin()).arg("--bogus").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn missing_path_fails() {
    let out = Command::new(bin())
        .arg("/nonexistent-eza-path-xyz")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn grid_lists_visible_only() {
    let d = fixture("grid");
    let out = Command::new(bin())
        .arg(d.to_str().unwrap())
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("a.rs"));
    assert!(s.contains("b.txt"));
    assert!(!s.contains(".hid"));
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn all_shows_hidden() {
    let d = fixture("all");
    let out = Command::new(bin())
        .args(["-a", "-1", d.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains(".hid"));
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn long_format_fields() {
    let d = fixture("long");
    let out = Command::new(bin())
        .args(["-l", "-1", d.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("-rw")); // perms
    assert!(s.contains("a.rs"));
    assert!(s.contains("b.txt"));
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn classify_suffixes() {
    let d = fixture("class");
    let out = Command::new(bin())
        .args(["-F", "-1", d.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("sub/")); // dir gets /
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn sort_by_size() {
    let d = fixture("size");
    let out = Command::new(bin())
        .args(["-S", "-1", d.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    // c.md is in sub/ not top; top sizes: b.txt=2 > a.rs=1
    let pos_b = s.find("b.txt").unwrap();
    let pos_a = s.find("a.rs").unwrap();
    assert!(pos_b < pos_a, "larger file should sort first");
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn tree_view_connectors() {
    let d = fixture("tree");
    let out = Command::new(bin())
        .args(["-T", "-1", d.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("├──") || s.contains("└──"));
    assert!(s.contains("c.md"));
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn recursive_headers() {
    let d = fixture("rec");
    let out = Command::new(bin())
        .args(["-R", "-1", d.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("sub:"));
    assert!(s.contains("c.md"));
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn dir_flag_lists_self() {
    let d = fixture("dirflag");
    let out = Command::new(bin())
        .args(["-d", "-1", d.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    // lists the dir entry itself, not contents
    assert!(!s.contains("a.rs"));
    assert!(s.contains("eza-cli-dirflag"));
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn file_arg_listed_directly() {
    let d = fixture("filearg");
    let f = d.join("a.rs");
    let out = Command::new(bin())
        .arg(f.to_str().unwrap())
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("a.rs"));
    assert!(!s.contains("b.txt"));
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn color_always_emits_ansi() {
    let d = fixture("color");
    let out = Command::new(bin())
        .args(["--color=always", "-1", d.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("\x1b["));
    std::fs::remove_dir_all(&d).ok();
}
