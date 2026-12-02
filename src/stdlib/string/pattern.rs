//! Lua pattern matching, ported from the matcher in PUC-Rio Lua 5.4 (`lstrlib.c`).
//!
//! The code follows the C structure closely, including its limits (32 captures, a recursion
//! depth of 200) and its error messages, so that the differential tests in
//! `tests/pattern_differential.rs` can compare results with stock Lua byte for byte.
//!
//! Matching works on bytes and uses the C locale's character classes.

pub const MAX_CAPTURES: usize = 32;

/// The C matcher's `MAXCCALLS`: the most nested `match` calls before "pattern too complex".
const MAX_CALLS: usize = 200;

const CAP_UNFINISHED: isize = -1;
const CAP_POSITION: isize = -2;

/// Characters that make a pattern more than a plain substring (`nospecials` in `lstrlib.c`).
const SPECIALS: &[u8] = b"^$*+?.([%-";

pub type Result<T> = std::result::Result<T, String>;

/// A capture as produced by a match: a slice of the subject, or a position capture `()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap<'a> {
    Str(&'a [u8]),
    Pos(i64),
}

/// The result of a successful `find` or `match`.
#[derive(Debug)]
pub struct Found<'a> {
    /// 0-based index of the first byte of the match.
    pub start: usize,
    /// 0-based index one past the last byte of the match.
    pub end: usize,
    pub captures: Vec<Cap<'a>>,
}

#[derive(Clone, Copy)]
struct Capture {
    start: usize,
    len: isize,
}

struct Matcher<'a> {
    src: &'a [u8],
    pat: &'a [u8],
    depth: usize,
    level: usize,
    captures: [Capture; MAX_CAPTURES],
}

impl<'a> Matcher<'a> {
    fn new(src: &'a [u8], pat: &'a [u8]) -> Self {
        Matcher {
            src,
            pat,
            depth: MAX_CALLS,
            level: 0,
            captures: [Capture { start: 0, len: 0 }; MAX_CAPTURES],
        }
    }

    /// Clears the per-attempt state, as `reprepstate` does in C.
    fn reset(&mut self) {
        self.level = 0;
        self.depth = MAX_CALLS;
    }

    /// The pattern byte at `i`, or 0 past the end (the C code relies on the terminator).
    fn pc(&self, i: usize) -> u8 {
        self.pat.get(i).copied().unwrap_or(0)
    }

    fn do_match(&mut self, s: usize, p: usize) -> Result<Option<usize>> {
        if self.depth == 0 {
            return Err("pattern too complex".to_owned());
        }
        self.depth -= 1;
        let result = self.match_here(s, p);
        self.depth += 1;
        result
    }

    /// The body of C's `match`. `continue` plays the role of `goto init`.
    fn match_here(&mut self, mut s: usize, mut p: usize) -> Result<Option<usize>> {
        loop {
            if p == self.pat.len() {
                return Ok(Some(s));
            }
            match self.pat[p] {
                b'(' => {
                    return if self.pc(p + 1) == b')' {
                        self.start_capture(s, p + 2, CAP_POSITION)
                    } else {
                        self.start_capture(s, p + 1, CAP_UNFINISHED)
                    };
                }
                b')' => return self.end_capture(s, p + 1),
                b'$' if p + 1 == self.pat.len() => {
                    return Ok(if s == self.src.len() { Some(s) } else { None });
                }
                b'%' if self.pc(p + 1) == b'b' => match self.match_balance(s, p + 2)? {
                    Some(next) => {
                        s = next;
                        p += 4;
                    }
                    None => return Ok(None),
                },
                b'%' if self.pc(p + 1) == b'f' => {
                    p += 2;
                    if self.pc(p) != b'[' {
                        return Err("missing '[' after '%f' in pattern".to_owned());
                    }
                    let ep = self.class_end(p)?;
                    let prev = if s == 0 { 0 } else { self.src[s - 1] };
                    let cur = self.src.get(s).copied().unwrap_or(0);
                    if !self.bracket_class(prev, p, ep - 1) && self.bracket_class(cur, p, ep - 1) {
                        p = ep;
                        continue;
                    }
                    return Ok(None);
                }
                b'%' if self.pc(p + 1).is_ascii_digit() => {
                    match self.match_capture(s, self.pc(p + 1))? {
                        Some(next) => {
                            s = next;
                            p += 2;
                        }
                        None => return Ok(None),
                    }
                }
                _ => {
                    let ep = self.class_end(p)?;
                    let ec = self.pc(ep);
                    if !self.single_match(s, p, ep) {
                        if ec == b'*' || ec == b'?' || ec == b'-' {
                            p = ep + 1;
                            continue;
                        }
                        return Ok(None);
                    }
                    match ec {
                        b'?' => {
                            if let Some(res) = self.do_match(s + 1, ep + 1)? {
                                return Ok(Some(res));
                            }
                            p = ep + 1;
                        }
                        b'+' => return self.max_expand(s + 1, p, ep),
                        b'*' => return self.max_expand(s, p, ep),
                        b'-' => return self.min_expand(s, p, ep),
                        _ => {
                            s += 1;
                            p = ep;
                        }
                    }
                }
            }
        }
    }

