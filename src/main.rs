use std::{fs::File, io, path::PathBuf};

use clap::{error::ErrorKind, Parser};
use scheme_validator::get_bytes;
use scheme_validator::scan::scan;
use scheme_validator::Config;

#[derive(Parser, Debug)]
#[command(
    name = "scheme-validator",
    version,
    about = "Check that Scheme (or other Lisp-family) delimiters are balanced.",
    after_help = "Delimiter pairs are given as alternating OPEN CLOSE positionals and are \
                  matched so that a closing delimiter must close the most recently opened one \
                  (default, when none are given: \"(\" and \")\"). Separate options from \
                  delimiters that start with a dash with \"--\", e.g. scheme-validator -- '->' '<-'."
)]
struct Args {
    /// Read input from FILE instead of stdin.
    #[arg(short, long, value_name = "FILE")]
    file: Option<PathBuf>,

    /// Print the whole file with per-line depth. Without it, only errors are
    /// reported and the program prints nothing on a balanced file.
    #[arg(short, long)]
    verbose: bool,

    /// Treat DELIM as starting a line comment. May be repeated.
    #[arg(short = 'l', long, value_name = "DELIM")]
    line_comment: Vec<String>,

    /// Treat OPEN and CLOSE as a block comment pair. May be repeated.
    #[arg(short = 'c', long, num_args = 2, value_names = ["OPEN", "CLOSE"])]
    comment: Vec<String>,

    /// Allow block comments to nest inside each other. Off by default.
    #[arg(short, long)]
    nested_comments: bool,

    /// Use the simple byte-by-byte scanner instead of the default fast one.
    #[arg(short = 'b', long)]
    byte_by_byte: bool,

    /// In verbose mode, only print lines from N onward (1-based). Depth is
    /// still computed over the whole file.
    #[arg(short = 's', long, value_name = "N")]
    start_line: Option<usize>,

    /// In verbose mode, only print lines up to N (1-based).
    #[arg(short = 'e', long, value_name = "N")]
    end_line: Option<usize>,

    /// Delimiter pairs (OPEN CLOSE), e.g. '(' ')' '[' ']'.
    #[arg(value_name = "DELIM")]
    delims: Vec<String>,
}

fn main() {
    let cli = Args::parse();
    if let Err(err) = run(&build_config(cli)) {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

fn build_config(cli: Args) -> Config {
    if cli.start_line == Some(0) || cli.end_line == Some(0) {
        usage_error("line numbers are 1-based and must be >= 1");
    }
    if let (Some(s), Some(e)) = (cli.start_line, cli.end_line)
        && s > e
    {
        usage_error("--start-line must not be greater than --end-line");
    }

    let delims = if cli.delims.is_empty() {
        vec![("(".to_string(), ")".to_string())]
    } else {
        if !cli.delims.len().is_multiple_of(2) {
            usage_error("expected delimiter pairs (OPEN CLOSE), i.e. an even number of arguments");
        }
        cli.delims
            .chunks(2)
            .map(|c| (c[0].clone(), c[1].clone()))
            .collect()
    };

    let comments = cli
        .comment
        .chunks(2)
        .map(|c| (c[0].clone(), c[1].clone()))
        .collect();

    Config {
        delims,
        file: cli.file,
        line_comments: cli.line_comment,
        comments,
        nested_comments: cli.nested_comments,
        use_memmem: !cli.byte_by_byte,
        start_line: cli.start_line,
        end_line: cli.end_line,
        verbose: cli.verbose,
    }
}

fn usage_error(msg: &str) -> ! {
    clap::Error::raw(ErrorKind::InvalidValue, msg).exit()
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
