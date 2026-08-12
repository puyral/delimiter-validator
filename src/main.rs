use std::{env, fs::File, path::PathBuf, process::exit};

mod get_bytes;

fn main() {
    let mut file = None;
    let mut comments = vec![];
    let mut line_comments = vec![];
    let (open, close) = parse_args(&mut file, &mut line_comments, &mut comments);
    let file = file.map(|f| File::open(f).unwrap());
    let file = &get_bytes::get_bytes(file);
    read_all(file, &open, &close, &line_comments, &comments);
}

#[derive(Debug, Default)]
struct State {
    depth: isize,
    start_line: usize,
    start_depth: isize,
    line_n: usize,
}

fn read_all(
    file: &[u8],
    open: &str,
    close: &str,
    line_comments: &[String],
    comments: &[(String, String)],
) {
    let mut s: State = Default::default();

    let mut i = 0;

    let mut in_comment: Option<&str> = None;

    while i < file.len() {
        let c = file[i];
        'a: {
            // new line
            if c == b'\n' {
                s.println(file, i);
                break 'a;
            }
            /* ( */

            // closing comment
            if let Some(close) = in_comment {
                if file[i..].starts_with(close.as_bytes()) {
                    in_comment = None;
                }
                break 'a;
            }

            // opening/closing delimiter
            if file[i..].starts_with(open.as_bytes()) {
                s.depth += 1;
            } else if file[i..].starts_with(close.as_bytes()) {
                s.depth -= 1;
            }

            // line comment
            if line_comments
                .iter()
                .any(|d| file[i..].starts_with(d.as_bytes()))
            {
                // jump to the end of the line
                i = memchr::memchr(b'\n', &file[i..])
                    .map(|j| j + i)
                    .unwrap_or(file.len());
                s.println(file, i);
                break 'a;
            }

            // opening comment
            if let Some((_, close)) = comments
                .iter()
                .find(|(open, _)| file[i..].starts_with(open.as_bytes()))
            {
                in_comment = Some(close.as_str());
                break 'a;
            }
        };
        i += 1;
    }
}

impl State {
    fn println(&mut self, file: &[u8], i: usize) {
        let line = str::from_utf8(&file[self.start_line..i]).unwrap();
        println!("{}: {line}", self.start_depth);
        self.start_depth = self.depth;
        self.start_line = i + 1;
        self.line_n += 1;
    }
}

fn parse_args(
    file: &mut Option<PathBuf>,
    line_comments: &mut Vec<String>,
    comments: &mut Vec<(String, String)>,
) -> (String, String) {
    let mut args = env::args().skip(1);

    let mut bopen = None;
    let mut bclose = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => display_help(0),
            "-l" | "--line-comment-delimiter" => {
                let d = next_arg(&mut args, &arg);
                line_comments.push(d);
            }
            "-c" | "--comment-delimiter" => {
                let open = next_arg(&mut args, &arg);
                let close = next_arg(&mut args, &arg);
                comments.push((open, close));
            }
            "-f" | "--file" => {
                *file = Some(PathBuf::from(next_arg(&mut args, &arg)));
            }
            _ => match (&bopen, &bclose) {
                (None, None) => {
                    bopen = Some(arg);
                }
                (Some(_), None) => {
                    bclose = Some(arg);
                }
                _ => display_error("opening and closing delimiters already defined"),
            },
        }
    }
    (bopen.unwrap_or_else(|| "(".to_string()), bclose.unwrap_or_else(|| ")".to_string()))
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
-f, or from stdin when no file is given. For every line, the stream prints
the current delimiter depth at the start of that line.

OPTIONS:
    -f, --file <FILE>             Read input from FILE instead of stdin.
    -l, --line-comment-delimiter <DELIM>
                                  Treat DELIM as starting a line comment; the
                                  rest of the line is ignored. May be repeated.
    -c, --comment-delimiter <OPEN> <CLOSE>
                                  Treat OPEN/CLOSE as a block comment pair;
                                  anything inside is ignored. May be repeated.
    -h, --help                    Show this help message and exit.
",
        ver = env!("CARGO_PKG_VERSION")
    );
}

fn display_help(ret: i32) -> ! {
    print_help();
    exit(ret)
}
