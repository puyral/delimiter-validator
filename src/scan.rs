use std::io::Write;

use crate::Config;

#[derive(Debug, Clone, Copy)]
struct Pos {
    line: usize,
    col: usize,
}

#[derive(Debug, Default)]
struct State {
    // Currently open delimiters: (pair index, position). Its length is the
    // nesting depth, and the top must match the next closing delimiter.
    stack: Vec<(usize, Pos)>,
    // Position tracking while scanning.
    scan_start: usize, // byte offset of the start of the current line
    scan_line: usize,  // 1-based number of the current line
    // State used only by the verbose per-line output.
    verbose: bool,
    line_start_depth: isize,
    display_start: Option<usize>,
    display_end: Option<usize>,
}

impl State {
    fn from_cfg(cfg: &Config) -> Self {
        State {
            verbose: cfg.verbose,
            display_start: cfg.start_line,
            display_end: cfg.end_line,
            scan_line: 1,
            ..Default::default()
        }
    }

    /// Is the given 1-indexed line number within the display range?
    fn in_range(&self, line_no: usize) -> bool {
        let above = match self.display_start {
            Some(s) => line_no >= s,
            None => true,
        };
        let below = match self.display_end {
            Some(e) => line_no <= e,
            None => true,
        };
        above && below
    }

    /// Emit the line ending at byte `boundary` (the newline index, or `file.len()`
    /// for a final line without a newline), then advance the line position.
    fn end_line(
        &mut self,
        file: &[u8],
        boundary: usize,
        out: &mut impl Write,
    ) -> Result<(), String> {
        if self.verbose && self.in_range(self.scan_line) {
            let line = str::from_utf8(&file[self.scan_start..boundary])
                .map_err(|_| format!("input is not valid UTF-8 on line {}", self.scan_line))?;
            writeln!(
                out,
                "{}: {}->{}: {line}",
                self.scan_line,
                self.line_start_depth,
                self.stack.len()
            )
            .map_err(|e| format!("failed to write output: {e}"))?;
        }
        self.line_start_depth = self.stack.len() as isize;
        self.scan_start = boundary + 1;
        self.scan_line += 1;
        Ok(())
    }
}

fn find_open<'a>(cfg: &'a Config, rest: &[u8]) -> Option<(&'a String, &'a String)> {
    cfg.comments
        .iter()
        .find(|(open, _)| rest.starts_with(open.as_bytes()))
        .map(|(o, c)| (o, c))
}

fn finalize(in_comment: &[&[u8]], s: &State, cfg: &Config) -> Result<(), String> {
    if let Some(&close) = in_comment.last() {
        return Err(format!(
            "unclosed comment, expected closing delimiter \"{}\"",
            String::from_utf8_lossy(close)
        ));
    }
    if let Some(&(idx, pos)) = s.stack.first() {
        let open = &cfg.delims[idx].0;
        return Err(format!(
            "{} unclosed opening delimiter(s) '{}' (first at line {}, column {})",
            s.stack.len(),
            open,
            pos.line,
            pos.col
        ));
    }
    Ok(())
}

