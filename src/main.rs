use std::{
    char, env,
    fs::File,
    io::{self, Read, Stdin},
    ops::Deref,
    process::exit,
};

use memmap2::{Advice::Sequential, Mmap};

use crate::delimiters::{ANGLE_BRACKET, C_BRACKETS, DelimiterPair, PARENTHESIS, Pair, SQ_BRACKETS};

mod delimiters;

fn main() {
    match find_task() {
        Task::Help { status } => display_help(status),
        Task::ReadAll { file, delim } => {
            let file = get_bytes(file);
            readall(&file, delim);
        }
        Task::FindPair { file, line, char } => {
            let file = get_bytes(file);
            find_pair(&file, line, char);
        }
    }
}

/// The input bytes, either memory-mapped from a file or read from stdin.
enum Input {
    Mapped(Mmap),
    Read(Vec<u8>),
}

impl Deref for Input {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Input::Mapped(m) => m,
            Input::Read(v) => v,
        }
    }
}

/// Returns the input bytes, either by memory-mapping the given file or by
/// reading everything from stdin when no file was provided.
fn get_bytes(file: Option<File>) -> Input {
    match file {
        Some(file) => {
            let mmap = unsafe { Mmap::map(&file).expect("failed to mmap file") };
            let _ = mmap.advise(Sequential);
            Input::Mapped(mmap)
        }
        None => {
            let mut buf = Vec::new();
            let stdin: Stdin = io::stdin();
            stdin
                .lock()
                .read_to_end(&mut buf)
                .expect("failed to read stdin");
            Input::Read(buf)
        }
    }
}

fn readall(file: &[u8], delim: DelimiterPair) {
    for (n, line) in delim.iter_depth(file) {
        println!("{n:}: {}", unsafe { str::from_utf8_unchecked(line) })
    }
}

fn find_pair(file: &[u8], line: usize, char: usize) {
    // find line
    let Some(line_idx) = memchr::memchr_iter(b'\n', file).nth(line) else {
        eprint!("no enough lines !");
        exit(10)
    };

    let char_idx: usize ={
        let line_str = unsafe {str::from_utf8_unchecked(&file[line_idx..])};
        let Some((idx,_)) = line_str.char_indices().nth(char) else {
            eprintln!("`char` is out of range");
            exit(10)
        };
        idx
    };

    let split_idx = line_idx + char_idx;

    let delim = match &file[split_idx] {
        b'(' | b')' => PARENTHESIS,
        b'[' | b']' => SQ_BRACKETS,
        b'{' | b'}' => C_BRACKETS,
        b'<' | b'>' => ANGLE_BRACKET,
        c => {
            eprintln!(
                "unsupported delimiter {}",
                char::from_u32(*c as u32).unwrap_or('?')
            );
            exit(10)
        }
    };
    match delim.find_pair(&file[..(split_idx + 1)], &file[..split_idx]) {
        Err(s) => {
            eprintln!("{s}");
            exit(10)
        }
        Ok(Pair {
            line,
            char,
            line_num,
        }) => {
            let line = match memchr::memchr(b'\n', line) {
                Some(end) => &line[..end],
                None => line,
            };
            let n = unsafe { str::from_utf8_unchecked(&line[..char]) }
                .chars()
                .count();
            let line_str = unsafe { str::from_utf8_unchecked(line) };
            let before = format!("{line_num}: ");
            println!("{before}{line_str}");
            println!("{}^", " ".repeat(before.len() + n))
        }
    }
}

enum Task {
    Help {
        status: i32,
    },
    ReadAll {
        file: Option<File>,
        delim: DelimiterPair,
    },
    FindPair {
        file: Option<File>,
        line: usize,
        char: usize,
    },
}

fn find_task() -> Task {
    let mut delim = PARENTHESIS;
    let mut file: Option<File> = None;
    let mut line: Option<usize> = None;
    let mut char: Option<usize> = None;

    let mut args = env::args();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Task::Help { status: 0 },
            "-l" | "--line" => {
                let Some(narg) = args.next().and_then(|x| x.parse().ok()) else {
                    eprintln!("expected a line number");
                    exit(1)
                };
                line = Some(narg)
            }
            "-c" | "--char" => {
                let Some(narg) = args.next().and_then(|x| x.parse().ok()) else {
                    eprintln!("expected a char position");
                    exit(1)
                };
                char = Some(narg)
            }
            "-f" | "--file" => {
                let Some(narg) = args.next() else {
                    eprintln!("expected a file name");
                    exit(1)
                };
                let nfile = File::open(narg);
                match nfile {
                    Ok(nfile) => file = Some(nfile),
                    Err(ioerror) => {
                        eprintln!("{ioerror}");
                        exit(2)
                    }
                }
            }
            "-p" | "--parenthesis" => {
                delim = PARENTHESIS;
            }
            "-b" | "-sb" | "--square-brackets" => {
                delim = SQ_BRACKETS;
            }
            "-B" | "-cb" | "--curly-brackets" => {
                delim = C_BRACKETS;
            }
            "--angle_brackets" => {
                delim = ANGLE_BRACKET;
            }
            arg => {
                eprintln!("unknown argumnent: {arg}");
                return Task::Help { status: 3 };
            }
        }
    }

    match (line, char) {
        (None, None) => Task::ReadAll { file, delim },
        (Some(line), Some(char)) => Task::FindPair { file, line, char },
        _ => {
            eprintln!("incomplete arguments");
            Task::Help { status: 5 }
        }
    }
}

fn display_help(status: i32) {
    println!(
        "\
scheme-validator — validate and navigate delimiters in a file

USAGE:
    scheme-validator [OPTIONS]

OPTIONS:
    -f, --file <FILE>          File to read (defaults to stdin if omitted)
    -l, --line <LINE>          Line number (0-based) of the delimiter to match
    -c, --char <CHAR>          Character position (0-based) of the delimiter to match
    -p, --parenthesis          Use parentheses () as the delimiter pair (default)
    -b, -sb, --square-brackets Use square brackets [] as the delimiter pair
    -B, -cb, --curly-brackets  Use curly braces {{}} as the delimiter pair
        --angle_brackets       Use angle brackets <> as the delimiter pair
    -h, --help                 Show this help message

EXAMPLES:
    scheme-validator -f file.scm
        Print every line of file.scm prefixed with its current nesting depth.

    scheme-validator -f file.scm -l 3 -c 5
        Find the matching delimiter for the one at line 3, char 5 and print
        the line with a caret pointing at the match.
"
    );
    exit(status)
}