    /// Index just past the single-character class starting at `p` (C's `classEnd`).
    fn class_end(&self, p: usize) -> Result<usize> {
        let c = self.pat[p];
        let mut p = p + 1;
        if c == b'%' {
            if p >= self.pat.len() {
                return Err("malformed pattern (ends with '%')".to_owned());
            }
            return Ok(p + 1);
        }
        if c == b'[' {
            if self.pc(p) == b'^' {
                p += 1;
            }
            loop {
                // Look for the closing ']'; the first character after '[' may itself be ']'.
                if p >= self.pat.len() {
                    return Err("malformed pattern (missing ']')".to_owned());
                }
                let cc = self.pat[p];
                p += 1;
                if cc == b'%' && p < self.pat.len() {
                    p += 1;
                }
                if self.pc(p) == b']' {
                    break;
                }
            }
            return Ok(p + 1);
        }
        Ok(p)
    }

    fn single_match(&self, s: usize, p: usize, ep: usize) -> bool {
        let Some(&c) = self.src.get(s) else {
            return false;
        };
        match self.pat[p] {
            b'.' => true,
            b'%' => match_class(c, self.pc(p + 1)),
            b'[' => self.bracket_class(c, p, ep - 1),
            pc => pc == c,
        }
    }

    /// Whether `c` is in the set `[...]` whose `[` is at `p` and whose `]` is at `ec`.
    fn bracket_class(&self, c: u8, mut p: usize, ec: usize) -> bool {
        let mut sig = true;
        if self.pc(p + 1) == b'^' {
            sig = false;
            p += 1;
        }
        loop {
            p += 1;
            if p >= ec {
                break;
            }
            if self.pat[p] == b'%' {
                p += 1;
                if match_class(c, self.pc(p)) {
                    return sig;
                }
            } else if self.pc(p + 1) == b'-' && p + 2 < ec {
                p += 2;
                if self.pat[p - 2] <= c && c <= self.pat[p] {
                    return sig;
                }
            } else if self.pat[p] == c {
                return sig;
            }
        }
        !sig
    }

    fn max_expand(&mut self, s: usize, p: usize, ep: usize) -> Result<Option<usize>> {
        let mut i = 0;
        while self.single_match(s + i, p, ep) {
            i += 1;
        }
        // Try the longest run first, then give back one character at a time.
        loop {
            if let Some(res) = self.do_match(s + i, ep + 1)? {
                return Ok(Some(res));
            }
            if i == 0 {
                return Ok(None);
            }
            i -= 1;
        }
    }

    fn min_expand(&mut self, mut s: usize, p: usize, ep: usize) -> Result<Option<usize>> {
        loop {
            if let Some(res) = self.do_match(s, ep + 1)? {
                return Ok(Some(res));
            }
            if self.single_match(s, p, ep) {
                s += 1;
            } else {
                return Ok(None);
            }
        }
    }

