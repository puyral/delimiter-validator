use std::io::Write;

use crate::Config;

#[derive(Debug, Default)]
struct State {
    depth: isize,
    start_line: usize,
    start_depth: isize,
    line_n: usize,
}

impl State {
    fn println(&mut self, file: &[u8], i: usize, out: &mut dyn Write) -> Result<(), String> {
        let line = str::from_utf8(&file[self.start_line..i])
            .map_err(|_| format!("input is not valid UTF-8 on line {}", self.line_n + 1))?;
        writeln!(out, "{}: {line}", self.start_depth)
            .map_err(|e| format!("failed to write output: {e}"))?;
        self.start_depth = self.depth;
        self.start_line = i + 1;
        self.line_n += 1;
        Ok(())
    }
}

fn find_open<'a>(cfg: &'a Config, rest: &[u8]) -> Option<(&'a String, &'a String)> {
    cfg.comments
        .iter()
        .find(|(open, _)| rest.starts_with(open.as_bytes()))
        .map(|(o, c)| (o, c))
}

fn check_unclosed(in_comment: &[&[u8]]) -> Result<(), String> {
    if let Some(&close) = in_comment.last() {
        return Err(format!(
            "unclosed comment, expected closing delimiter \"{}\"",
            String::from_utf8_lossy(close)
        ));
    }
    Ok(())
}

/// Process the byte(s) starting at index `i` (must be `< file.len()`), updating
/// depth/comment state and printing lines as needed. Returns the index of the
/// next byte to inspect.
fn step<'a>(
    file: &[u8],
    i: usize,
    cfg: &'a Config,
    s: &mut State,
    in_comment: &mut Vec<&'a [u8]>,
    out: &mut dyn Write,
) -> Result<usize, String> {
    let rest = &file[i..];
    if file[i] == b'\n' {
        s.println(file, i, out)?;
        return Ok(i + 1);
    }

    // inside a block comment: only look at the active close delimiter
    if let Some(&close) = in_comment.last() {
        if rest.starts_with(close) {
            in_comment.pop();
        } else if cfg.nested_comments {
            if let Some((_, open_close)) = find_open(cfg, rest) {
                in_comment.push(open_close.as_bytes());
            }
        }
        return Ok(i + 1);
    }

    // opening/closing delimiter
    if rest.starts_with(cfg.open.as_bytes()) {
        s.depth += 1;
    } else if rest.starts_with(cfg.close.as_bytes()) {
        s.depth -= 1;
    }

    // line comment: jump to end of line
    if cfg
        .line_comments
        .iter()
        .any(|d| rest.starts_with(d.as_bytes()))
    {
        let nl = memchr::memchr(b'\n', rest).unwrap_or(file.len() - i);
        s.println(file, i + nl, out)?;
        return Ok(i + nl + 1);
    }

    // opening block comment
    if let Some((_, open_close)) = find_open(cfg, rest) {
        in_comment.push(open_close.as_bytes());
    }

    Ok(i + 1)
}

/// Baseline scanner: inspect every byte in turn.
pub fn read_all(file: &[u8], cfg: &Config, out: &mut dyn Write) -> Result<(), String> {
    let mut s: State = Default::default();
    let mut in_comment: Vec<&[u8]> = Vec::new();
    let mut i = 0;
    while i < file.len() {
        i = step(file, i, cfg, &mut s, &mut in_comment, out)?;
    }
    check_unclosed(&in_comment)
}

/// The set of first bytes that can begin a "significant" token: the open and
/// close delimiters, every comment opener (line and block), and a newline.
/// A delimiter/substring can only match at a position whose first byte is in
/// this set, so we can fast-forward over runs of uninteresting bytes in a
/// single linear pass (memchr-style) instead of checking every byte.
struct Candidates {
    table: [bool; 256],
}

impl Candidates {
    fn new(cfg: &Config) -> Self {
        let mut t = [false; 256];
        t[b'\n' as usize] = true;
        t[cfg.open.as_bytes()[0] as usize] = true;
        t[cfg.close.as_bytes()[0] as usize] = true;
        for lc in &cfg.line_comments {
            t[lc.as_bytes()[0] as usize] = true;
        }
        for (o, c) in &cfg.comments {
            t[o.as_bytes()[0] as usize] = true;
            t[c.as_bytes()[0] as usize] = true;
        }
        Candidates { table: t }
    }

    /// First index `>= pos` whose byte could start a significant token, or
    /// `file.len()` if none. Linear in the scanned region (no re-scanning).
    #[inline]
    fn next(&self, file: &[u8], pos: usize) -> usize {
        for i in pos..file.len() {
            if self.table[file[i] as usize] {
                return i;
            }
        }
        file.len()
    }
}

