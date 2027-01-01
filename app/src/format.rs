//! The text of a message: bold, italic, struck out, monospace, code, lists,
//! quotes, links, and messages that are only emoji.

use std::cell::Cell;
use std::rc::Rc;

use glass_kit::prelude::*;
use glass_kit::rust_glass::text::{RichSpan, TextLayout};

/// A link in [`Rich::text`]: the bytes it covers, and where it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// Byte range of the link in [`Rich::text`].
    pub start: usize,
    /// End of the range.
    pub end: usize,
    /// `http://`, `https://` or `mailto:`, and nothing else.
    pub address: String,
}

/// How a part of the text is set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Attrs {
    bold: bool,
    italic: bool,
    mono: bool,
}

/// A message ready to be laid out. The marks like `*` are gone from `text`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rich {
    pub text: String,
    /// Only emoji, three at most: they are drawn large.
    pub big: bool,
    /// Bold, italic and monospace parts, in order, not overlapping.
    spans: Vec<RichSpan>,
    /// Where the links are, and where they go.
    links: Vec<Link>,
    /// Struck out parts, drawn with a line through them.
    strikes: Vec<(usize, usize)>,
    /// Parts with a plate behind them, in the monospace font.
    codes: Vec<(usize, usize)>,
    /// Lines of a quote: where the line starts, where its text starts, and
    /// where it ends.
    quotes: Vec<(usize, usize, usize)>,
    /// How large it was the last time, and for which size, width and scale of
    /// the screen: a long chat is measured anew with every message that comes.
    known: Cell<Option<([u32; 3], Vec2)>>,
}

impl Rich {
    pub fn new(raw: &str) -> Self {
        Self::naming(raw, &[])
    }

    /// The parts that name somebody, such as "@Maya", stand out.
    pub fn naming(raw: &str, names: &[String]) -> Self {
        let atoms = atoms(raw);
        let pairs = paired_marks(raw, &atoms);
        let mut marks: Vec<usize> = Vec::with_capacity(pairs.len() * 2);
        for &(_, open, close) in &pairs {
            marks.push(open);
            marks.push(close);
        }
        marks.sort_unstable();

        // The text without its marks, and where every byte of the raw text
        // went.
        let mut b = Build { out: String::with_capacity(raw.len()), map: Vec::with_capacity(16) };
        let mut parts: Vec<(usize, usize, Attrs)> = Vec::new();
        let mut links: Vec<Link> = Vec::new();
        let mut codes: Vec<(usize, usize)> = Vec::new();
        let mut quote_starts: Vec<usize> = Vec::new();
        let mut gone = 0;
        for atom in &atoms {
            match &atom.kind {
                // Nothing is parsed inside code.
                Kind::Code { block, close } => {
                    let open = if *block { 3 } else { 1 };
                    let content = (atom.start + open).min(*close);
                    let close = (*close).clamp(content, atom.end);
                    // The marks of a block often stand in lines of their own.
                    let inner = &raw[content..close];
                    let (content, close) = if *block {
                        (content + (inner.len() - inner.trim_start_matches('\n').len()), close - (inner.len() - inner.trim_end_matches('\n').len()))
                    } else {
                        (content, close)
                    };
                    b.skip(atom.start, content);
                    let start = b.out.len();
                    b.copy(raw, content, close);
                    let end = b.out.len();
                    b.skip(close, atom.end);
                    if end > start {
                        codes.push((start, end));
                        parts.push((start, end, Attrs { mono: true, ..Attrs::default() }));
                    }
                }
                // Nor inside a link.
                Kind::Link { address } => {
                    let start = b.out.len();
                    b.copy(raw, atom.start, atom.end);
                    let end = b.out.len();
                    if end > start {
                        links.push(Link { start, end, address: address.clone() });
                    }
                }
                Kind::Text => {
                    let mut run = atom.start;
                    let mut j = atom.start;
                    while j < atom.end {
                        let Some(c) = raw[j..].chars().next() else { break };
                        let len = c.len_utf8();
                        // A mark at the start of a line, like a bullet.
                        if j == 0 || raw.as_bytes()[j - 1] == b'\n' {
                            let (kind, plen) = prefix_at(raw, j);
                            if plen > 0 && j + plen <= atom.end {
                                b.copy(raw, run, j);
                                b.skip(j, j + plen);
                                match kind {
                                    Prefix::Bullet => b.push("•  "),
                                    Prefix::Quote => {
                                        b.push("  ");
                                        quote_starts.push(b.out.len());
                                    }
                                    Prefix::None => {}
                                }
                                j += plen;
                                run = j;
                                continue;
                            }
                        }
                        // A mark that counts is not part of the text.
                        while gone < marks.len() && marks[gone] < j {
                            gone += 1;
                        }
                        if gone < marks.len() && marks[gone] == j {
                            b.copy(raw, run, j);
                            b.skip(j, j + len);
                            j += len;
                            run = j;
                            gone += 1;
                            continue;
                        }
                        j += len;
                    }
                    b.copy(raw, run, atom.end);
                }
            }
        }

        // What every pair of marks does, in bytes of the text that is left.
        let length = b.out.len();
        let mut strikes: Vec<(usize, usize)> = Vec::new();
        for &(kind, open, close) in &pairs {
            let start = out_of(&b.map, open + 1).min(length);
            let end = out_of(&b.map, close).min(length);
            if end <= start {
                continue;
            }
            match kind {
                b'*' => parts.push((start, end, Attrs { bold: true, ..Attrs::default() })),
                b'_' => parts.push((start, end, Attrs { italic: true, ..Attrs::default() })),
                _ => strikes.push((start, end)),
            }
        }
        for name in names.iter().filter(|n| !n.is_empty()) {
            let what = format!("@{name}");
            parts.extend(b.out.match_indices(&what).map(|(at, w)| (at, at + w.len(), Attrs { bold: true, ..Attrs::default() })));
        }
        let spans = flatten(length, &parts);

        // A line of a quote runs from its text to the end of that line.
        let mut quotes = Vec::with_capacity(quote_starts.len());
        for start in quote_starts {
            let start = start.min(length);
            let end = b.out[start..].find('\n').map_or(length, |k| start + k);
            let line = b.out[..start].rfind('\n').map_or(0, |k| k + 1);
            quotes.push((line, start, end));
        }
        let big = only_emoji(&b.out);
        Self { text: b.out, big, spans, links, strikes, codes, quotes, known: Cell::default() }
    }

