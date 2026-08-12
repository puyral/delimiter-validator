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
                  (default, when none are given: \"(\" and \")\"). \'-t scheme\' sets (), [] with \
                  ; line comments and nested #| |# comments; \'-t rust\' sets (), {}, [] with // and \
                  /* */ comments and no nesting. \'scheme\' and \'rust\' also treat a double quote \
                  (\"\") as a comment, so delimiters inside string literals are ignored. NOTE: \
                  escaped quotes are NOT handled yet, so a \\\" inside a string will close it \
                  early. Explicit delimiters and comment flags override the template. Separate \
                  options from delimiters that start with a dash with \"--\", e.g. \
                  scheme-validator -- '->' '<-'."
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

    /// Preset mode: "scheme" (subsets (), [] ; comments and nested #| |#) or
    /// "rust" ((), {}, [] with // and /* */, no nesting). Both treat a double
    /// quote as a comment (escaped quotes not handled). Any explicit
    /// delimiter/comment flags override the template.
    #[arg(short, long, value_name = "NAME")]
    template: Option<String>,

    /// Delimiter pairs (OPEN CLOSE), e.g. '(' ')' '[' ']'. Overrides the
    /// template's delimiters if a template is given.
    #[arg(value_name = "DELIM")]
    delims: Vec<String>,
}

struct Template {
    delims: &'static [(&'static str, &'static str)],
    line_comments: &'static [&'static str],
    comments: &'static [(&'static str, &'static str)],
    nested: bool,
}

const SCHEME: Template = Template {
    delims: &[("(", ")"), ("[", "]")],
    line_comments: &[";"],
    comments: &[("#|", "|#"), ("\"", "\"")],
    nested: true,
};

const RUST: Template = Template {
    delims: &[("(", ")"), ("{", "}"), ("[", "]")],
    line_comments: &["//"],
    comments: &[("/*", "*/"), ("\"", "\"")],
    nested: false,
};

fn main() {
    let cli = Args::parse();
    if let Err(err) = run(&build_config(cli)) {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

fn template(name: &str) -> Option<&'static Template> {
    match name {
        "scheme" => Some(&SCHEME),
        "rust" => Some(&RUST),
        _ => None,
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

    let tpl = match cli.template.as_deref() {
        None => None,
        Some(name) => template(name).or_else(|| {
            usage_error("unknown template; available: scheme, rust");
        }),
    };

    // Explicit delimiters override the template's.
    let delims: Vec<(String, String)> = if !cli.delims.is_empty() {
        if !cli.delims.len().is_multiple_of(2) {
            usage_error("expected delimiter pairs (OPEN CLOSE), i.e. an even number of arguments");
        }
        cli.delims
            .chunks(2)
            .map(|c| (c[0].clone(), c[1].clone()))
            .collect()
    } else if let Some(t) = tpl {
        t.delims
            .iter()
            .map(|(o, c)| (o.to_string(), c.to_string()))
            .collect()
    } else {
        vec![("(".to_string(), ")".to_string())]
    };

    let line_comments: Vec<String> = if !cli.line_comment.is_empty() {
        cli.line_comment
    } else if let Some(t) = tpl {
        t.line_comments.iter().map(|s| s.to_string()).collect()
    } else {
        vec![]
    };

    let comments: Vec<(String, String)> = if !cli.comment.is_empty() {
        cli.comment
            .chunks(2)
            .map(|c| (c[0].clone(), c[1].clone()))
            .collect()
    } else if let Some(t) = tpl {
        t.comments
            .iter()
            .map(|(o, c)| (o.to_string(), c.to_string()))
            .collect()
    } else {
        vec![]
    };

    let nested_comments = cli.nested_comments || tpl.is_some_and(|t| t.nested);

    Config {
        delims,
        file: cli.file,
        line_comments,
        comments,
        nested_comments,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn build(args: &[&str]) -> Config {
        let mut argv = vec!["scheme-validator"];
        argv.extend_from_slice(args);
        build_config(Args::parse_from(argv))
    }

    #[test]
    fn default_is_single_paren_pair() {
        let c = build(&[]);
        assert_eq!(c.delims, vec![("(".to_string(), ")".to_string())]);
        assert!(c.line_comments.is_empty());
        assert!(c.comments.is_empty());
        assert!(!c.nested_comments);
    }

    #[test]
    fn scheme_template() {
        let c = build(&["-t", "scheme"]);
        assert_eq!(c.delims, vec![("(".into(), ")".into()), ("[".into(), "]".into())]);
        assert_eq!(c.line_comments, vec![";".to_string()]);
        assert_eq!(
            c.comments,
            vec![("#|".into(), "|#".into()), ("\"".into(), "\"".into())]
        );
        assert!(c.nested_comments);
    }

    #[test]
    fn rust_template() {
        let c = build(&["-t", "rust"]);
        assert_eq!(
            c.delims,
            vec![
                ("(".into(), ")".into()),
                ("{".into(), "}".into()),
                ("[".into(), "]".into())
            ]
        );
        assert_eq!(c.line_comments, vec!["//".to_string()]);
        assert_eq!(
            c.comments,
            vec![("/*".into(), "*/".into()), ("\"".into(), "\"".into())]
        );
        assert!(!c.nested_comments);
    }

    #[test]
    fn explicit_delims_override_template() {
        let c = build(&["-t", "scheme", "'('", "')'"]);
        assert_eq!(c.delims, vec![("'('".to_string(), "')'".to_string())]);
        // comments still come from the template
        assert_eq!(
            c.comments,
            vec![("#|".into(), "|#".into()), ("\"".into(), "\"".into())]
        );
    }

    #[test]
    fn explicit_comments_override_template() {
        let c = build(&["-t", "scheme", "-l", ";;"]);
        assert_eq!(c.line_comments, vec![";;".to_string()]);
    }
}