/// Scanner optimized with a substring-search fast-forward: skip to the next
/// position that could begin a delimiter or comment instead of inspecting
/// every byte. This is the linear (memmem-style) variant.
pub fn read_all_memmem(file: &[u8], cfg: &Config, out: &mut dyn Write) -> Result<(), String> {
    let cand = Candidates::new(cfg);
    let mut s: State = Default::default();
    let mut in_comment: Vec<&[u8]> = Vec::new();
    let mut i = 0;
    while i < file.len() {
        let next = cand.next(file, i);
        if next >= file.len() {
            break;
        }
        i = step(file, next, cfg, &mut s, &mut in_comment, out)?;
    }
    check_unclosed(&in_comment)
}

/// Run the scanner, using the memmem (substring-search) variant when
/// `use_memmem` is set. Output is written to `out`.
pub fn scan<W: Write>(file: &[u8], cfg: &Config, use_memmem: bool, out: &mut W) -> Result<(), String> {
    if use_memmem {
        read_all_memmem(file, cfg, out)
    } else {
        read_all(file, cfg, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sink() -> Vec<u8> {
        Vec::new()
    }

    fn cfg(open: &str, close: &str) -> Config {
        Config {
            open: open.into(),
            close: close.into(),
            file: None,
            line_comments: vec![],
            comments: vec![],
            nested_comments: false,
            use_memmem: false,
        }
    }

    #[test]
    fn balanced_parens() {
        let mut out = sink();
        assert!(read_all(b"(a (b)) (c)\n", &cfg("(", ")"), &mut out).is_ok());
    }

    #[test]
    fn non_utf8_is_reported() {
        let mut out = sink();
        assert!(read_all(b"\xff\xfe\n", &cfg("(", ")"), &mut out).is_err());
    }

    #[test]
    fn non_nested_comment_ignores_inner_openers() {
        let mut c = cfg("(", ")");
        c.comments = vec![("#|".into(), "|#".into())];
        let mut out = sink();
        assert!(read_all(b"#| outer #| inner |# tail", &c, &mut out).is_ok());
    }

    #[test]
    fn nested_comment_reports_unclosed() {
        let mut c = cfg("(", ")");
        c.comments = vec![("#|".into(), "|#".into())];
        c.nested_comments = true;
        let mut out = sink();
        assert!(read_all(b"#| outer #| inner |# tail", &c, &mut out).is_err());
    }

    #[test]
    fn nested_comment_balanced() {
        let mut c = cfg("(", ")");
        c.comments = vec![("#|".into(), "|#".into())];
        c.nested_comments = true;
        let mut out = sink();
        assert!(read_all(b"#| a #| b |# c |#", &c, &mut out).is_ok());
    }

    #[test]
    fn line_comments_are_skipped() {
        let mut c = cfg("(", ")");
        c.line_comments = vec![";".into()];
        let mut out = sink();
        assert!(read_all(b"(a ; (unclosed))\n(b)", &c, &mut out).is_ok());
    }

    /// The memmem scanner must be byte-for-byte equivalent to the baseline.
    fn sample() -> Vec<&'static [u8]> {
        vec![
            b"",
            b"(a (b)) (c)\n",
            b"#| outer #| inner |# tail",
            b"(; ( ;\n)",
            b"a\n\nb\n",
            b"\xff\xfe\n",
        ]
    }

    #[test]
    fn memmem_matches_baseline() {
        let mut c = cfg("(", ")");
        c.line_comments = vec![";".into()];
        c.comments = vec![("#|".into(), "|#".into())];
        let mut cn = cfg("(", ")");
        cn.line_comments = vec![";".into()];
        cn.comments = vec![("#|".into(), "|#".into())];
        cn.nested_comments = true;
        let configs = vec![c, cn, cfg("{", "}"), cfg("(", ")")];
        for c in &configs {
            for data in sample() {
                let mut oa = sink();
                let mut ob = sink();
                let a = read_all(data, c, &mut oa);
                let b = read_all_memmem(data, c, &mut ob);
                assert_eq!(
                    a.is_ok(),
                    b.is_ok(),
                    "baseline/memmem Ok mismatch for {:?} cfg nested={}",
                    String::from_utf8_lossy(data),
                    c.nested_comments
                );
                assert_eq!(
                    format!("{a:?}"),
                    format!("{b:?}"),
                    "baseline/memmem result mismatch for {:?} cfg nested={}",
                    String::from_utf8_lossy(data),
                    c.nested_comments
                );
                assert_eq!(
                    oa, ob,
                    "baseline/memmem output mismatch for {:?} cfg nested={}",
                    String::from_utf8_lossy(data),
                    c.nested_comments
                );
            }
        }
    }
}