/// Process the byte(s) starting at index `i` (must be `< file.len()`), updating
/// depth/comment state, printing lines (when verbose) and detecting errors.
/// Returns the index of the next byte to inspect.
fn step<'a>(
    file: &[u8],
    i: usize,
    cfg: &'a Config,
    s: &mut State,
    in_comment: &mut Vec<&'a [u8]>,
    out: &mut impl Write,
) -> Result<usize, String> {
    let rest = &file[i..];
    if file[i] == b'\n' {
        s.end_line(file, i, out)?;
        return Ok(i + 1);
    }

    // inside a block comment: only look at the active close delimiter
    if let Some(&close) = in_comment.last() {
        if rest.starts_with(close) {
            in_comment.pop();
        } else if cfg.nested_comments
            && let Some((_, open_close)) = find_open(cfg, rest)
        {
            in_comment.push(open_close.as_bytes());
        }
        return Ok(i + 1);
    }

    let col = i - s.scan_start + 1;

    // opening/closing delimiters: for each pair, try to match this position.
    for (idx, (open, close)) in cfg.delims.iter().enumerate() {
        if rest.starts_with(open.as_bytes()) {
            s.stack.push((
                idx,
                Pos {
                    line: s.scan_line,
                    col,
                },
            ));
            break;
        }
        if rest.starts_with(close.as_bytes()) {
            match s.stack.pop() {
                // top of the stack must be the matching open of the same pair
                Some((top_idx, _)) if top_idx == idx => {}
                Some((top_idx, _)) => {
                    let (expected_open, expected_close) =
                        (&cfg.delims[top_idx].0, &cfg.delims[top_idx].1);
                    return Err(format!(
                        "mismatched closing delimiter: expected '{}' to close '{}', but found '{}' at line {}, column {}",
                        expected_close, expected_open, close, s.scan_line, col
                    ));
                }
                None => {
                    return Err(format!(
                        "unmatched closing delimiter '{close}' at line {}, column {}",
                        s.scan_line, col
                    ));
                }
            }
            break;
        }
    }

    // line comment: jump to end of line
    if cfg
        .line_comments
        .iter()
        .any(|d| rest.starts_with(d.as_bytes()))
    {
        let nl = memchr::memchr(b'\n', rest).unwrap_or(file.len() - i);
        let boundary = i + nl;
        s.end_line(file, boundary, out)?;
        return Ok(boundary + 1);
    }

    // opening block comment
    if let Some((_, open_close)) = find_open(cfg, rest) {
        in_comment.push(open_close.as_bytes());
    }

    Ok(i + 1)
}

/// Baseline scanner: inspect every byte in turn.
pub fn read_all(file: &[u8], cfg: &Config, out: &mut impl Write) -> Result<(), String> {
    let mut s: State = State::from_cfg(cfg);
    let mut in_comment: Vec<&[u8]> = Vec::new();
    let mut i = 0;
    while i < file.len() {
        i = step(file, i, cfg, &mut s, &mut in_comment, out)?;
    }
    finalize(&in_comment, &s, cfg)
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
        for (open, close) in &cfg.delims {
            t[open.as_bytes()[0] as usize] = true;
            t[close.as_bytes()[0] as usize] = true;
        }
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
        for (i, &b) in file.iter().enumerate().skip(pos) {
            if self.table[b as usize] {
                return i;
            }
        }
        file.len()
    }
}

/// Scanner optimized with a substring-search fast-forward: skip to the next
/// position that could begin a delimiter or comment instead of inspecting
/// every byte. This is the linear (memmem-style) variant.
pub fn read_all_memmem(file: &[u8], cfg: &Config, out: &mut impl Write) -> Result<(), String> {
    let cand = Candidates::new(cfg);
    let mut s: State = State::from_cfg(cfg);
    let mut in_comment: Vec<&[u8]> = Vec::new();
    let mut i = 0;
    while i < file.len() {
        let next = cand.next(file, i);
        if next >= file.len() {
            break;
        }
        i = step(file, next, cfg, &mut s, &mut in_comment, out)?;
    }
    finalize(&in_comment, &s, cfg)
}