    /// The links, in order.
    pub fn links(&self) -> &[Link] {
        &self.links
    }

    /// How large [`Rich::layout`] makes it.
    pub fn measure(&self, ui: &mut Ui, size: f32, width: f32) -> Vec2 {
        let key = [size.to_bits(), width.to_bits(), ui.ctx.pixels_per_point.to_bits()];
        if let Some((k, known)) = self.known.get() && k == key {
            return known;
        }
        let is = self.layout(ui, size, width).size;
        self.known.set(Some((key, is)));
        is
    }

    /// Lays it out `size` points large, broken at `width`.
    pub fn layout(&self, ui: &mut Ui, size: f32, width: f32) -> Rc<TextLayout> {
        let size = if self.big { size * 2.4 } else { size };
        let style = TextStyle::new(size).wrap(width);
        ui.ctx.text.layout_rich(&self.text, &self.spans, &style)
    }

    /// Draws it. Returns the address of a link that was clicked.
    pub fn draw(
        &self,
        ui: &mut Ui,
        id: Id,
        at: Vec2,
        layout: &Rc<TextLayout>,
        ink: Color,
        live: bool,
    ) -> Option<String> {
        // What the mouse is on, and what it pressed. Only noted here; the app
        // acts on it after the frame.
        let mut under: Vec<usize> = Vec::new();
        let mut clicked = None;
        if live {
            for (n, link) in self.links.iter().enumerate() {
                for (line, r) in layout.selection(link.start, link.end).into_iter().enumerate() {
                    let res = ui.interact(id.with((n, line)), r.translate(at), Sense::Click);
                    if res.hovered {
                        ui.ctx.cursor = Cursor::Pointer;
                        if !under.contains(&n) {
                            under.push(n);
                        }
                    }
                    if res.clicked && clicked.is_none() {
                        clicked = Some(link.address.clone());
                    }
                }
            }
        }
        let thin = (layout.font_size * 0.085).max(1.0);
        // A soft plate behind code, and the line at the left of a quote.
        let mut p = ui.painter();
        for &(start, end) in &self.codes {
            for r in layout.selection(start, end) {
                p.fill(r.expand2(vec2(2.5, 1.5)).translate(at), 3.0, ink.fade(0.10));
            }
        }
        for &(_, start, end) in &self.quotes {
            let Some(r) = layout.selection(start, end).into_iter().next() else { continue };
            let x = at.x + r.min.x - layout.font_size * 0.34;
            let bar = Rect { min: vec2(x, at.y + r.min.y + 1.0), max: vec2(x + thin * 1.7, at.y + r.max.y - 1.0) };
            if bar.is_positive() {
                p.fill(bar, Corner::Capsule, ink.fade(0.42));
            }
        }
        // The text. Lines of a quote are a little dimmer, so they are drawn
        // first and the rest is drawn over them.
        let old = ui.clip;
        if self.quotes.is_empty() {
            ui.painter().text(at, layout, ink);
        } else {
            ui.painter().text(at, layout, ink.fade(0.60));
            for band in self.plain_bands(layout) {
                ui.clip = old.intersect(band.translate(at));
                ui.painter().text(at, layout, ink);
            }
            ui.clip = old;
        }
        // A line through what is struck out, and under every link.
        let mut p = ui.painter();
        for &(start, end) in &self.strikes {
            for r in layout.selection(start, end) {
                let y = at.y + r.center().y;
                p.line(vec2(at.x + r.min.x, y), vec2(at.x + r.max.x, y), thin, ink.fade(0.85));
            }
        }
        for (n, link) in self.links.iter().enumerate() {
            let bright = under.contains(&n);
            let color = if bright { ink.fade(0.95) } else { ink.fade(0.55) };
            let width = if bright { thin * 1.4 } else { thin };
            for r in layout.selection(link.start, link.end) {
                let y = at.y + r.max.y - 2.0;
                p.line(vec2(at.x + r.min.x, y), vec2(at.x + r.max.x, y), width, color);
            }
        }
        clicked
    }