    fn start_capture(&mut self, s: usize, p: usize, what: isize) -> Result<Option<usize>> {
        if self.level >= MAX_CAPTURES {
            return Err("too many captures".to_owned());
        }
        self.captures[self.level] = Capture {
            start: s,
            len: what,
        };
        self.level += 1;
        let res = self.do_match(s, p)?;
        if res.is_none() {
            self.level -= 1;
        }
        Ok(res)
    }

    fn end_capture(&mut self, s: usize, p: usize) -> Result<Option<usize>> {
        let l = self.capture_to_close()?;
        self.captures[l].len = (s - self.captures[l].start) as isize;
        let res = self.do_match(s, p)?;
        if res.is_none() {
            self.captures[l].len = CAP_UNFINISHED;
        }
        Ok(res)
    }

    fn capture_to_close(&self) -> Result<usize> {
        let mut level = self.level;
        while level > 0 {
            level -= 1;
            if self.captures[level].len == CAP_UNFINISHED {
                return Ok(level);
            }
        }
        Err("invalid pattern capture".to_owned())
    }

    /// Resolves a back-reference digit (`%1`..`%9`) to a capture index.
    fn check_capture(&self, digit: u8) -> Result<usize> {
        let idx = digit as isize - b'1' as isize;
        if idx < 0
            || idx as usize >= self.level
            || self.captures[idx as usize].len == CAP_UNFINISHED
        {
            return Err(format!("invalid capture index %{}", idx + 1));
        }
        Ok(idx as usize)
    }

    fn match_capture(&self, s: usize, digit: u8) -> Result<Option<usize>> {
        let idx = self.check_capture(digit)?;
        let Capture { start, len } = self.captures[idx];
        if len < 0 {
            // A position capture has no text to repeat.
            return Ok(None);
        }
        let len = len as usize;
        let rest = &self.src[s..];
        if rest.len() >= len && self.src[start..start + len] == rest[..len] {
            Ok(Some(s + len))
        } else {
            Ok(None)
        }
    }

    /// `%bxy`: balanced match of `pat[p]` and `pat[p + 1]`, starting at `s`.
    fn match_balance(&self, s: usize, p: usize) -> Result<Option<usize>> {
        if p + 1 >= self.pat.len() {
            return Err("malformed pattern (missing arguments to '%b')".to_owned());
        }
        if s >= self.src.len() || self.src[s] != self.pat[p] {
            return Ok(None);
        }
        let (open, close) = (self.pat[p], self.pat[p + 1]);
        let mut depth = 1;
        let mut s = s;
        loop {
            s += 1;
            if s >= self.src.len() {
                return Ok(None);
            }
            if self.src[s] == close {
                depth -= 1;
                if depth == 0 {
                    return Ok(Some(s + 1));
                }
            } else if self.src[s] == open {
                depth += 1;
            }
        }
    }

    /// The value of capture `i`, for a match spanning `s..e` (C's `get_onecapture`).
    fn get_capture(&self, i: usize, s: usize, e: usize) -> Result<Cap<'a>> {
        let src = self.src;
        if i >= self.level {
            if i == 0 {
                return Ok(Cap::Str(&src[s..e]));
            }
            return Err(format!("invalid capture index %{}", i + 1));
        }
        let Capture { start, len } = self.captures[i];
        match len {
            CAP_UNFINISHED => Err("unfinished capture".to_owned()),
            CAP_POSITION => Ok(Cap::Pos(start as i64 + 1)),
            len => Ok(Cap::Str(&src[start..start + len as usize])),
        }
    }

    /// The captures of a match spanning `s..e`. With no explicit captures, `whole` selects the
    /// whole match as the single capture.
    fn captures_of(&self, s: usize, e: usize, whole: bool) -> Result<Vec<Cap<'a>>> {
        let n = if self.level == 0 && whole {
            1
        } else {
            self.level
        };
        (0..n).map(|i| self.get_capture(i, s, e)).collect()
    }
}