/// Run the scanner. By default only errors are reported (as `Err`); with
/// `cfg.verbose` the whole per-line depth table is emitted to `out` as well.
pub fn scan(file: &[u8], cfg: &Config, out: &mut impl Write) -> Result<(), String> {
    if cfg.use_memmem {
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
            delims: vec![(open.into(), close.into())],
            file: None,
            line_comments: vec![],
            comments: vec![],
            nested_comments: false,
            use_memmem: false,
            start_line: None,
            end_line: None,
            verbose: true,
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
    fn unmatched_close_is_reported() {
        let mut out = sink();
        let err = read_all(b"(a)\n)\n", &cfg("(", ")"), &mut out).unwrap_err();
        assert!(
            err.contains("line 2, column 1"),
            "unexpected error message: {err}"
        );
    }

    fn pairs_cfg() -> Config {
        Config {
            delims: vec![("(".into(), ")".into()), ("[".into(), "]".into())],
            file: None,
            line_comments: vec![],
            comments: vec![],
            nested_comments: false,
            use_memmem: false,
            start_line: None,
            end_line: None,
            verbose: true,
        }
    }

    #[test]
    fn multi_pair_balanced() {
        let mut out = sink();
        assert!(read_all(b"([a] [b (c)])", &pairs_cfg(), &mut out).is_ok());
    }

    #[test]
    fn cross_nesting_is_reported() {
        // `([)]` closes the '(' with ')' while '[' is still open.
        let mut out = sink();
        let err = read_all(b"([)]", &pairs_cfg(), &mut out).unwrap_err();
        assert!(
            err.contains("expected ']' to close '['") && err.contains("found ')'"),
            "unexpected error message: {err}"
        );
    }

    fn three_pairs_cfg() -> Config {
        Config {
            delims: vec![
                ("(".into(), ")".into()),
                ("[".into(), "]".into()),
                ("{".into(), "}".into()),
            ],
            file: None,
            line_comments: vec![],
            comments: vec![],
            nested_comments: false,
            use_memmem: false,
            start_line: None,
            end_line: None,
            verbose: true,
        }
    }

    #[test]
    fn cross_nesting_is_reported_second_tail() {
        let mut out = sink();
        let err = read_all(b"({)}", &three_pairs_cfg(), &mut out).unwrap_err();
        assert!(
            err.contains("expected '}' to close '{'"),
            "unexpected error message: {err}"
        );
    }

    #[test]
    fn unclosed_open_is_reported() {
        let mut out = sink();
        let err = read_all(b"(a\n  (b\n", &cfg("(", ")"), &mut out).unwrap_err();
        assert!(
            err.contains("line 1, column 1"),
            "unexpected error message: {err}"
        );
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
        // The parens after "; " must be ignored; this input only balances if
        // the line comment is really skipped.
        assert!(read_all(b"(a ; (unclosed))\n(b))", &c, &mut out).is_ok());
    }

    #[test]
    fn line_filter_keeps_depth_accurate() {
        let data = b"(a (b)\n  c)\n(d)\n";
        let mut c = cfg("(", ")");
        c.start_line = Some(2);
        c.end_line = Some(2);
        let mut out = Vec::new();
        assert!(read_all(data, &c, &mut out).is_ok());
        // The filtered range shows only line 2, but with the depth that line
        // actually has after accounting for the lines above it.
        assert_eq!(out, b"2: 1->0:   c)\n");
    }

    #[test]
    fn line_filter_start_only() {
        let mut c = cfg("(", ")");
        c.start_line = Some(2);
        let data = b"(a\nb)\n(c)\n";
        let mut out = Vec::new();
        assert!(read_all(data, &c, &mut out).is_ok());
        assert_eq!(out, b"2: 1->0: b)\n3: 0->0: (c)\n");
    }

    #[test]
    fn non_verbose_emits_nothing_on_success() {
        let mut c = cfg("(", ")");
        c.verbose = false;
        let mut out = Vec::new();
        assert!(read_all(b"(a)\n(b)\n", &c, &mut out).is_ok());
        assert!(out.is_empty());
    }

    #[test]
    fn non_verbose_still_reports_errors() {
        let mut c = cfg("(", ")");
        c.verbose = false;
        let mut out = sink();
        assert!(read_all(b"(a\n", &c, &mut out).is_err());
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
        let mut cf = cfg("(", ")");
        cf.start_line = Some(2);
        cf.end_line = Some(3);
        let configs = vec![c, cn, cfg("{", "}"), cfg("(", ")"), cf];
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
                    oa,
                    ob,
                    "baseline/memmem output mismatch for {:?} cfg nested={}",
                    String::from_utf8_lossy(data),
                    c.nested_comments
                );
            }
        }
    }
}
