//! lado: side-by-side diff of two files.
//! Exit codes: 0 = identical, 1 = different, 2 = error.

mod diff;
mod render;
mod term;

use std::ffi::OsString;
use std::io::{self, IsTerminal, Read, Write};
use std::process::ExitCode;

const HELP: &str = "lado - side-by-side diff of two files

usage: lado [options] OLD NEW

  -U, --context N   unchanged lines shown around each change (default 3)
      --width N     output width in columns (default: terminal width)
      --tabs N      tab stop width (default 4)
  -h, --help        show this help
  -V, --version     show version

A file named - is read from standard input.
";

const MAX_WIDTH: usize = 1000;
const MAX_TABS: usize = 32;

#[derive(Debug, PartialEq)]
struct Options {
    context: usize,
    width: Option<usize>,
    tabs: usize,
    files: Vec<OsString>,
}

#[derive(Debug, PartialEq)]
enum Parsed {
    Run(Options),
    Help,
    Version,
}

fn number(flag: &str, value: Option<OsString>, min: usize, max: usize) -> Result<usize, String> {
    let value = value.ok_or_else(|| format!("{flag} needs a number"))?;
    let text = value.to_string_lossy();
    match text.parse::<usize>() {
        Ok(n) if (min..=max).contains(&n) => Ok(n),
        _ => Err(format!(
            "{flag}: expected a number from {min} to {max}, got '{text}'"
        )),
    }
}

fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Parsed, String> {
    let mut opts = Options {
        context: 3,
        width: None,
        tabs: 4,
        files: Vec::new(),
    };
    let mut args = args.into_iter();
    let mut only_files = false;
    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy();
        if only_files || text == "-" || !text.starts_with('-') {
            opts.files.push(arg);
            continue;
        }
        // Both "--flag N" and "--flag=N"; "-U" also takes "-UN".
        let (flag, inline) = match text.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f.to_string(), Some(OsString::from(v))),
            _ if text.starts_with("-U") && text.len() > 2 => {
                ("-U".to_string(), Some(OsString::from(&text[2..])))
            }
            _ => (text.to_string(), None),
        };
        let mut value = || inline.clone().or_else(|| args.next());
        match flag.as_str() {
            "--" => only_files = true,
            "-h" | "--help" => return Ok(Parsed::Help),
            "-V" | "--version" => return Ok(Parsed::Version),
            "-U" | "--context" => opts.context = number(&flag, value(), 0, usize::MAX / 4)?,
            "--width" => opts.width = Some(number(&flag, value(), 1, MAX_WIDTH)?),
            "--tabs" => opts.tabs = number(&flag, value(), 1, MAX_TABS)?,
            _ => return Err(format!("unknown option '{text}'")),
        }
    }
    if opts.files.len() != 2 {
        return Err("expected two files".into());
    }
    if opts.files.iter().all(|f| f == "-") {
        return Err("only one file can be read from standard input".into());
    }
    Ok(Parsed::Run(opts))
}

fn read(path: &OsString) -> io::Result<Vec<u8>> {
    if path == "-" {
        let mut data = Vec::new();
        io::stdin().lock().read_to_end(&mut data)?;
        Ok(data)
    } else {
        std::fs::read(path)
    }
}

fn main() -> ExitCode {
    let opts = match parse(std::env::args_os().skip(1)) {
        Ok(Parsed::Run(opts)) => opts,
        Ok(Parsed::Help) => {
            print!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Ok(Parsed::Version) => {
            println!("lado {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("lado: {e}\n");
            eprint!("{HELP}");
            return ExitCode::from(2);
        }
    };
    // Under `git difftool` the files are temporary copies; BASE holds the path in the repository.
    let repo_path = std::env::var_os("GIT_DIFF_PATH_TOTAL")
        .and(std::env::var_os("BASE"))
        .filter(|b| !b.is_empty());
    let mut files = Vec::new();
    let mut names = Vec::new();
    for path in &opts.files {
        let name = if path == "-" {
            "stdin".to_string()
        } else {
            let shown = repo_path.as_ref().unwrap_or(path);
            diff::visible(shown.to_string_lossy().as_bytes(), 4)
        };
        match read(path) {
            Ok(data) => files.push(data),
            Err(e) => {
                eprintln!("lado: {name}: {e}");
                return ExitCode::from(2);
            }
        }
        names.push(name);
    }

    let stdout = io::stdout();
    let tty = stdout.is_terminal();
    if files[0] == files[1] {
        if tty {
            println!("Files are identical");
        }
        return ExitCode::SUCCESS;
    }
    if files.iter().any(|f| f.contains(&0)) {
        println!("Binary files differ");
        return ExitCode::from(1);
    }

    let depth = term::depth(tty);
    let theme = match depth {
        term::Depth::True | term::Depth::Ansi256 => term::theme(),
        _ => term::Theme::Unknown,
    };
    let mut out = io::BufWriter::new(stdout.lock());
    let lines: Vec<Vec<&[u8]>> = files
        .iter()
        .map(|f| f.split_inclusive(|&b| b == b'\n').collect())
        .collect();
    let view = render::View::new(
        opts.width.unwrap_or_else(term::width).min(MAX_WIDTH),
        depth,
        theme,
        tty,
        lines[0].len().max(lines[1].len()),
        opts.context,
        opts.tabs,
    );

    match view
        .draw(&mut out, &names, &lines[0], &lines[1])
        .and_then(|()| out.flush())
    {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => {
            eprintln!("lado: {e}");
            ExitCode::from(2)
        }
        _ => ExitCode::from(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> Result<Parsed, String> {
        parse(args.iter().map(OsString::from))
    }

    fn opts(args: &[&str]) -> Options {
        match run(args) {
            Ok(Parsed::Run(o)) => o,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn plain_files_use_defaults() {
        let o = opts(&["a", "b"]);
        assert_eq!((o.context, o.width, o.tabs), (3, None, 4));
        assert_eq!(o.files, ["a", "b"]);
    }

    #[test]
    fn options_in_every_form() {
        for args in [
            &["-U", "5", "--width", "90", "--tabs", "8", "a", "b"][..],
            &["-U5", "--width=90", "--tabs=8", "a", "b"],
            &["a", "--context", "5", "b", "--width", "90", "--tabs", "8"],
        ] {
            let o = opts(args);
            assert_eq!((o.context, o.width, o.tabs), (5, Some(90), 8), "{args:?}");
        }
    }

    #[test]
    fn dash_is_a_file_and_double_dash_ends_options() {
        assert_eq!(opts(&["-", "b"]).files, ["-", "b"]);
        assert_eq!(opts(&["--", "-U", "--width"]).files, ["-U", "--width"]);
        assert!(run(&["-", "-"]).is_err());
    }

    #[test]
    fn bad_input_is_rejected() {
        for args in [
            &["a"][..],
            &["a", "b", "c"],
            &["--tabs", "0", "a", "b"],
            &["--tabs", "x", "a", "b"],
            &["--width", "0", "a", "b"],
            &["--width", "100000", "a", "b"],
            &["-U", "a", "b"],
            &["--bogus", "a", "b"],
        ] {
            assert!(run(args).is_err(), "{args:?}");
        }
        assert_eq!(run(&["-h"]), Ok(Parsed::Help));
        assert_eq!(run(&["a", "-V"]), Ok(Parsed::Version));
    }
}
