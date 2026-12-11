# Changelog

## 0.2.2

- Windows: install with Scoop, `scoop bucket add axxyhtrx https://github.com/axxyhtrx/scoop-bucket` and `scoop install lado`. The Scoop manifest is updated with each release.

## 0.2.1

- No changes to the program. Releases are now built and published when the version changes, and the Homebrew formula is updated with them.

## 0.2.0

- `-U N` / `--context N`: number of unchanged lines around each change.
- `--width N`: output width, instead of the terminal width.
- `--tabs N`: tab stop width (was fixed at 4).
- `-` as a file name reads it from standard input.
- Rows that continue a wrapped line are marked with `↪` in the line number column.
- Output width is capped at 1000 columns.
- Under `git difftool`, headers show the path in the repository instead of a temporary file.

## 0.1.0

First version: side-by-side diff of two files with word-level highlighting.