    /// The parts of the text that are not a quote, from top to bottom.
    fn plain_bands(&self, layout: &TextLayout) -> Vec<Rect> {
        let text = &self.text;
        let mut starts = vec![0usize];
        for (i, c) in text.char_indices() {
            if c == '\n' {
                starts.push(i + 1);
            }
        }
        let mut out = Vec::new();
        let mut run: Option<usize> = None;
        for (k, &start) in starts.iter().enumerate() {
            let quote = self.quotes.iter().any(|q| q.0 == start);
            let last = k + 1 == starts.len();
            if !quote && run.is_none() {
                run = Some(start);
            }
            if (quote || last) && let Some(from) = run.take() {
                let to = if last && !quote { text.len() } else { start };
                let mut band = Rect::NOTHING;
                for r in layout.selection(from, to) {
                    band = band.union(r);
                }
                if band.is_positive() {
                    out.push(band);
                }
            }
        }
        out
    }
}

// ----- the text without its marks -----

/// Where the text is being built: what is left, and where every byte of the
/// raw text went.
#[derive(Default)]
struct Build {
    out: String,
    /// `(byte in the raw text, byte in the text)` in order.
    map: Vec<(usize, usize)>,
}

impl Build {
    fn copy(&mut self, raw: &str, from: usize, to: usize) {
        if to <= from {
            return;
        }
        self.map.push((from, self.out.len()));
        self.out.push_str(&raw[from..to]);
        self.map.push((to, self.out.len()));
    }
    fn skip(&mut self, from: usize, to: usize) {
        if to <= from {
            return;
        }
        let at = self.out.len();
        self.map.push((from, at));
        self.map.push((to, at));
    }
    fn push(&mut self, text: &str) {
        self.out.push_str(text);
    }
}

/// Where the byte `raw` of the raw text went.
fn out_of(map: &[(usize, usize)], raw: usize) -> usize {
    let (mut low, mut high) = (0, map.len());
    while low < high {
        let mid = (low + high) / 2;
        if map[mid].0 <= raw { low = mid + 1 } else { high = mid }
    }
    if low == 0 { 0 } else { map[low - 1].1 }
}

