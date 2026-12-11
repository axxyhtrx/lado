//! lado: side-by-side diff of two files.
//! Exit codes: 0 = identical, 1 = different, 2 = error.

mod diff;
mod render;
mod term;

use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;

const HELP: &str = "lado - side-by-side diff of two files\n\nusage: lado OLD NEW\n";

fn main() -> ExitCode {
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.first().and_then(|a| a.to_str()) {
        Some("-h" | "--help") => {
            print!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Some("-V" | "--version") => {
            println!("lado {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Some("--") => {
            args.remove(0);
        }
        _ => {}
    }
    let [first, second] = args.as_slice() else {
        eprint!("{HELP}");
        return ExitCode::from(2);
    };
    let mut files = Vec::new();
    let mut names = Vec::new();
    for path in [first, second] {
        let name = diff::visible(path.to_string_lossy().as_bytes());
        match std::fs::read(path) {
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
        term::width(),
        depth,
        theme,
        tty,
        lines[0].len().max(lines[1].len()),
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
