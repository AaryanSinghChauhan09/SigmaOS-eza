# STATUS — SigmaOS-eza

## Status: Beta (implemented)

Modern ls: grid/long/oneline formats, name/size/mtime/ext sorting,
hidden filtering, -F classify, ANSI colors, human sizes, -R recursive
and -T tree views, passwd/group name resolution, mixed file+dir args.

## Verified

- 23 tests green (9 unit + 14 CLI), clippy `-D warnings` + fmt clean.
- Live-verified: `-l -h` long listing with real owner names and human
  sizes; `-T` tree with connectors; `-F` classify suffixes; `-d`
  self-listing; file args listed directly.

## Honest limits

- No icons/git column/LS_COLORS/xattr/ACL; grid width fixed 80 cols.
- Owner names via /etc/passwd parse only (no NSS).
- -T tree does not follow symlinked dirs (loop-safe).

## Next

- Publish to GitHub (backlog pending rate limit).
