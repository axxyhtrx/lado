<div align="center">

# lado

**Diffs you can actually read.**  
*lado a lado*: side by side.  
Two files, side by side, with the changed words lit up. No config, no runtime, one small binary.

![lado comparing two versions of a Flask server](docs/hero.png)

</div>

```sh
lado old new
```

That is the whole interface. A few options, if you need them:

| Option | Meaning |
|---|---|
| `-U N`, `--context N` | unchanged lines around each change (default 3) |
| `--width N` | output width in columns (default: terminal width) |
| `--tabs N` | tab stop width (default 4) |
| `-` as a file | read it from standard input: `cmd \| lado - file` |

## Why

`diff` tells you which lines changed. You still have to find *what* changed in them.

![The same change shown by diff and by lado](docs/compare.png)

## What you get

- **Word-level highlighting.** `request.json` → `request.get_json(silent=True)` lights up exactly that part.
- **Smart line pairing.** An edited line stays next to its old self, even after new lines are inserted above it.
- **Only what matters.** Unchanged runs are folded, with three lines of context (`-U` to change).
- **Adapts to your terminal.** Dark or light background, truecolor, 256 or 16 colors, any width.
- **Fast.** Native code, ready in milliseconds.
- **Safe with untrusted files.** Escape sequences and bidi overrides are shown, never executed.
- **Script friendly.** Plain text when piped; exit code `0` same, `1` different, `2` error. Honors `NO_COLOR`.

| Light terminals | Narrow windows |
|---|---|
| ![lado on a light background](docs/light.png) | ![lado in a 62-column window](docs/narrow.png) |

## Install

**Homebrew** (macOS, Linux):

```sh
brew install axxyhtrx/tap/lado
```

**Scoop** (Windows):

```powershell
scoop bucket add axxyhtrx https://github.com/axxyhtrx/scoop-bucket
scoop install lado
```

**Prebuilt binaries** are on the [Releases](https://github.com/axxyhtrx/lado/releases) page:

| System | Architectures | File |
|---|---|---|
| macOS 11+ | Apple Silicon and Intel (one file) | `lado-macos-universal.tar.gz` |
| Linux (static) | x86_64, i686, aarch64, armv7, arm, riscv64, ppc64le | `lado-linux-<arch>.tar.gz` |
| FreeBSD | x86_64 | `lado-freebsd-x86_64.tar.gz` |
| Windows | x86_64, arm64, x86 | `lado-windows-<arch>.zip` |

macOS, Linux, FreeBSD:

```sh
tar -xzf lado-*.tar.gz
sudo mkdir -p /usr/local/bin && sudo mv lado /usr/local/bin/
```

The macOS binary is not notarized. If macOS blocks it: `xattr -d com.apple.quarantine /usr/local/bin/lado`

Windows: install with [Scoop](#install) as shown above, or unzip and put `lado.exe` in a folder on your `PATH`.

**From source** (Rust 1.88 or newer):

```sh
cargo install --git https://github.com/axxyhtrx/lado
```

## Use it with git

```sh
git difftool -y -x lado
git difftool -y -x lado main -- src/
```

![lado as git difftool across two changed files](docs/git.png)

Under `git difftool` the headers show paths in the repository, not git's temporary copies.

Add an alias if you like it: `git config --global alias.lado 'difftool -y -x lado'`

Try it on the files from the screenshot: `lado examples/server_v1.py examples/server_v2.py`

## Speed

Median of 5 runs on a 2-core Linux cloud VM, against icdiff 2.0.10 on Python 3.13:

| Case | lado | icdiff |
|---|---:|---:|
| 20 lines | 2 ms | 30 ms |
| 100,000 lines, 100 edits | 86 ms | 2.0 s |
| 800-line block rewritten | 8 ms | 11.5 s |

The tools do not produce identical output. In very large rewritten blocks, lado pairs lines by position instead of
searching for the best match, which is part of why it is fast there. Reproduce with `python3 bench/bench.py`.

## What it does not do

No directory comparison, syntax highlighting, built-in pager or configuration file.
For long diffs: `CLICOLOR_FORCE=1 lado old new | less -R`

If you want syntax highlighting in your git pager, look at [delta](https://github.com/dandavison/delta);
for syntax-aware diffs, [difftastic](https://github.com/Wilfred/difftastic).

## License

[MIT](LICENSE)

<sub>Screenshots show real program output, rendered in a drawn window frame.</sub>
