use std::{env, fs::File, io, path::PathBuf, process::exit};

use scheme_validator::get_bytes;
use scheme_validator::scan::scan;
use scheme_validator::Config;

fn main() {
    let cfg = parse_args();
    if let Err(err) = run(&cfg) {
        eprintln!("error: {err}");
        exit(1);
    }
}

fn run(cfg: &Config) -> Result<(), String> {
    let file = match &cfg.file {
        Some(path) => Some(
            File::open(path)
                .map_err(|e| format!("failed to open {}: {e}", path.display()))?,
        ),
        None => None,
    };
    let bytes = get_bytes::get_bytes(file)?;
    let stdout = io::stdout();
    let mut out = stdout.lock();
    scan(&bytes, cfg, &mut out)
}

fn parse_args() -> Config {
    let mut args = env::args().skip(1);

    let mut positional_only = false;
    let mut bopen = None;
    let mut bclose = None;
    let mut file = None;
    let mut line_comments = vec![];
    let mut comments = vec![];
    let mut nested_comments = false;
    let mut use_memmem = true;
    let mut verbose = false;
    let mut start_line = None;
    let mut end_line = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => display_help(0),
            "-l" | "--line-comment-delimiter" => {
                line_comments.push(next_arg(&mut args, &arg));
            }
            "-c" | "--comment-delimiter" => {
                let open = next_arg(&mut args, &arg);
                let close = next_arg(&mut args, &arg);
                comments.push((open, close));
            }
            "-f" | "--file" => {
                file = Some(PathBuf::from(next_arg(&mut args, &arg)));
            }
            "-s" | "--start-line" => {
                start_line = Some(line_num(&mut args, &arg));
            }
            "-e" | "--end-line" => {
                end_line = Some(line_num(&mut args, &arg));
            }
            "-n" | "--nested-comments" => nested_comments = true,
            "-b" | "--byte-by-byte" => use_memmem = false,
            "-v" | "--verbose" => verbose = true,
            "--" => positional_only = true,
            _ if positional_only || !arg.starts_with('-') || arg == "-" => {
                match (&bopen, &bclose) {
                    (None, None) => bopen = Some(arg),
                    (Some(_), None) => bclose = Some(arg),
                    _ => display_error("opening and closing delimiters already defined"),
                }
            }
            _ => display_error(&format!("unexpected argument '{arg}'")),
        }
    }

    if start_line == Some(0) || end_line == Some(0) {
        display_error("line numbers are 1-based and must be >= 1");
    }
    if let (Some(s), Some(e)) = (start_line, end_line) {
        if s > e {
            display_error("--start-line must not be greater than --end-line");
        }
    }

    Config {
        open: bopen.unwrap_or_else(|| "(".to_string()),
        close: bclose.unwrap_or_else(|| ")".to_string()),
        file,
        line_comments,
        comments,
        nested_comments,
        use_memmem,
        start_line,
        end_line,
        verbose,
    }
}

fn line_num(args: &mut std::iter::Skip<env::Args>, flag: &str) -> usize {
    let v = next_arg(args, flag);
    v.parse()
        .unwrap_or_else(|_| display_error(&format!("{flag} requires a line number, got '{v}'")))
}

fn next_arg(args: &mut std::iter::Skip<env::Args>, flag: &str) -> String {
    match args.next() {
        Some(v) => v,
        None => display_error(&format!("{flag} requires a value")),
    }
}

fn display_error(msg: &str) -> ! {
    eprintln!("error: {msg}");
    eprintln!();
    print_help();
    exit(2)
}

fn print_help() {
    println!(
        "\
scheme-validator {ver}

Check that Scheme (or other Lisp-family) delimiters are balanced.

USAGE:
    scheme-validator [OPTIONS] [OPEN CLOSE]
    scheme-validator [OPTIONS] -f FILE OPEN CLOSE

Opening and closing delimiters are given as the two positional arguments
(defaults: OPEN = \"(\", CLOSE = \")\"). Data is read from the file given with
-f, or from stdin when no file is given. By default nothing is printed on a
balanced file; unbalanced delimiters are reported with their line and column
and the program exits non-zero. Use -v/--verbose to print the whole file, one
line at a time, prefixed by the line number and the delimiter depth at the
start and end of that line (START->END).

OPTIONS:
    -f, --file <FILE>             Read input from FILE instead of stdin.
    -v, --verbose                 Print the whole file with per-line depth
                                  (line number and START->END depth). Without
                                  it, only errors are reported.
    -l, --line-comment-delimiter <DELIM>
                                  Treat DELIM as starting a line comment; the
                                  rest of the line is ignored. May be repeated.
    -c, --comment-delimiter <OPEN> <CLOSE>
                                  Treat OPEN/CLOSE as a block comment pair;
                                  anything inside is ignored. May be repeated.
    -n, --nested-comments          Allow block comments to nest inside each
                                   other. Off by default.
    -b, --byte-by-byte             Use the simple byte-by-byte scanner instead
                                   of the (default) fast substring-search one.
    -s, --start-line <N>           In verbose mode, only print lines from N
                                   onward (1-based). Depth is still computed
                                   over the whole file.
    -e, --end-line <N>             In verbose mode, only print lines up to N
                                   (1-based).
    -h, --help                    Show this help message and exit.

Use \"--\" to treat the remaining arguments as literal delimiters (for example
one that starts with a dash).
",
        ver = env!("CARGO_PKG_VERSION")
    );
}

fn display_help(ret: i32) -> ! {
    print_help();
    exit(ret)
}

