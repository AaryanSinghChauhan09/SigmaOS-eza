# SigmaOS-eza

modern ls — grid/long/oneline, sorting, classify, colors, human sizes, recursive+tree views

**Status:** Beta · stability `beta` · rust · GPL-3.0-or-later

## Component Contract

- **Provides:** `sigmaos-eza`, `directory-lister`, `modern-ls`
- **Depends on:** none declared
- **Test evidence:** `23 tests green; live-verified`
- **Next milestone:** Published; ongoing maintenance

## Overview

Modern `ls` for SigmaOS — long/grid/one-per-line formats, sorting,
classification, colors, human sizes, recursive and tree views.

Inspired by `eza(1)` / `ls(1)`; clean-room Rust.

## Usage

```sh
sigmaos-eza                 # grid listing of .
sigmaos-eza -l              # long format
sigmaos-eza -lah            # long + human sizes + hidden
sigmaos-eza -F -1           # classify + one per line
sigmaos-eza -S              # sort by size (largest first)
sigmaos-eza -t              # sort by mtime (newest first)
sigmaos-eza -X              # sort by extension
sigmaos-eza -R              # recursive (ls -R style)
sigmaos-eza -T              # tree view
sigmaos-eza -d dir          # list dir itself
sigmaos-eza --color=always  # force ANSI colors
sigmaos-eza file1 dir2      # mixed args, headers for dirs
```

## Features

- **Formats**: grid (80-col wrap), long (`-l`: perms, links, owner,
  group, size, mtime, name), one-per-line (`-1`)
- **Sorting**: name (case-insensitive), size, mtime, extension;
  `-r` reverses
- **Hidden files**: `-a`/`-A` include dotfiles (`.`/`..` never shown)
- **Classification** (`-F`): `/` dir, `@` symlink, `|` fifo, `=` socket,
  `%` block, `*` executable
- **Colors**: dirs bold blue, links cyan, execs green, devices yellow;
  `--color=auto|always|never` (auto = TTY detection)
- **Long view**: `rwxr-xr-x` perms with type char, nlink, owner/group
  names resolved from `/etc/passwd`+`/etc/group` (numeric fallback),
  `-h` human sizes, ls-style timestamps (year shown for old files)
- **Symlinks**: shown as `name -> target`, size = target length;
  `-L` dereferences
- **Recursive**: `-R` (path: headers) and `-T` (tree connectors)
- **Mixed args**: file args listed directly; multiple dirs get
  `path:` headers
- **`--etc-dir=DIR`**: fixture/override for id maps

## Honest limits

- No icons (flag accepted as no-op), no git-status column, no
  LS_COLORS database (fixed palette), no ACL/xattr columns, no
  block-count `-s`, no dereference of dir symlinks in recursion
  (link shown, not followed — avoids loops).
- Grid width fixed at 80 columns (no `COLUMNS` detection).
- Owner/group names come from flat file parse — no NSS/LDAP.

## Build & Test

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## License

GPL-3.0-or-later

## See Also

- `man ls(1)`, `man eza(1)`
- `tree` — recursive tree listing (SigmaOS-tree)

## Links

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-eza)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