/// C's `match_class`: whether `c` belongs to the class named by the letter `cl` (`%a`, `%D`...).
fn match_class(c: u8, cl: u8) -> bool {
    let res = match cl.to_ascii_lowercase() {
        b'a' => c.is_ascii_alphabetic(),
        b'c' => c.is_ascii_control(),
        b'd' => c.is_ascii_digit(),
        b'g' => c.is_ascii_graphic(),
        b'l' => c.is_ascii_lowercase(),
        b'p' => c.is_ascii_punctuation(),
        b's' => matches!(c, b' ' | b'\t'..=b'\r'),
        b'u' => c.is_ascii_uppercase(),
        b'w' => c.is_ascii_alphanumeric(),
        b'x' => c.is_ascii_hexdigit(),
        _ => return cl == c,
    };
    if cl.is_ascii_uppercase() {
        !res
    } else {
        res
    }
}

/// Lua's `posrelatI`: turns a 1-based, possibly negative, start position into a positive one.
fn start_position(pos: i64, len: usize) -> i64 {
    let len = len as i64;
    if pos > 0 {
        pos
    } else if pos == 0 || pos < -len {
        1
    } else {
        len + pos + 1
    }
}

fn find_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Shared body of `string.find` and `string.match` (C's `str_find_aux`).
fn search<'a>(
    src: &'a [u8],
    pat: &'a [u8],
    init: Option<i64>,
    plain: bool,
    find: bool,
) -> Result<Option<Found<'a>>> {
    let init = start_position(init.unwrap_or(1), src.len()) - 1;
    if init > src.len() as i64 {
        return Ok(None);
    }
    let init = init as usize;

    if find && (plain || !pat.iter().any(|c| SPECIALS.contains(c))) {
        return Ok(find_subslice(&src[init..], pat).map(|pos| Found {
            start: init + pos,
            end: init + pos + pat.len(),
            captures: Vec::new(),
        }));
    }

    let anchor = pat.first() == Some(&b'^');
    let pat = if anchor { &pat[1..] } else { pat };
    let mut m = Matcher::new(src, pat);
    let mut s1 = init;
    loop {
        m.reset();
        if let Some(e) = m.do_match(s1, 0)? {
            let captures = if find {
                m.captures_of(s1, e, false)?
            } else {
                m.captures_of(s1, e, true)?
            };
            return Ok(Some(Found {
                start: s1,
                end: e,
                captures,
            }));
        }
        if anchor || s1 >= src.len() {
            return Ok(None);
        }
        s1 += 1;
    }
}

/// `string.find(src, pat, init, plain)`.
pub fn find<'a>(
    src: &'a [u8],
    pat: &'a [u8],
    init: Option<i64>,
    plain: bool,
) -> Result<Option<Found<'a>>> {
    search(src, pat, init, plain, true)
}

/// `string.match(src, pat, init)`.
pub fn r#match<'a>(src: &'a [u8], pat: &'a [u8], init: Option<i64>) -> Result<Option<Found<'a>>> {
    search(src, pat, init, false, false)
}

/// An in-progress `string.gmatch` iterator. It owns its subject and pattern, so it can outlive
/// the call that created it.
pub struct Gmatch {
    subject: Vec<u8>,
    pattern: Vec<u8>,
    /// Where the next search starts (0-based).
    src: usize,
    /// End of the last match, so an empty match is not reported twice in a row.
    last: Option<usize>,
}

impl Gmatch {
    /// `init` is the 1-based start position as given to `string.gmatch`.
    pub fn new(subject: Vec<u8>, pattern: Vec<u8>, init: Option<i64>) -> Self {
        let len = subject.len();
        let init = (start_position(init.unwrap_or(1), len) - 1).min(len as i64 + 1);
        Gmatch {
            subject,
            pattern,
            src: init as usize,
            last: None,
        }
    }

