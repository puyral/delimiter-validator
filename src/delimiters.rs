use memchr::Memchr3;

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct DelimiterPair {
    open: u8,
    close: u8,
}

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord)]
enum Direction {
    Forward,
    Backward,
}

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Open,
    Close,
}

macro_rules! mk_pairs {
  ($($name:ident $open:literal $close:literal),*) => {
      $(pub static $name: DelimiterPair = DelimiterPair {open:$open, close: $close};)*
  };
}

mk_pairs!(
  PARENTHESIS b'(' b')',
  SQ_BRACKETS b'[' b']',
  C_BRACKETS b'{' b'}',
  ANGLE_BRACKET b'<' b'>'
);

impl DelimiterPair {
    pub const fn get(&self, kind: Kind) -> u8 {
        match kind {
            Kind::Open => self.open,
            Kind::Close => self.close,
        }
    }

    pub const fn get_kind(&self, char: u8) -> Option<Kind> {
        if char == self.open {
            Some(Kind::Open)
        } else if char == self.close {
            Some(Kind::Close)
        } else {
            None
        }
    }

    fn find_next(&self, chars: &[u8], direction: Direction) -> Option<usize> {
        match direction {
            Direction::Forward => memchr::memchr3(self.open, self.close, b'\n', chars),
            Direction::Backward => memchr::memrchr3(self.open, self.close, b'\n', chars),
        }
    }

    pub fn find_pair<'a>(self, before: &'a [u8], after: &'a [u8]) -> Result<Pair<'a>, &'static str> {
        let (direction, haystack) = match (before.first(), after.last()) {
            (Some(&c), _) if c == self.open => (Direction::Forward, before),
            (_, Some(&c)) if c == self.close => (Direction::Backward, after),
            _ => return Err("not a good starting point"),
        };
        let mut depth = 0usize;
        let iter = DelimIterator {
            delim: self,
            current_line: 0,
            chars: haystack,
            direction,
        };
        let kind = match direction {
            Direction::Forward => Kind::Open,
            Direction::Backward => Kind::Close,
        };

        for l in iter {
            if l.kind == kind {
                depth += 1
            } else {
                depth -= 1
            }

            if depth == 0 {
                return Ok(Pair {
                    line_num: l.line_num,
                    char: l.char,
                    line: l.line_start,
                });
            }
        }

        Err("no corresponding pair found")
    }

    pub fn iter_depth(self, haystack: &[u8]) -> impl Iterator<Item = (isize, &[u8])> {
        let mut j = 0usize;
        let mut depth = 0isize;
        memchr::memchr3_iter(self.open, self.close, b'\n', haystack).filter_map(move |i| match self
            .get_kind(haystack[i])
        {
            Some(Kind::Open) => {
                depth += 1;
                None
            }
            Some(Kind::Close) => {
                depth -= 1;
                None
            }
            None => { // is '\n'
                let ret = &haystack[j..i];
                j = i + 1;
                Some((depth, ret))
            }
        })
    }
}

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct Location<'a> {
    line_start: &'a [u8],
    pub line_num: usize,
    char: usize,
    kind: Kind,
}

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pair<'a> {
    pub line: &'a [u8],
    pub char: usize,
    pub line_num: usize,
}

#[derive(Debug, Clone)]
pub struct DelimIterator<'a> {
    delim: DelimiterPair,
    current_line: usize,
    chars: &'a [u8],
    direction: Direction,
}

impl<'a> Iterator for DelimIterator<'a> {
    type Item = Location<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let Self {
            delim,
            current_line,
            chars,
            direction,
        } = self;
        while let Some(i) = delim.find_next(chars, *direction) {
            let c = chars[i];
            if c == b'\n' {
                *current_line += 1;
                *chars = update_char(chars, i, *direction);
            }
            if let Some(kind) = delim.get_kind(c) {
                return Some(Location {
                    line_start: chars,
                    line_num: *current_line,
                    char: i,
                    kind,
                });
            }
        }
        None
    }
}

fn update_char<'a>(chars: &mut &'a [u8], i: usize, direction: Direction) -> &'a [u8] {
    match direction {
        Direction::Forward => &chars[i..],
        Direction::Backward => {
            if i == 0 {
                &[]
            } else {
                &chars[..(i - 1)]
            }
        }
    }
}

#[derive(Debug, Clone)]
struct DepthIterator {
    delim: DelimiterPair,
    depth: usize,
    last_idx: usize,
}