/// One list of spans out of ranges that lie inside each other.
fn flatten(length: usize, parts: &[(usize, usize, Attrs)]) -> Vec<RichSpan> {
    let mut edges: Vec<usize> = vec![0, length];
    for p in parts {
        edges.push(p.0.min(length));
        edges.push(p.1.min(length));
    }
    edges.sort_unstable();
    edges.dedup();
    let mut out: Vec<RichSpan> = Vec::new();
    for w in edges.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a >= b {
            continue;
        }
        let mut at = Attrs::default();
        for p in parts {
            if p.0 <= a && p.1 >= b {
                at.bold |= p.2.bold;
                at.italic |= p.2.italic;
                at.mono |= p.2.mono;
            }
        }
        if !(at.bold || at.italic || at.mono) {
            continue;
        }
        let same = out.last().is_some_and(|last: &RichSpan| {
            last.end == a && last.bold == at.bold && last.italic == at.italic && last.mono == at.mono
        });
        match out.last_mut() {
            Some(last) if same => last.end = b,
            _ => out.push(RichSpan { start: a, end: b, bold: at.bold, italic: at.italic, mono: at.mono }),
        }
    }
    out
}

// ----- what starts where -----

/// A part of the raw text: plain text, code or a link. They do not overlap and
/// together they cover all of it.
#[derive(Clone, Debug)]
struct Atom {
    start: usize,
    end: usize,
    kind: Kind,
}

#[derive(Clone, Debug)]
enum Kind {
    /// Marks are parsed in it.
    Text,
    /// Between three backticks, or one.
    Code { block: bool, close: usize },
    Link { address: String },
}

fn atoms(raw: &str) -> Vec<Atom> {
    let mut out: Vec<Atom> = Vec::new();
    let mut plain = 0;
    let mut i = 0;
    while i < raw.len() {
        let Some(c) = raw[i..].chars().next() else { break };
        let len = c.len_utf8();
        if c == '`' && let Some((open, close, block)) = code_span(raw, i) {
            push_text(&mut out, plain, open);
            let after = close + if block { 3 } else { 1 };
            out.push(Atom { start: open, end: after, kind: Kind::Code { block, close } });
            i = after;
            plain = i;
            continue;
        }
        if c.is_ascii_alphanumeric() && let Some((end, address)) = link_at(raw, i) {
            push_text(&mut out, plain, i);
            out.push(Atom { start: i, end, kind: Kind::Link { address } });
            i = end;
            plain = i;
            continue;
        }
        i += len;
    }
    push_text(&mut out, plain, raw.len());
    out
}

fn push_text(out: &mut Vec<Atom>, start: usize, end: usize) {
    if end > start {
        out.push(Atom { start, end, kind: Kind::Text });
    }
}

/// Where a piece of code opens and closes, and whether it is a block.
fn code_span(raw: &str, i: usize) -> Option<(usize, usize, bool)> {
    if raw[i..].starts_with("```") {
        let after = i + 3;
        let close = after + raw[after..].find("```")?;
        // Nothing inside would only be marks left over.
        if raw[after..close].chars().any(|c| !c.is_whitespace()) {
            return Some((i, close, true));
        }
        return None;
    }
    // One line, hugging its text.
    let after = i + 1;
    let rest = &raw[after..];
    let k = rest.find(['`', '\n'])?;
    if rest.as_bytes()[k] != b'`' {
        return None;
    }
    let close = after + k;
    let inner = &raw[after..close];
    let (Some(first), Some(last)) = (inner.chars().next(), inner.chars().next_back()) else {
        return None;
    };
    if first.is_whitespace() || last.is_whitespace() {
        return None;
    }
    Some((i, close, false))
}

/// The mark at the start of a line.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Prefix {
    None,
    /// `- ` or `* `, shown as a bullet.
    Bullet,
    /// `> `, shown beside a thin line.
    Quote,
}

/// The mark at `line` and how long it is.
fn prefix_at(raw: &str, line: usize) -> (Prefix, usize) {
    let rest = &raw[line..];
    if rest.starts_with("- ") || rest.starts_with("* ") {
        return (Prefix::Bullet, 2);
    }
    if rest.starts_with("> ") {
        return (Prefix::Quote, 2);
    }
    if rest == ">" || rest.starts_with(">\n") {
        return (Prefix::Quote, 1);
    }
    // A numbered list, like `1. `, stays as it is.
    (Prefix::None, 0)
}