    /// Advances to the next match and passes its captures to `f`. Returns `Ok(None)` when there
    /// are no more matches; `f` is not called then.
    pub fn next_with<R>(&mut self, f: impl FnOnce(&[Cap<'_>]) -> Result<R>) -> Result<Option<R>> {
        let len = self.subject.len();
        let mut m = Matcher::new(&self.subject, &self.pattern);
        let mut src = self.src;
        while src <= len {
            m.reset();
            if let Some(e) = m.do_match(src, 0)? {
                if Some(e) != self.last {
                    let captures = m.captures_of(src, e, true)?;
                    let result = f(&captures)?;
                    self.src = e;
                    self.last = Some(e);
                    return Ok(Some(result));
                }
            }
            src += 1;
        }
        self.src = src;
        Ok(None)
    }
}

/// The captures of one `gsub` match, read on demand. Stock Lua only reads a capture when the
/// replacement uses it, so a broken capture the replacement never touches is not an error.
pub struct Captures<'m, 'a> {
    matcher: &'m Matcher<'a>,
    start: usize,
    end: usize,
}

impl<'m, 'a> Captures<'m, 'a> {
    /// The whole match, as `%0` names it.
    pub fn whole(&self) -> &'a [u8] {
        &self.matcher.src[self.start..self.end]
    }

    /// Capture `i` (0-based); see `Matcher::get_capture`.
    pub fn get(&self, i: usize) -> Result<Cap<'a>> {
        self.matcher.get_capture(i, self.start, self.end)
    }
}

/// Expands a `string.gsub` replacement string: `%0` is the whole match, `%1`..`%9` are captures
/// and `%%` is a literal percent sign.
pub fn expand_replacement(repl: &[u8], caps: &Captures<'_, '_>) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(repl.len());
    let mut i = 0;
    while i < repl.len() {
        let c = repl[i];
        i += 1;
        if c != b'%' {
            out.push(c);
            continue;
        }
        let d = repl.get(i).copied().unwrap_or(0);
        i += 1;
        match d {
            b'%' => out.push(b'%'),
            b'0' => out.extend_from_slice(caps.whole()),
            b'1'..=b'9' => match caps.get((d - b'1') as usize)? {
                Cap::Str(bytes) => out.extend_from_slice(bytes),
                Cap::Pos(pos) => out.extend_from_slice(pos.to_string().as_bytes()),
            },
            _ => return Err("invalid use of '%' in replacement string".to_owned()),
        }
    }
    Ok(out)
}

/// `string.gsub(src, pat, max_n, replace)`.
///
/// `replace` is called for each match and returns the replacement text, or `None` to keep the
/// original match. Returns the new string and the number of substitutions.
pub fn gsub<'a>(
    src: &'a [u8],
    pat: &'a [u8],
    max_n: Option<i64>,
    mut replace: impl FnMut(&Captures<'_, 'a>) -> Result<Option<Vec<u8>>>,
) -> Result<(Vec<u8>, i64)> {
    let max_s = max_n.unwrap_or(src.len() as i64 + 1);
    let anchor = pat.first() == Some(&b'^');
    let pat = if anchor { &pat[1..] } else { pat };
    let mut m = Matcher::new(src, pat);

    let mut out = Vec::with_capacity(src.len());
    let mut n: i64 = 0;
    let mut s = 0;
    let mut last: Option<usize> = None;
    while n < max_s {
        m.reset();
        match m.do_match(s, 0)? {
            Some(e) if Some(e) != last => {
                n += 1;
                let caps = Captures {
                    matcher: &m,
                    start: s,
                    end: e,
                };
                match replace(&caps)? {
                    Some(text) => out.extend_from_slice(&text),
                    None => out.extend_from_slice(&src[s..e]),
                }
                s = e;
                last = Some(e);
            }
            _ => {
                if s < src.len() {
                    out.push(src[s]);
                    s += 1;
                } else {
                    break;
                }
            }
        }
        if anchor {
            break;
        }
    }
    out.extend_from_slice(&src[s..]);
    Ok((out, n))
}
