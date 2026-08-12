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
                line_comments.push(args.next().expect("a line comment delimiter"));
            }
            "-c" | "--comment-delimiter" => {
                let open = args.next().expect("a comment opening delimiter");
                let close = args.next().expect("a comment closing delimiter");
                comments.push((open, close));
            }
            "-f" | "--file" => *file = Some(args.next().expect("a file path").parse().unwrap()),
            _ => match (&bopen, &bclose) {
                (None, None) => {
                    bopen = Some(arg);
                }
                (Some(_), None) => {
                    bclose = Some(arg);
                }
                _ => {
                    eprintln!("opening and closing delimiter already defined");
                    exit(1)
                }
            },
        }
    }
    (
        bopen.expect("an opening delimiter"),
        bclose.expect("a closing delimiter"),
    )
}

fn display_help(ret: i32) {
    println!("help message");
    exit(ret)
}