/// The marks that count: `(mark, where it opens, where it closes)`, in order.
fn paired_marks(raw: &str, atoms: &[Atom]) -> Vec<(u8, usize, usize)> {
    let mut out: Vec<(u8, usize, usize)> = Vec::new();
    if atoms.is_empty() {
        return out;
    }
    // What is open now: mark, where, and on which line.
    let mut open: Vec<(u8, usize, usize)> = Vec::new();
    let mut prev: Option<char> = None;
    let mut line = 0usize;
    let mut a = 0usize;
    for (i, c) in raw.char_indices() {
        while a + 1 < atoms.len() && atoms[a].end <= i {
            a += 1;
        }
        let quiet = i >= atoms[a].start
            && i < atoms[a].end
            && matches!(atoms[a].kind, Kind::Code { .. } | Kind::Link { .. });
        if c == '\n' {
            line += 1;
            prev = Some(c);
            continue;
        }
        if !quiet && matches!(c, '*' | '_' | '~') {
            let next = raw[i + c.len_utf8()..].chars().next();
            // A mark counts only with the right character on both sides.
            let opens = prev.is_none_or(|p| p.is_whitespace() || !p.is_alphanumeric())
                && next.is_some_and(|n| !n.is_whitespace());
            let closes = next.is_none_or(|n| n.is_whitespace() || !n.is_alphanumeric())
                && prev.is_some_and(|p| !p.is_whitespace());
            if closes && let Some(k) = close_at(raw, &open, c, i, line) {
                let (kind, at, _) = open[k];
                open.truncate(k);
                out.push((kind, at, i));
                prev = Some(c);
                continue;
            }
            if opens {
                open.push((c as u8, i, line));
            }
        }
        prev = Some(c);
    }
    out
}

/// The open mark that `c` at `at` closes, if there is one. There must be
/// something between them that is not a mark itself.
fn close_at(raw: &str, open: &[(u8, usize, usize)], c: char, at: usize, line: usize) -> Option<usize> {
    let c = c as u8;
    (0..open.len()).rev().find(|&k| {
        let (kind, from, on) = open[k];
        kind == c
            && on == line
            && raw[from + 1..at].chars().any(|x| !x.is_whitespace() && !matches!(x, '*' | '_' | '~' | '`'))
    })
}

// ----- links -----

const ENDINGS: [&str; 15] =
    ["com", "org", "net", "io", "de", "uk", "in", "co", "app", "dev", "me", "info", "eu", "edu", "gov"];

/// The link that starts at `i`, as its end and where it goes.
fn link_at(raw: &str, i: usize) -> Option<(usize, String)> {
    // Only at the start of a word: `xexample.com` is not a link.
    if let Some(p) = raw[..i].chars().next_back()
        && (p.is_alphanumeric() || matches!(p, '.' | '-' | '_' | '@' | '/' | ':' | '+'))
    {
        return None;
    }
    let rest = &raw[i..];
    let scheme = if starts_with_ci(rest, "https://") {
        Some(8)
    } else if starts_with_ci(rest, "http://") {
        Some(7)
    } else {
        None
    };
    if let Some(n) = scheme {
        let name = if n == 8 { "https://" } else { "http://" };
        let body = &rest[n..url_end(rest, n)];
        if !body.is_empty() {
            return Some((i + n + body.len(), format!("{name}{body}")));
        }
        return None;
    }
    if starts_with_ci(rest, "mailto:") {
        let body = &rest[7..url_end(rest, 7)];
        if is_mail(body) {
            return Some((i + 7 + body.len(), format!("mailto:{body}")));
        }
        return None;
    }
    let end = url_end(rest, 0);
    let body = &rest[..end];
    if body.contains('@') && is_mail(body) {
        return Some((i + end, format!("mailto:{body}")));
    }
    if starts_with_ci(body, "www.") && is_domain(&body[4..]) {
        return Some((i + end, format!("https://{body}")));
    }
    let host = body.split(['/', '?', '#']).next().unwrap_or("");
    if is_domain(host) {
        return Some((i + end, format!("https://{body}")));
    }
    None
}

fn starts_with_ci(s: &str, start: &str) -> bool {
    s.len() >= start.len() && s.as_bytes()[..start.len()].eq_ignore_ascii_case(start.as_bytes())
}

/// A name with a domain after it, like `ada@example.com`.
fn is_mail(body: &str) -> bool {
    let Some(at) = body.find('@') else { return false };
    let (local, host) = (&body[..at], &body[at + 1..]);
    let ok = |c: char| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | '+' | '%');
    !local.is_empty() && local.chars().all(ok) && is_domain(host)
}

/// A domain with a common ending, like `example.com`.
fn is_domain(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    let ok = |l: &str| !l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || c == '-');
    if !labels.iter().all(|l| ok(l)) {
        return false;
    }
    let end = labels.last().copied().unwrap_or("").to_ascii_lowercase();
    ENDINGS.contains(&end.as_str())
}

/// Characters that can be in a link.
fn url_char(c: char) -> bool {
    !c.is_whitespace()
        && !c.is_control()
        && !matches!(c, '<' | '>' | '"' | '\'' | '`' | '|' | '\\' | '^' | '{' | '}' | '[' | ']' | '*')
}

/// Where the link that starts at `from` ends. Punctuation at the end and a `)`
/// without its `(` are not part of it.
fn url_end(s: &str, from: usize) -> usize {
    let mut end = from;
    for (o, c) in s[from..].char_indices() {
        if !url_char(c) {
            break;
        }
        end = from + o + c.len_utf8();
    }
    loop {
        let Some(c) = s[..end].chars().next_back() else { break };
        let pairs = |open: char, close: char| count(s, end, close) <= count(s, end, open);
        let keep = match c {
            ')' => pairs('(', ')'),
            ']' => count(s, end, '[') >= count(s, end, ']'),
            '}' => count(s, end, '{') >= count(s, end, '}'),
            ',' | '.' | '!' | '?' | ';' | ':' | '\'' | '"' | '_' | '~' | '<' | '>' => false,
            _ => true,
        };
        if keep {
            break;
        }
        end -= c.len_utf8();
    }
    end
}

fn count(s: &str, end: usize, ch: char) -> usize {
    s[..end].chars().filter(|&c| c == ch).count()
}

// ----- emoji only -----

/// Whether the text is nothing but one to three emoji.
fn only_emoji(text: &str) -> bool {
    let c: Vec<char> = text.chars().collect();
    let mut many = 0;
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        // A digit, `#` or `*` with a keycap mark on it is one emoji.
        if matches!(ch, '0'..='9' | '#' | '*') {
            let mut j = i + 1;
            if c.get(j) == Some(&'\u{FE0F}') {
                j += 1;
            }
            if c.get(j) != Some(&'\u{20E3}') {
                return false;
            }
            many += 1;
            i = j + 1;
            continue;
        }
        if !emoji_base(ch) {
            return false;
        }
        many += 1;
        i += 1;
        // Two letters of a region are one flag.
        if region(ch) && c.get(i).copied().is_some_and(region) {
            i += 1;
        }
        // Skin tones, joiners and what they join belong to the same emoji.
        loop {
            match c.get(i).copied() {
                Some('\u{FE0F}') | Some('\u{FE0E}') => i += 1,
                Some(x) if (0x1F3FB..=0x1F3FF).contains(&(x as u32)) => i += 1,
                Some(x) if (0xE0020..=0xE007F).contains(&(x as u32)) => i += 1,
                Some('\u{200D}') => match c.get(i + 1).copied() {
                    Some(x) if emoji_base(x) => i += 2,
                    _ => return false,
                },
                _ => break,
            }
        }
    }
    (1..=3).contains(&many)
}

fn emoji_base(c: char) -> bool {
    matches!(c as u32,
        0x00A9 | 0x00AE | 0x203C | 0x2049 | 0x2122 | 0x2139 | 0x3030 | 0x303D | 0x3297 | 0x3299
        | 0x2190..=0x21FF | 0x2300..=0x23FF | 0x25A0..=0x27BF | 0x2900..=0x2BFF
        | 0x1F000..=0x1FAFF
    )
}

fn region(c: char) -> bool {
    (0x1F1E6..=0x1F1FF).contains(&(c as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(raw: &str) -> String {
        Rich::new(raw).text
    }

    /// Every range of a `Rich` lies between two characters of its text.
    fn check(r: &Rich) {
        let n = r.text.len();
        let edge = |i: usize| i <= n && r.text.is_char_boundary(i);
        for s in &r.spans {
            assert!(s.start < s.end && edge(s.start) && edge(s.end), "{s:?} in {:?}", r.text);
        }
        for w in r.spans.windows(2) {
            assert!(w[0].end <= w[1].start, "{:?} in {:?}", w, r.text);
        }
        for l in &r.links {
            assert!(l.start < l.end && edge(l.start) && edge(l.end), "{l:?} in {:?}", r.text);
            assert!(
                l.address.starts_with("http://")
                    || l.address.starts_with("https://")
                    || l.address.starts_with("mailto:"),
                "{}",
                l.address
            );
        }
        for &(a, b) in r.strikes.iter().chain(r.codes.iter()) {
            assert!(a < b && edge(a) && edge(b), "{a}..{b} in {:?}", r.text);
        }
        for &(line, a, b) in &r.quotes {
            assert!(line <= a && a <= b && edge(line) && edge(a) && edge(b), "{line},{a},{b}");
        }
    }

    #[test]
    fn marks_that_count() {
        assert_eq!(text("*bold*"), "bold");
        assert_eq!(text("_italic_"), "italic");
        assert_eq!(text("~gone~"), "gone");
        let r = Rich::new("*bold*");
        assert_eq!(r.spans.len(), 1);
        assert!(r.spans[0].bold && !r.spans[0].italic);
        assert_eq!(Rich::new("~gone~").strikes.len(), 1);
        assert_eq!(text("(*bold*)"), "(bold)");
        assert_eq!(text("said: *bold*"), "said: bold");
    }

    #[test]
    fn marks_that_do_not_count() {
        for s in ["2 * 3 * 4", "snake_case_name", "~100", "a*b", "*x *", "a_b", "100~", "*a *", "a * b"] {
            assert_eq!(text(s), s);
        }
        // `* ` at the start of a line is a list, not a mark.
        assert_eq!(text("* x*"), "•  x*");
    }

    #[test]
    fn nesting() {
        let r = Rich::new("*a _b_ c*");
        assert_eq!(r.text, "a b c");
        assert!(r.spans.iter().any(|s| s.bold && !s.italic));
        assert!(r.spans.iter().any(|s| s.bold && s.italic));
        assert!(r.spans.iter().all(|s| s.bold));
        // Crossing marks are dropped instead of braided.
        let r = Rich::new("*a _b* c_");
        assert_eq!(r.text, "a _b c_");
        check(&r);
    }

    #[test]
    fn code_stops_the_marks() {
        let r = Rich::new("`*x*`");
        assert_eq!(r.text, "*x*");
        assert!(r.spans.iter().all(|s| s.mono && !s.bold));
        let r = Rich::new("```\nlet *x* = 1;\nlet y = 2;\n```");
        assert_eq!(r.text, "let *x* = 1;\nlet y = 2;");
        assert_eq!(r.codes.len(), 1);
        assert!(r.strikes.is_empty());
        // The three backticks may stand on the same line.
        assert_eq!(text("```a `b` c```"), "a `b` c");
    }

    #[test]
    fn lists_and_quotes() {
        assert_eq!(text("- one\n* two"), "•  one\n•  two");
        assert_eq!(text("1. one\n2. two"), "1. one\n2. two");
        let r = Rich::new("> a quote");
        assert_eq!(r.text, "  a quote");
        assert_eq!(r.quotes, vec![(0, 2, 9)]);
        let r = Rich::new("a\n> b\nc");
        assert_eq!(r.text, "a\n  b\nc");
        assert_eq!(r.quotes.len(), 1);
        assert_eq!(r.quotes[0].0, 2);
        // A list and a quote are not marks.
        assert_eq!(text("- *one*"), "•  one");
        assert_eq!(text("> *one*"), "  one");
    }

    #[test]
    fn links() {
        let r = Rich::new("see https://example.com/a?b=1.");
        assert_eq!(r.text, "see https://example.com/a?b=1.");
        assert_eq!(r.links[0].address, "https://example.com/a?b=1");
        assert_eq!(r.links[0].start, 4);
        for (raw, address) in [
            ("www.example.com", "https://www.example.com"),
            ("example.org/path", "https://example.org/path"),
            ("HTTP://EXAMPLE.COM", "http://EXAMPLE.COM"),
            ("write to ada@example.com!", "mailto:ada@example.com"),
            ("(see example.de)", "https://example.de"),
            ("https://example.com/a_(b)", "https://example.com/a_(b)"),
            ("mailto:ada@example.com", "mailto:ada@example.com"),
            ("x.net,", "https://x.net"),
        ] {
            let r = Rich::new(raw);
            assert_eq!(r.links.len(), 1, "{raw}");
            assert_eq!(r.links[0].address, address, "{raw}");
            check(&r);
        }
        // Wrong counts do not make a link.
        for raw in ["example", "1.5", "e.g. that", "a:example.com", "http://", "a@b", "w.example"] {
            let r = Rich::new(raw);
            assert!(r.links.is_empty(), "{raw}");
        }
        // A `)` without its `(` is not part of the link.
        let r = Rich::new("(example.com)");
        assert_eq!(r.links[0].address, "https://example.com");
        assert_eq!(r.text, "(example.com)");
    }

    #[test]
    fn marks_inside_a_link_are_left_alone() {
        let r = Rich::new("*example.com/a_b*");
        assert_eq!(r.text, "example.com/a_b");
        assert_eq!(r.links[0].address, "https://example.com/a_b");
        assert!(r.spans.iter().any(|s| s.bold));
        let r = Rich::new("_see example.com_");
        assert_eq!(r.text, "see example.com");
        assert!(r.spans.iter().any(|s| s.italic));
    }

    #[test]
    fn other_scripts() {
        assert_eq!(text("*Grüße* für dich"), "Grüße für dich");
        assert_eq!(text("~गया~"), "गया");
        assert_eq!(text("_شكراً_"), "شكراً");
        assert_eq!(text("नमस्ते_नाम"), "नमस्ते_नाम");
        assert_eq!(text("*こんにちは*"), "こんにちは");
        let r = Rich::new("*Grüße*");
        assert_eq!(r.text, "Grüße");
        assert_eq!(r.spans.len(), 1);
        assert_eq!(r.spans[0].end, "Grüße".len());
        check(&r);
    }

    #[test]
    fn emoji_beside_marks() {
        let r = Rich::new("😀 *hi* 😀");
        assert_eq!(r.text, "😀 hi 😀");
        assert!(!r.big);
        assert_eq!(r.spans.len(), 1);
        for one in ["😀", "👨‍👩‍👧", "🇩🇪", "👍🏽", "1️⃣", "😀😀😀", "😀 😀"] {
            assert!(Rich::new(one).big, "{one}");
        }
        for many in ["😀😀😀😀", "hi 😀", "", "*x*", "😀😀😀😀😀​"] {
            assert!(!Rich::new(many).big, "{many}");
        }
    }

    #[test]
    fn nothing_at_all() {
        for s in ["", "***", "``````", "___", "~~~", "> ", "- ", "\n"] {
            let r = Rich::new(s);
            let _ = r.text.clone();
            check(&r);
        }
        assert_eq!(text(""), "");
        assert_eq!(text("***"), "***");
        assert_eq!(text("``````"), "``````");
        assert!(!Rich::new("").big);
    }

    #[test]
    fn ten_thousand_characters() {
        let mut s = String::new();
        while s.len() < 10_000 {
            s.push_str("*bold* and https://example.com/abcdef and `code` <> ");
        }
        let r = Rich::new(&s);
        assert!(r.text.len() < s.len());
        assert!(!r.links.is_empty());
        check(&r);
    }

    fn random(seed: &mut u64) -> u32 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        (*seed >> 33) as u32
    }

    #[test]
    fn nothing_panics_on_odd_text() {
        let set: Vec<char> = "*_~`>-. /aé😀\n".chars().collect();
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        for _ in 0..4000 {
            let len = (random(&mut seed) % 40) as usize;
            let mut s = String::new();
            for _ in 0..len {
                s.push(set[(random(&mut seed) as usize) % set.len()]);
            }
            let r = Rich::new(&s);
            check(&r);
            // Drawing asks for these, and they must not be out of the text.
            for l in &r.links {
                assert!(l.end <= r.text.len());
            }
        }
    }
}
