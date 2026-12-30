//! Markdown structure over source text.
//!
//! pulldown-cmark reports the source range of every piece of text. Whatever
//! lies between those pieces is syntax: `**`, `# `, list markers, link targets.
//! That single rule styles the source. For the formatted view, the marks that can
//! be left out are listed one by one, so nothing is hidden by accident: see
//! [`crate::formatted`].

use crate::buffer::Edit;
use pulldown_cmark::{
    Alignment, BlockQuoteKind, CodeBlockKind, Event, HeadingLevel, LinkType, Options, Parser, Tag,
    TagEnd,
};
use std::collections::HashMap;
use std::ops::Range;

/// A set of styles that apply to the same bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Style(u32);

impl Style {
    pub const PLAIN: Self = Self(0);
    pub const SYNTAX: Self = Self(1);
    pub const HEADING: Self = Self(1 << 1);
    pub const STRONG: Self = Self(1 << 2);
    pub const EMPHASIS: Self = Self(1 << 3);
    pub const STRIKE: Self = Self(1 << 4);
    pub const CODE: Self = Self(1 << 5);
    pub const LINK: Self = Self(1 << 6);
    pub const QUOTE: Self = Self(1 << 7);
    /// With `CODE`: whole lines of it, not a few words inside a sentence.
    pub const BLOCK: Self = Self(1 << 8);
    /// With `HEADING`. Levels 4 to 6 have no mark of their own.
    pub const LEVEL_1: Self = Self(1 << 9);
    pub const LEVEL_2: Self = Self(1 << 10);
    pub const LEVEL_3: Self = Self(1 << 11);
    pub const UNDERLINE: Self = Self(1 << 12);
    pub const HIGHLIGHT: Self = Self(1 << 13);
    /// Small, above the line or below it.
    pub const RAISED: Self = Self(1 << 14);
    pub const LOWERED: Self = Self(1 << 15);
    /// The first row of a table.
    pub const COLUMN: Self = Self(1 << 16);
    /// What is filled in when a note starts from a template.
    pub const FIELD: Self = Self(1 << 17);

    pub fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub style: Style,
}

/// What a pair of marks makes of the words between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Strong,
    Emphasis,
    Strike,
    Code,
    Link,
    // Markdown has these only as HTML.
    Underline,
    Highlight,
    Raised,
    Lowered,
    /// A key to press, or code that can have other styles in it.
    Keys,
}

/// Two marks with words between them. There always are some, or nothing would
/// be left on the page once the marks are hidden.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    pub kind: Kind,
    pub open: Range<usize>,
    pub close: Range<usize>,
    /// Where a link goes. Empty for the others.
    pub address: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Of the pair with this number.
    Open(usize),
    Close(usize),
    /// The backslash before a mark that means nothing.
    Escape,
    /// Part of no pair: a backslash that ends a line, or what is around the
    /// name of a link kept at the foot of the note.
    Alone,
    /// Something else is shown in its place, as one letter would be.
    Sign,
    /// What is between two cells of a table, or beside the outer ones.
    Bar,
}

/// A mark inside a line of words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cut {
    pub range: Range<usize>,
    pub role: Role,
    /// What a sign looks like. A long note has a great many cuts, all of them
    /// moved along at every key, so the few that are signs don't widen the rest.
    sign: Option<Box<(String, Style)>>,
}

impl Cut {
    pub fn new(range: Range<usize>, role: Role) -> Self {
        Self {
            range,
            role,
            sign: None,
        }
    }

    fn sign(range: Range<usize>, show: String, style: Style) -> Self {
        Self::new(range, Role::Sign).showing(show, style)
    }

    /// What a template has filled in, by the name it goes by.
    pub(crate) fn field(range: Range<usize>, name: &str) -> Self {
        Self::sign(range, name.to_owned(), Style::FIELD)
    }

    pub(crate) fn showing(self, show: String, style: Style) -> Self {
        let sign = Some(Box::new((show, style)));
        Self { sign, ..self }
    }

    /// What is on the page in its place, which is mostly nothing.
    pub fn show(&self) -> &str {
        self.sign.as_ref().map_or("", |sign| &sign.0)
    }

    pub fn style(&self) -> Style {
        self.sign.as_ref().map_or(Style::PLAIN, |sign| sign.1)
    }

    /// Whether its two ends are two places on the page. The ends of a hidden
    /// mark are one.
    pub fn is_solid(&self) -> bool {
        matches!(self.role, Role::Sign | Role::Bar)
    }
}

/// A heading with a line of `===` or `---` under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Under {
    /// The heading, from its first word.
    pub heading: Range<usize>,
    pub level: u8,
    /// The line under it, from where that line starts.
    pub line: Range<usize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// What is between two bars of a table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    pub start: usize,
    /// Where its words end.
    pub words: usize,
    /// How far the caret can go on while spaces are typed after them.
    pub room: usize,
}

/// A line of a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub range: Range<usize>,
    pub cells: Vec<Cell>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    /// From its first bar or word to the end of its last line.
    pub range: Range<usize>,
    pub aligns: Vec<Align>,
    /// The line that makes it a table, from where that line starts.
    pub under: Range<usize>,
    /// The first has the names of the columns.
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub range: Range<usize>,
    /// The words for someone who can't see it.
    pub words: String,
    pub address: String,
}

/// A footnote itself, at the foot of a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub range: Range<usize>,
    pub name: String,
    /// Its place among the footnotes, whatever its name.
    pub number: usize,
    /// Where its words start.
    pub words: usize,
}

/// The number in the text that a footnote belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub range: Range<usize>,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

impl BoxKind {
    pub const ALL: [Self; 5] = [
        Self::Note,
        Self::Tip,
        Self::Important,
        Self::Warning,
        Self::Caution,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Note => "Note",
            Self::Tip => "Tip",
            Self::Important => "Important",
            Self::Warning => "Warning",
            Self::Caution => "Caution",
        }
    }
}

/// A quote that starts with `[!NOTE]` or one of its kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteBox {
    pub range: Range<usize>,
    pub kind: BoxKind,
    /// The line that says so, from where that line starts.
    pub line: Range<usize>,
}

/// Somewhere to go: an address in the text without any marks, or that of a link
/// kept at the foot of the note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub range: Range<usize>,
    pub to: String,
}

/// The lines around a block of code. The last is missing if nothing closes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fence {
    pub open: Range<usize>,
    pub close: Option<Range<usize>>,
}

/// An item of a list, from its marker to the end of all that is in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub range: Range<usize>,
    /// 1 for a list that isn't in another.
    pub depth: usize,
    /// The number it has when the list is counted, whatever is written.
    pub number: Option<u64>,
    /// A task, and whether it is done.
    pub task: Option<bool>,
    /// The item it is in.
    pub parent: Option<usize>,
}

/// Styled spans in order, without overlaps. Bytes in no span are plain. And the
/// structure a formatted view needs, each kind of it in the order of the text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Highlights {
    spans: Vec<Span>,
    pub pairs: Vec<Pair>,
    pub cuts: Vec<Cut>,
    pub fences: Vec<Fence>,
    pub items: Vec<Item>,
    pub rules: Vec<Range<usize>>,
    pub unders: Vec<Under>,
    pub tables: Vec<Table>,
    pub pictures: Vec<Picture>,
    pub notes: Vec<Note>,
    pub references: Vec<Reference>,
    pub boxes: Vec<NoteBox>,
    pub addresses: Vec<Address>,
    /// The lines at the foot of the note that say where links go.
    pub definitions: Vec<Range<usize>>,
}

pub fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_GFM
}

/// Finds the styles in a note. They are Markdown's, but for four things that
/// would change the page around someone still typing them:
///
/// - `#` alone is not a heading until there is a space after it.
/// - One or two marks under a line don't make that line a heading. They are how
///   a list starts. Three do.
/// - A block of code that is never closed ends at the first blank line, not at
///   the end of the note.
/// - What some programs write between two lines of `---` is told from words only
///   at the very start of a note. Anywhere else they are two lines.
pub fn highlight(text: &str) -> Highlights {
    let mut painter = Painter {
        found: Highlights::default(),
        position: 0,
        text,
        waiting: None,
    };
    let mut from = front_matter(text);
    painter.push(0..from, Style::CODE.with(Style::BLOCK));
    // Each turn but the first starts after a block that was never closed, of
    // which a note has one or two. The limit keeps a strange one quick.
    for turn in 0..8 {
        match painter.paint(from, turn < 7) {
            Some(rest) => from = rest,
            None => break,
        }
    }
    painter.syntax_until(text.len(), Style::PLAIN);
    painter.found.name_links(text);
    painter.found.number_notes();
    painter.found.cut();
    painter.found
}

/// The length of what other programs keep about a note at its very start,
/// between two lines of `---`. Nothing, unless it looks like that.
pub fn front_matter(text: &str) -> usize {
    let mut lines = text.split_inclusive('\n');
    let first = lines.next().unwrap_or_default();
    if first.trim_end() != "---" {
        return 0;
    }
    let mut at = first.len();
    for (ix, line) in lines.enumerate() {
        let words = line.trim_end();
        if ix > 0 && matches!(words, "---" | "...") {
            return at + words.len();
        }
        let key = words.split(':').next().unwrap_or_default();
        let named = words.contains(':') && !key.is_empty() && !key.contains(' ');
        if words.is_empty() || ix == 0 && !named && !words.starts_with('#') {
            return 0;
        }
        at += line.len();
    }
    0
}

/// `[[Note]]` or `[[Note|other words]]`, as some programs write a link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Bracketed {
    pub range: Range<usize>,
    pub name: Range<usize>,
    pub words: Range<usize>,
}

/// The links in brackets in a run of words. The parser can find them too, but
/// what it says of odd ones is wrong, and it changes how other links are read.
pub(crate) fn bracketed(text: &str, run: Range<usize>) -> Vec<Bracketed> {
    let mut found = Vec::new();
    let mut at = run.start;
    while let Some(open) = text[at..run.end].find("[[") {
        let start = at + open;
        // The last two of several.
        let more = text[start + 2..run.end].bytes().take_while(|b| *b == b'[');
        let start = start + more.count();
        let name = start + 2;
        at = name;
        let rest = &text[name..run.end];
        let Some(end) = rest.find(['[', ']', '\n', '\r']) else {
            continue;
        };
        if !rest[end..].starts_with("]]") {
            continue;
        }
        let end = name + end;
        let escaped = start == run.start && text[..start].ends_with('\\');
        let bar = text[name..end].find('|').map(|bar| name + bar);
        let words = match bar {
            Some(bar) if !text[bar + 1..end].trim().is_empty() => bar + 1..end,
            _ => name..bar.unwrap_or(end),
        };
        let name = name..bar.unwrap_or(end);
        if escaped || text[name.clone()].trim().is_empty() {
            continue;
        }
        at = end + 2;
        found.push(Bracketed {
            range: start..end + 2,
            name,
            words,
        });
    }
    found
}

/// The addresses people write as they are: of the web and of mail.
fn addresses(text: &str) -> Vec<Address> {
    let mut found: Vec<Address> = Vec::new();
    // One letter is found much faster than several.
    let web = text.contains(':') && text.contains("://");
    if !web && !text.contains('@') && !(text.contains('.') && text.contains("www.")) {
        return found;
    }
    let mut at = 0;
    let mut before = ' ';
    while let Some(letter) = text[at..].chars().next() {
        let rest = &text[at..];
        let starts = |start: &str| {
            rest.get(..start.len())
                .is_some_and(|text| text.eq_ignore_ascii_case(start))
        };
        let web = ["https://", "http://", "www."]
            .into_iter()
            .find(|s| starts(s));
        let len = if before.is_alphanumeric() {
            None
        } else if let Some(start) = web {
            web_address(rest)
                .filter(|len| *len > start.len())
                .map(|len| (len, if start == "www." { "https://" } else { "" }))
        } else {
            mail_address(rest).map(|len| (len, "mailto:"))
        };
        if let Some((len, start)) = len {
            found.push(Address {
                range: at..at + len,
                to: format!("{start}{}", &rest[..len]),
            });
            at += len;
            before = 'a';
        } else {
            at += letter.len_utf8();
            before = letter;
        }
    }
    found
}

fn web_address(text: &str) -> Option<usize> {
    let end = text
        .find(|c: char| c.is_whitespace() || c == '<' || c.is_control())
        .unwrap_or(text.len());
    let mut address = &text[..end];
    loop {
        // What ends the sentence isn't part of the address.
        let last = address.chars().next_back()?;
        let count = |c: char| address.matches(c).count();
        let ends = matches!(
            last,
            '?' | '!'
                | '.'
                | ','
                | ':'
                | ';'
                | '*'
                | '_'
                | '~'
                | '\''
                | '"'
                | '\u{2019}'
                | '\u{201d}'
        ) || last == ')' && count(')') > count('(')
            || last == ']' && count(']') > count('[');
        if !ends {
            break;
        }
        address = &address[..address.len() - last.len_utf8()];
    }
    let name = address.split("://").last()?.split('/').next()?;
    let www = !address.contains("://");
    let whole = name.starts_with(|c: char| c.is_alphanumeric() || c == '[');
    (whole && (!www || name.matches('.').count() > 1)).then_some(address.len())
}

fn mail_address(text: &str) -> Option<usize> {
    let name = text
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || b".+_-".contains(b))
        .count();
    if name == 0 || text.as_bytes().get(name) != Some(&b'@') {
        return None;
    }
    let host = &text[name + 1..];
    let len = host
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || b".-".contains(b))
        .count();
    let host = host[..len].trim_end_matches(['.', '-']);
    let dots = host.split('.').count() > 1 && host.split('.').all(|part| !part.is_empty());
    dots.then_some(name + 1 + host.len())
}

/// An HTML tag: its name, and what follows that.
fn tag_name(tag: &str) -> Option<(&str, &str)> {
    let inside = tag.strip_prefix('<')?.strip_suffix('>')?;
    let inside = inside.strip_prefix('/').unwrap_or(inside);
    let len = inside.bytes().take_while(u8::is_ascii_alphanumeric).count();
    (len > 0).then(|| inside.split_at(len))
}

/// What a tag makes of the words in it. None for one that is shown as written.
fn tag_kind(name: &str) -> Option<(Kind, Style)> {
    Some(match name.to_ascii_lowercase().as_str() {
        "b" | "strong" => (Kind::Strong, Style::STRONG),
        "i" | "em" | "cite" => (Kind::Emphasis, Style::EMPHASIS),
        "s" | "del" | "strike" => (Kind::Strike, Style::STRIKE),
        "u" | "ins" => (Kind::Underline, Style::UNDERLINE),
        "mark" => (Kind::Highlight, Style::HIGHLIGHT),
        "sup" => (Kind::Raised, Style::RAISED),
        "sub" => (Kind::Lowered, Style::LOWERED),
        "kbd" | "code" | "samp" => (Kind::Keys, Style::CODE),
        "a" => (Kind::Link, Style::LINK),
        _ => return None,
    })
}

/// Where an `<a>` goes.
fn tag_address(rest: &str) -> Option<String> {
    let at = rest.to_ascii_lowercase().find("href")?;
    let value = rest[at + 4..].trim_start().strip_prefix('=')?.trim_start();
    let quote = value.chars().next()?;
    let address = if matches!(quote, '"' | '\'') {
        value[1..].split(quote).next()?
    } else {
        value.split([' ', '\t', '/']).next()?
    };
    (!address.is_empty()).then(|| address.replace("&amp;", "&"))
}

/// Whether a tag is closed before its paragraph ends.
fn is_closed(name: &str, rest: &str) -> bool {
    // Far enough for any paragraph someone would write, and quick in others.
    let mut far = rest.len().min(8192);
    while !rest.is_char_boundary(far) {
        far -= 1;
    }
    let mut at = 0;
    for line in rest[..far].split_inclusive('\n') {
        if at > 0 && line.trim().is_empty() {
            return false;
        }
        at += line.len();
        let mut line = line;
        while let Some(close) = line.find("</") {
            line = &line[close + 2..];
            if line
                .get(..name.len())
                .is_some_and(|text| text.eq_ignore_ascii_case(name))
                && line[name.len()..].trim_start().starts_with('>')
            {
                return true;
            }
        }
    }
    false
}

/// The cells of a line of a table that starts at `start`.
pub fn cells(row: &str, start: usize) -> Vec<Cell> {
    let mut cells = Vec::new();
    let blank = row.len() - row.trim_start().len();
    let mut from = blank + usize::from(row[blank..].starts_with('|'));
    let mut slash = false;
    let cell = |from: usize, to: usize, closed: bool| {
        let raw = &row[from..to];
        let words = raw.trim_matches([' ', '\t']);
        let first = if words.is_empty() {
            from + raw.len().min(1)
        } else {
            from + raw.len() - raw.trim_start_matches([' ', '\t']).len()
        };
        let end = first + words.len();
        let padded = closed && raw.ends_with([' ', '\t']);
        Cell {
            start: start + first,
            words: start + end,
            room: start + (to - usize::from(padded)).max(end),
        }
    };
    for (at, letter) in row.bytes().enumerate().skip(from) {
        if letter == b'|' && !slash {
            cells.push(cell(from, at, true));
            from = at + 1;
        }
        slash = letter == b'\\' && !slash;
    }
    // What follows the last bar is a cell only if there is something in it.
    if !row[from..].trim().is_empty() || cells.is_empty() {
        cells.push(cell(from, row.len(), false));
    }
    cells
}

/// Where to go on from, if the block of code at `block` runs to the end of the
/// note only because nothing closes it.
fn unclosed(text: &str, block: &Range<usize>) -> Option<usize> {
    if block.end < text.trim_end().len() {
        return None;
    }
    let code = &text[block.clone()];
    let fence = code.trim_start();
    let mark = fence.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let marks = |line: &str| line.len() - line.trim_start_matches(mark).len();
    let long = marks(fence);
    let last = code.trim_end().lines().last()?;
    let last = last.trim_start_matches([' ', '\t', '>']);
    let closed = code.trim().contains('\n') && marks(last) >= long && marks(last) == last.len();
    if closed {
        return None;
    }
    let mut at = block.start;
    for line in code.split_inclusive('\n') {
        at += line.len();
        if line.trim().is_empty() {
            return Some(at);
        }
    }
    None
}

/// Whether a heading is only half typed. See [`highlight`].
fn begun(heading: &str) -> bool {
    let heading = heading.trim_end_matches(['\r', '\n']);
    if heading.starts_with('#') {
        return heading.bytes().all(|b| b == b'#');
    }
    let under = heading.lines().last().unwrap_or_default();
    under.trim_start_matches([' ', '\t', '>']).trim_end().len() < 3
}

/// The lines around the block of code at `block`.
fn fence(text: &str, block: &Range<usize>) -> Fence {
    let code = text[block.clone()].trim_end_matches(['\r', '\n']);
    let line = |from: usize, line: &str| {
        let line = line.trim_end_matches('\r');
        block.start + from..block.start + from + line.len()
    };
    let Some((first, _)) = code.split_once('\n') else {
        return Fence {
            open: line(0, code),
            close: None,
        };
    };
    let last = code.rfind('\n').map_or(0, |at| at + 1);
    let mark = first.chars().next().unwrap_or('`');
    let end = code[last..].trim_matches([' ', '\t', '>', '\r']);
    let closes = end.len() >= 3 && end.chars().all(|c| c == mark);
    Fence {
        open: line(0, first),
        close: closes.then(|| line(last, &code[last..])),
    }
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |end| end + 1)
}

/// Without its line break.
fn line_end(text: &str, at: usize) -> usize {
    let end = text[at..].find('\n').map_or(text.len(), |end| at + end);
    at + text[at..end].trim_end_matches('\r').len()
}

fn line_after(text: &str, at: usize) -> Range<usize> {
    let start = text[at..].find('\n').map_or(text.len(), |end| at + end + 1);
    start..line_end(text, start)
}

struct Painter<'a> {
    found: Highlights,
    position: usize,
    text: &'a str,
    /// Words not painted yet, for the parser hands out an address in pieces.
    waiting: Option<(Range<usize>, Style)>,
}

/// An HTML tag that is open.
struct Open {
    name: String,
    style: Style,
    pair: usize,
    /// How many of Markdown's own styles were open around it.
    depth: usize,
}

impl Painter<'_> {
    /// Paints the styles from `from` on. If `split`, it stops after a block of
    /// code that nothing closes, and says where.
    fn paint(&mut self, from: usize, split: bool) -> Option<usize> {
        let text = self.text;
        let mut styles = vec![Style::PLAIN];
        let mut pairs: Vec<usize> = Vec::new();
        // The next number of each list we are in, and the item.
        let mut lists: Vec<Option<u64>> = Vec::new();
        let mut items: Vec<usize> = Vec::new();
        let mut tags: Vec<Open> = Vec::new();
        // Inside a picture, whose words aren't the note's.
        let mut as_written = 0;
        // Of links and pictures, which can be a little longer than the parser says.
        let mut ends: Vec<usize> = Vec::new();
        let parser = Parser::new_ext(&text[from..], options());
        for (_, definition) in parser.reference_definitions().iter() {
            let span = &definition.span;
            self.found
                .definitions
                .push(from + span.start..from + span.end);
        }
        for (event, range) in parser.into_offset_iter() {
            let mut range = from + range.start..from + range.end;
            if !matches!(event, Event::Text(_)) {
                self.settle();
            }
            let style = *styles.last().unwrap_or(&Style::PLAIN);
            let style = tags.iter().fold(style, |style, tag| style.with(tag.style));
            match event {
                Event::Start(tag) => {
                    self.syntax_until(range.start, style);
                    if let Tag::Link { link_type, .. } | Tag::Image { link_type, .. } = &tag
                        && *link_type == LinkType::Collapsed
                        && text[range.end..].starts_with("[]")
                    {
                        range.end += 2;
                    }
                    if matches!(tag, Tag::Link { .. } | Tag::Image { .. }) {
                        ends.push(range.end);
                    }
                    let bytes = text.as_bytes();
                    let mark = match &tag {
                        Tag::Strong => Some((Kind::Strong, 2)),
                        Tag::Emphasis => Some((Kind::Emphasis, 1)),
                        Tag::Strikethrough => {
                            let two = bytes.get(range.start + 1) == Some(&b'~');
                            Some((Kind::Strike, 1 + usize::from(two)))
                        }
                        Tag::Link { .. } => Some((Kind::Link, 1)),
                        _ => None,
                    };
                    if let Some((kind, len)) = mark.filter(|_| as_written == 0) {
                        pairs.push(self.found.pairs.len());
                        self.found.pairs.push(Pair {
                            kind,
                            open: range.start..range.start + len,
                            close: range.end - len..range.end,
                            address: match &tag {
                                Tag::Link { dest_url, .. } => dest_url.to_string(),
                                _ => String::new(),
                            },
                        });
                    }
                    match &tag {
                        Tag::Image { dest_url, .. } => {
                            if as_written == 0 {
                                self.found.pictures.push(Picture {
                                    range: range.clone(),
                                    words: String::new(),
                                    address: dest_url.to_string(),
                                });
                            }
                            as_written += 1;
                        }
                        Tag::Table(aligns) => {
                            let under = line_after(text, range.start);
                            let align = |align: &Alignment| match align {
                                Alignment::None | Alignment::Left => Align::Left,
                                Alignment::Center => Align::Center,
                                Alignment::Right => Align::Right,
                            };
                            self.found.tables.push(Table {
                                range: range.start
                                    ..range.start + text[range.clone()].trim_end().len(),
                                aligns: aligns.iter().map(align).collect(),
                                under,
                                rows: Vec::new(),
                            });
                        }
                        Tag::TableHead | Tag::TableRow => {
                            let line = line_end(text, range.start);
                            if let Some(table) = self.found.tables.last_mut() {
                                table.rows.push(Row {
                                    range: range.start..line,
                                    cells: cells(&text[range.start..line], range.start),
                                });
                            }
                        }
                        Tag::Heading { level, .. }
                            if !text[range.start..].starts_with('#')
                                && !begun(&text[range.clone()]) =>
                        {
                            let end = range.start
                                + text[range.clone()].trim_end_matches(['\r', '\n']).len();
                            let line = line_start(text, end)..end;
                            self.found.unders.push(Under {
                                heading: range.start..line.start,
                                level: if *level == HeadingLevel::H1 { 1 } else { 2 },
                                line,
                            });
                        }
                        Tag::FootnoteDefinition(name) => {
                            let lead = text[range.clone()].find("]:").map_or(0, |at| at + 2);
                            let rest = &text[range.start + lead..range.end];
                            let blank = rest.len() - rest.trim_start_matches([' ', '\t']).len();
                            self.found.notes.push(Note {
                                range: range.start
                                    ..range.start + text[range.clone()].trim_end().len(),
                                name: name.to_string(),
                                number: 0,
                                words: range.start + lead + blank,
                            });
                        }
                        Tag::BlockQuote(Some(kind)) => {
                            let end = range.start + text[range.clone()].trim_end().len();
                            self.found.boxes.push(NoteBox {
                                range: range.start..end,
                                kind: match kind {
                                    BlockQuoteKind::Note => BoxKind::Note,
                                    BlockQuoteKind::Tip => BoxKind::Tip,
                                    BlockQuoteKind::Important => BoxKind::Important,
                                    BlockQuoteKind::Warning => BoxKind::Warning,
                                    BlockQuoteKind::Caution => BoxKind::Caution,
                                },
                                line: line_start(text, range.start)..line_end(text, range.start),
                            });
                        }
                        Tag::CodeBlock(CodeBlockKind::Fenced(_)) => {
                            self.found.fences.push(fence(text, &range));
                        }
                        Tag::List(first) => lists.push(*first),
                        Tag::Item => {
                            let number = lists.last_mut().and_then(|next| {
                                let number = *next;
                                *next = next.map(|n| n + 1);
                                number
                            });
                            let parent = items.last().copied();
                            items.push(self.found.items.len());
                            // Behind a tab it is said to start before its mark, even at
                            // the end of the line above.
                            let words = text[range.clone()].trim_start();
                            self.found.items.push(Item {
                                range: range.end - words.len()..range.end,
                                depth: lists.len(),
                                number,
                                task: None,
                                parent,
                            });
                        }
                        _ => {}
                    }
                    if split
                        && styles.len() == 1
                        && matches!(tag, Tag::CodeBlock(CodeBlockKind::Fenced(_)))
                        && let Some(rest) = unclosed(text, &range)
                    {
                        let block = style.with(Style::CODE).with(Style::BLOCK);
                        let end = range.start + text[range.start..rest].trim_end().len();
                        let first = text[range.start..end]
                            .find('\n')
                            .unwrap_or(end - range.start);
                        if let Some(fence) = self.found.fences.last_mut() {
                            fence.close = None;
                        }
                        self.syntax_until(range.start + first, block);
                        self.push(range.start + first..end, block);
                        self.position = rest;
                        return Some(rest);
                    }
                    styles.push(match tag {
                        Tag::Heading { .. } if begun(&text[range.clone()]) => style,
                        Tag::Heading { level, .. } => {
                            style.with(Style::HEADING).with(match level {
                                HeadingLevel::H1 => Style::LEVEL_1,
                                HeadingLevel::H2 => Style::LEVEL_2,
                                HeadingLevel::H3 => Style::LEVEL_3,
                                _ => Style::PLAIN,
                            })
                        }
                        Tag::BlockQuote(_) => style.with(Style::QUOTE),
                        Tag::TableHead => style.with(Style::COLUMN),
                        // A remark for whoever reads the file, not the page.
                        Tag::HtmlBlock if text[range.clone()].starts_with("<!--") => {
                            style.with(Style::SYNTAX)
                        }
                        Tag::CodeBlock(_) | Tag::HtmlBlock | Tag::MetadataBlock(_) => {
                            style.with(Style::CODE).with(Style::BLOCK)
                        }
                        Tag::Emphasis => style.with(Style::EMPHASIS),
                        Tag::Strong => style.with(Style::STRONG),
                        Tag::Strikethrough => style.with(Style::STRIKE),
                        Tag::Link { .. } | Tag::Image { .. } => style.with(Style::LINK),
                        _ => style,
                    });
                }
                Event::End(tag) => {
                    if matches!(tag, TagEnd::Link | TagEnd::Image) {
                        range.end = ends.pop().unwrap_or(range.end);
                    }
                    match tag {
                        TagEnd::Link if as_written == 0 => {
                            // From the last of its words. Without any, it is all marks.
                            if let Some(pair) = pairs.pop() {
                                let pair = &mut self.found.pairs[pair];
                                pair.close = self.position.max(range.start)..range.end;
                            }
                        }
                        TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough
                            if as_written == 0 =>
                        {
                            pairs.pop();
                        }
                        TagEnd::Image => as_written -= 1,
                        TagEnd::List(_) => {
                            lists.pop();
                        }
                        TagEnd::Item => {
                            items.pop();
                        }
                        _ => {}
                    }
                    self.syntax_until(range.end, style);
                    styles.pop();
                    tags.retain(|tag| tag.depth <= styles.len());
                }
                Event::Text(words) if as_written > 0 => {
                    if let Some(picture) = self.found.pictures.last_mut() {
                        picture.words += &words;
                    }
                    self.leaf(range, style);
                }
                Event::Text(words) => {
                    let mut letters = words.chars();
                    if let (Some(letter), None) = (letters.next(), letters.next())
                        && range.len() > 2
                        && text[range.clone()].starts_with('&')
                        && !letter.is_control()
                        && !style.has(Style::CODE)
                    {
                        self.settle();
                        self.found
                            .cuts
                            .push(Cut::sign(range.clone(), words.to_string(), style));
                        self.leaf(range, style);
                        continue;
                    }
                    let here = self.here();
                    let before = &text.as_bytes()[here.min(range.start)..range.start];
                    let mark = text.as_bytes()[range.clone()].first();
                    if before.last() == Some(&b'\\')
                        && mark.is_some_and(u8::is_ascii_punctuation)
                        && !style.has(Style::CODE.with(Style::BLOCK))
                    {
                        let slash = range.start - 1..range.start;
                        self.found.cuts.push(Cut::new(slash, Role::Escape));
                    }
                    self.words(range, style);
                }
                Event::Code(_) => {
                    let ticks = text[range.clone()]
                        .bytes()
                        .take_while(|b| *b == b'`')
                        .count();
                    if as_written == 0 {
                        let code = &text[range.start + ticks..range.end - ticks];
                        // The spaces that part code from the marks aren't in it.
                        let apart =
                            code.starts_with(' ') && code.ends_with(' ') && !code.trim().is_empty();
                        let mark = ticks + usize::from(apart);
                        self.found.pairs.push(Pair {
                            kind: Kind::Code,
                            open: range.start..range.start + mark,
                            close: range.end - mark..range.end,
                            address: String::new(),
                        });
                    }
                    let style = style.with(Style::CODE);
                    self.leaf(range.start + ticks..range.end - ticks, style);
                    self.syntax_until(range.end, style);
                }
                Event::InlineHtml(_) => {
                    let tag = &text[range.clone()];
                    let Some((name, rest)) = tag_name(tag) else {
                        // A remark. It isn't for the page.
                        self.leaf(range, style.with(Style::SYNTAX));
                        continue;
                    };
                    if name.eq_ignore_ascii_case("br") && as_written == 0 {
                        let ends = text[range.end..].starts_with(['\n', '\r']);
                        let quiet = style.with(Style::SYNTAX);
                        self.found.cuts.push(if ends {
                            Cut::new(range.clone(), Role::Alone)
                        } else {
                            Cut::sign(range.clone(), "\u{21b5}".into(), quiet)
                        });
                        self.leaf(range, quiet);
                        continue;
                    }
                    if tag.starts_with("</") {
                        let open = tags.iter().rposition(|tag| {
                            tag.name.eq_ignore_ascii_case(name) && tag.depth == styles.len()
                        });
                        if let Some(open) = open {
                            let close = range.clone();
                            self.found.pairs[tags[open].pair].close = close;
                            tags.truncate(open);
                            self.leaf(range, style.with(Style::SYNTAX));
                            continue;
                        }
                    } else if let Some((kind, own)) = tag_kind(name)
                        && as_written == 0
                        && !rest.ends_with('/')
                        && is_closed(name, &text[range.end..])
                        && let Some(address) = match kind {
                            Kind::Link => tag_address(rest),
                            _ => Some(String::new()),
                        }
                    {
                        tags.push(Open {
                            name: name.to_owned(),
                            style: own,
                            pair: self.found.pairs.len(),
                            depth: styles.len(),
                        });
                        self.found.pairs.push(Pair {
                            kind,
                            open: range.clone(),
                            close: range.end..range.end,
                            address,
                        });
                        self.leaf(range, style.with(own).with(Style::SYNTAX));
                        continue;
                    }
                    self.leaf(range, style.with(Style::CODE));
                }
                Event::Html(_) => {
                    let own = if style.has(Style::SYNTAX) {
                        Style::PLAIN
                    } else {
                        Style::CODE
                    };
                    self.leaf(range, style.with(own));
                }
                Event::HardBreak if text[range.clone()].starts_with('\\') => {
                    let slash = range.start..range.start + 1;
                    self.found.cuts.push(Cut::new(slash, Role::Alone));
                }
                Event::FootnoteReference(name) => {
                    self.found.references.push(Reference {
                        range: range.clone(),
                        name: name.to_string(),
                    });
                    self.leaf(range, style.with(Style::LINK).with(Style::RAISED));
                }
                Event::Rule => {
                    let rule = text[range.clone()].trim_end().len();
                    self.found.rules.push(range.start..range.start + rule);
                }
                Event::TaskListMarker(done) => {
                    if let Some(item) = items.last() {
                        self.found.items[*item].task = Some(done);
                    }
                }
                // Breaks, rules and task markers are syntax, which the next leaf
                // or end event paints.
                _ => {}
            }
        }
        self.settle();
        None
    }

    /// How far the text is painted, or about to be.
    fn here(&self) -> usize {
        match &self.waiting {
            Some((range, _)) => range.end,
            None => self.position,
        }
    }

    /// Words, which may go on in the next piece.
    fn words(&mut self, range: Range<usize>, style: Style) {
        if let Some((waiting, same)) = &mut self.waiting
            && waiting.end == range.start
            && *same == style
        {
            waiting.end = range.end;
            return;
        }
        self.settle();
        self.waiting = Some((range, style));
    }

    /// Paints the words that waited, and the addresses in them.
    fn settle(&mut self) {
        let Some((range, style)) = self.waiting.take() else {
            return;
        };
        if style.has(Style::CODE) || style.has(Style::LINK) {
            return self.leaf(range, style);
        }
        let mut at = range.start;
        for link in bracketed(self.text, range.clone()) {
            // This one is a picture, or part of the page of another program.
            if self.text[..link.range.start].ends_with('!') {
                continue;
            }
            self.plain(at..link.range.start, style);
            at = link.range.end;
            self.found.pairs.push(Pair {
                kind: Kind::Link,
                open: link.range.start..link.words.start,
                close: link.words.end..link.range.end,
                address: self.text[link.name].trim().to_owned(),
            });
            let style = style.with(Style::LINK);
            self.syntax_until(link.words.start, style);
            self.leaf(link.words, style);
            self.syntax_until(at, style);
        }
        self.plain(at..range.end, style);
    }

    /// Words with none of those, but maybe with addresses.
    fn plain(&mut self, range: Range<usize>, style: Style) {
        if range.is_empty() {
            return;
        }
        for address in addresses(&self.text[range.clone()]) {
            let place = range.start + address.range.start..range.start + address.range.end;
            if place.start > range.start {
                self.leaf(range.start..place.start, style);
            }
            self.leaf(place.clone(), style.with(Style::LINK));
            self.found.addresses.push(Address {
                range: place,
                to: address.to,
            });
        }
        self.leaf(range, style);
    }

    fn push(&mut self, range: Range<usize>, style: Style) {
        // Events can overlap where the parser expands a tab.
        let range = range.start.max(self.position)..range.end;
        if range.is_empty() {
            return;
        }
        self.position = range.end;
        if style == Style::PLAIN {
            return;
        }
        if let Some(last) = self.found.spans.last_mut()
            && last.range.end == range.start
            && last.style == style
        {
            last.range.end = range.end;
        } else {
            self.found.spans.push(Span { range, style });
        }
    }

    fn leaf(&mut self, range: Range<usize>, style: Style) {
        self.syntax_until(range.start, style);
        self.push(range, style);
    }

    fn syntax_until(&mut self, end: usize, style: Style) {
        if end <= self.position {
            return;
        }
        let gap = &self.text[self.position..end];
        if gap.trim().is_empty() {
            self.position = end;
        } else {
            self.push(self.position..end, style.with(Style::SYNTAX));
        }
    }
}

impl Highlights {
    pub fn spans(&self) -> &[Span] {
        &self.spans
    }

    /// Lists the marks of every pair, in the order of the text.
    fn cut(&mut self) {
        self.pairs
            .retain(|pair| pair.open.end < pair.close.start && pair.close.start < pair.close.end);
        for (ix, pair) in self.pairs.iter().enumerate() {
            for (range, role) in [(&pair.open, Role::Open(ix)), (&pair.close, Role::Close(ix))] {
                self.cuts.push(Cut::new(range.clone(), role));
            }
        }
        for picture in &self.pictures {
            let file = picture.address.rsplit(['/', '\\']).next();
            let words = match picture.words.trim() {
                "" => file.unwrap_or_default(),
                words => words,
            };
            if !words.is_empty() && !words.contains(char::is_control) {
                self.cuts.push(Cut::sign(
                    picture.range.clone(),
                    words.to_owned(),
                    Style::LINK,
                ));
            }
        }
        self.cuts
            .sort_by_key(|cut| (cut.range.start, cut.range.end));
        // A picture that is all of a link's words is inside its marks. Anything
        // else that overlaps would be a mark the parser saw twice.
        let mut end = 0;
        self.cuts.retain(|cut| {
            let apart = cut.range.start >= end;
            end = end.max(cut.range.end);
            apart
        });
    }

    /// The links kept at the foot of the note: their names, and where they go.
    fn name_links(&mut self, text: &str) {
        self.definitions.sort_by_key(|line| line.start);
        self.definitions.dedup();
        for line in &self.definitions {
            let written = &text[line.clone()];
            let Some(end) = written.find("]:").filter(|end| *end > 1) else {
                continue;
            };
            if written.contains('\n') {
                continue;
            }
            let rest = &written[end + 2..];
            let from = end + 2 + rest.len() - rest.trim_start().len();
            let address = written[from..]
                .split_whitespace()
                .next()
                .unwrap_or_default();
            let bare = address.trim_start_matches('<').trim_end_matches('>');
            let start = line.start + from + usize::from(address.starts_with('<'));
            self.cuts
                .push(Cut::new(line.start..line.start + 1, Role::Alone));
            let colon = line.start + end..line.start + end + 2;
            self.cuts.push(Cut::new(colon, Role::Alone));
            if !bare.is_empty() {
                self.addresses.push(Address {
                    range: start..start + bare.len(),
                    to: bare.to_owned(),
                });
            }
        }
        self.addresses.sort_by_key(|address| address.range.start);
    }

    /// Footnotes are counted as they are met in the text.
    fn number_notes(&mut self) {
        let mut names: HashMap<&str, usize> = HashMap::new();
        for reference in &self.references {
            let next = names.len() + 1;
            names.entry(&reference.name).or_insert(next);
        }
        for note in &mut self.notes {
            let next = names.len() + 1;
            note.number = *names.entry(&note.name).or_insert(next);
        }
        for (ix, reference) in self.references.iter().enumerate() {
            let number = names.get(reference.name.as_str()).copied().unwrap_or(1);
            // Or 1 and 2 side by side would read as twelve.
            let next = self.references.get(ix + 1);
            let beside = next.is_some_and(|next| next.range.start == reference.range.end);
            self.cuts.push(Cut::sign(
                reference.range.clone(),
                format!("{number}{}", if beside { "," } else { "" }),
                Style::LINK.with(Style::RAISED),
            ));
        }
    }

    /// The marks that touch `range`, inside a line of words.
    pub fn cuts_in(&self, range: Range<usize>) -> &[Cut] {
        let start = self
            .cuts
            .partition_point(|cut| cut.range.end <= range.start);
        let end = self.cuts.partition_point(|cut| cut.range.start < range.end);
        &self.cuts[start..end.max(start)]
    }

    /// The innermost item that `at` is in.
    pub fn item_at(&self, at: usize) -> Option<usize> {
        let before = self.items.partition_point(|item| item.range.start <= at);
        let mut item = before.checked_sub(1)?;
        while self.items[item].range.end <= at {
            item = self.items[item].parent?;
        }
        Some(item)
    }

    /// The spans that touch `range`.
    pub fn in_range(&self, range: Range<usize>) -> &[Span] {
        let start = self.spans.partition_point(|s| s.range.end <= range.start);
        let end = self.spans.partition_point(|s| s.range.start < range.end);
        &self.spans[start..end.max(start)]
    }

    /// Moves the spans along with an edit, so text keeps roughly the right
    /// style until a background parse replaces them.
    pub fn apply(&mut self, edit: &Edit) {
        let first = self
            .spans
            .partition_point(|s| s.range.end < edit.range.start);
        for span in &mut self.spans[first..] {
            let inside = span.range.start <= edit.range.start && span.range.end >= edit.range.end;
            span.range = if inside && !span.range.is_empty() && span.range.start < edit.range.start
            {
                span.range.start..span.range.end - edit.range.len() + edit.new_len
            } else {
                edit.map(span.range.start)..edit.map(span.range.end)
            };
            if span.range.end < span.range.start {
                span.range.end = span.range.start;
            }
        }
        // What is typed against a mark isn't part of it.
        let shift = |range: &mut Range<usize>| {
            if range.end < edit.range.start {
                return;
            }
            let typed = edit.range.is_empty() && range.start == edit.range.start;
            let start = if typed {
                range.start + edit.new_len
            } else {
                edit.map(range.start)
            };
            *range = start..edit.map(range.end).max(start);
        };
        for pair in &mut self.pairs {
            shift(&mut pair.open);
            shift(&mut pair.close);
        }
        // They are in order, and none is inside another.
        let first = self
            .cuts
            .partition_point(|cut| cut.range.end < edit.range.start);
        for cut in &mut self.cuts[first..] {
            shift(&mut cut.range);
        }
        for fence in &mut self.fences {
            shift(&mut fence.open);
            fence.close.iter_mut().for_each(shift);
        }
        for rule in &mut self.rules {
            shift(rule);
        }
        for under in &mut self.unders {
            shift(&mut under.heading);
            shift(&mut under.line);
        }
        for table in &mut self.tables {
            if table.range.end < edit.range.start {
                continue;
            }
            shift(&mut table.range);
            shift(&mut table.under);
            for row in &mut table.rows {
                shift(&mut row.range);
                for cell in &mut row.cells {
                    let mut words = cell.start..cell.words;
                    let mut room = cell.start..cell.room;
                    // Unlike a mark, a cell takes in what is typed at its start.
                    if edit.range.is_empty() && cell.start == edit.range.start {
                        words.end += edit.new_len;
                        room.end += edit.new_len;
                    } else {
                        shift(&mut words);
                        shift(&mut room);
                    }
                    *cell = Cell {
                        start: words.start,
                        words: words.end,
                        room: room.end.max(words.end),
                    };
                }
            }
        }
        for picture in &mut self.pictures {
            shift(&mut picture.range);
        }
        for note in &mut self.notes {
            shift(&mut note.range);
            note.words = edit.map(note.words);
        }
        for reference in &mut self.references {
            shift(&mut reference.range);
        }
        for quote in &mut self.boxes {
            shift(&mut quote.range);
            shift(&mut quote.line);
        }
        for address in &mut self.addresses {
            shift(&mut address.range);
        }
        for line in &mut self.definitions {
            shift(line);
        }
        for item in &mut self.items {
            shift(&mut item.range);
        }
        let mut position = 0;
        self.spans.retain_mut(|span| {
            span.range.start = span.range.start.max(position);
            position = position.max(span.range.end);
            span.range.start < span.range.end
        });
    }
}

/// Notes with something of everything, whole and in pieces.
#[cfg(test)]
pub(crate) fn any_note() -> impl proptest::prelude::Strategy<Value = String> {
    "([a-c ế]|[a-c ế]|\\*\\*|\\*|`|~~|\\[a\\]\\(b\\)|\\\\|\\\\\\*|\n|\r\n|\n- |\n  - |\n1\\. |\n- \\[ \\] |\n> |\n# |\n```\n|\n\n---\n|\
\n---|\n===\n|  |\\|| \\| |\n\n\\| a \\| b \\|\n\\|---\\|--:\\|\n\\| c \\| |\n\n!\\[a\\]\\(b\\.png\\)\n|!\\[\\]\\(c\\)|&amp;|&copy;|<b>|</b>|<br>|<!-- a -->|\
\\[\\^1\\]|\n\n\\[\\^1\\]: |\\[a\\]\\[\\]|\\[b\\]\\[a\\]|\n\n\\[a\\]: b\n|\n\n> \\[!TIP\\]\n> |https://a\\.b|a@b\\.co|\\[\\[a\\]\\]|\\[\\[b\\|c\\]\\]|\\[\\[){0,24}"
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn styled(text: &str) -> Vec<(&str, Style)> {
        highlight(text)
            .spans
            .into_iter()
            .map(|s| (&text[s.range], s.style))
            .collect()
    }

    #[test]
    fn a_name_in_brackets_is_a_link() {
        let pairs = |text: &str| -> Vec<(String, String)> {
            let pairs = highlight(text).pairs.into_iter();
            let links = pairs.filter(|pair| pair.kind == Kind::Link);
            let words = |pair: &Pair| text[pair.open.end..pair.close.start].to_owned();
            links.map(|pair| (words(&pair), pair.address)).collect()
        };
        let one = |words: &str, to: &str| vec![(words.to_owned(), to.to_owned())];
        assert_eq!(pairs("see [[Oslo]]."), one("Oslo", "Oslo"));
        assert_eq!(
            pairs("[[Trips/Oslo#Food|the trip]]"),
            one("the trip", "Trips/Oslo#Food")
        );
        assert_eq!(pairs("**[[a]]** x"), one("a", "a"));
        assert_eq!(pairs("[[[[a]]"), one("a", "a"));
        assert_eq!(pairs("[[a]](b)"), one("[a]", "b"));
        for text in [
            "`[[a]]`",
            "\\[[a]]",
            "[[a\nb]]",
            "[[ ]]",
            "[[a]",
            "![[a.png]]",
            "[[a",
        ] {
            assert_eq!(pairs(text), [], "{text}");
        }
    }

    #[test]
    fn separates_text_from_syntax() {
        let strong = Style::STRONG;
        let heading = Style::HEADING.with(Style::LEVEL_2);
        assert_eq!(
            styled("a **b** c"),
            [
                ("**", strong.with(Style::SYNTAX)),
                ("b", strong),
                ("**", strong.with(Style::SYNTAX)),
            ]
        );
        assert_eq!(
            styled("## Bút máy"),
            [("## ", heading.with(Style::SYNTAX)), ("Bút máy", heading),]
        );
        assert_eq!(
            styled("[a](http://b)"),
            [
                ("[", Style::LINK.with(Style::SYNTAX)),
                ("a", Style::LINK),
                ("](http://b)", Style::LINK.with(Style::SYNTAX)),
            ]
        );
        assert_eq!(
            styled("``a`b``"),
            [
                ("``", Style::CODE.with(Style::SYNTAX)),
                ("a`b", Style::CODE),
                ("``", Style::CODE.with(Style::SYNTAX)),
            ]
        );
    }

    #[test]
    fn styles_blocks() {
        assert_eq!(styled("- one\n- two").len(), 2);
        assert_eq!(styled("> q")[1], ("q", Style::QUOTE));
        let code = styled("```rust\nlet a;\n```\n");
        assert_eq!(code[1], ("let a;\n", Style::CODE.with(Style::BLOCK)));
        assert!(code[0].1.has(Style::SYNTAX) && code[2].1.has(Style::SYNTAX));
        assert!(styled("---\ntitle: x\n---\n\nhi")[0].1.has(Style::CODE));
        assert_eq!(styled("plain words"), []);
    }

    #[test]
    fn finds_addresses_without_the_words_around_them() {
        let found = |text: &str| -> Vec<(String, String)> {
            let found = highlight(text).addresses;
            let pair = |it: Address| (text[it.range].to_owned(), it.to);
            found.into_iter().map(pair).collect()
        };
        for (text, address, to) in [
            (
                "see https://a.b/c_d_e.",
                "https://a.b/c_d_e",
                "https://a.b/c_d_e",
            ),
            ("(www.a.co/(b))", "www.a.co/(b)", "https://www.a.co/(b)"),
            ("a.b+c@d.co!", "a.b+c@d.co", "mailto:a.b+c@d.co"),
            ("*HTTP://A.b*", "HTTP://A.b", "HTTP://A.b"),
            (
                "http://localhost:3000/ế?x=1&y=2",
                "http://localhost:3000/ế?x=1&y=2",
                "http://localhost:3000/ế?x=1&y=2",
            ),
        ] {
            assert_eq!(found(text), [(address.to_owned(), to.to_owned())]);
        }
        for text in [
            "https://",
            "xhttps://a.b",
            "www.a",
            "a@b",
            "@a",
            "`https://a.b`",
            "[a](https://a.b)",
        ] {
            assert_eq!(found(text), [], "{text}");
        }
    }

    #[test]
    fn only_the_start_of_a_note_is_about_it() {
        let code = |text: &str| styled(text).iter().any(|(_, style)| style.has(Style::CODE));
        assert!(code("---\ntags: [a]\ndate: 1\n---\nhi"));
        for text in [
            "a\n\n---\nb\n\n---\nc",
            "---\nwords\n---\nb",
            "---\n\na: b\n\n---",
            "---\nWe left: at six\n\nand\n\n---\n",
        ] {
            assert!(!code(text), "{text:?}");
        }
        assert_eq!(highlight("a\n\n---\nb\n\n---\nc").rules.len(), 2);
    }

    #[test]
    fn html_is_styled_when_it_is_closed() {
        let pairs = |text: &str| -> Vec<Kind> {
            highlight(text).pairs.iter().map(|pair| pair.kind).collect()
        };
        assert_eq!(
            pairs("<b>a <mark>b</mark></b>"),
            [Kind::Strong, Kind::Highlight]
        );
        assert_eq!(pairs("<b>a\n\nb</b>"), []);
        assert_eq!(pairs("*<b>a*</b>"), [Kind::Emphasis]);
        assert_eq!(pairs("<div>a</div> <span>b</span>"), []);
        assert_eq!(
            highlight("<a href='x?a&amp;b'>c</a>").pairs[0].address,
            "x?a&b"
        );
        // Many of them take no longer.
        highlight(&"<b>a ".repeat(50_000));
    }

    #[test]
    fn half_typed_marks_leave_the_words_around_them_alone() {
        // A list, a rule or a heading, begun under a line of words.
        for text in [
            "words\n-",
            "words\n--",
            "words\n=",
            "#",
            "##",
            "words\n#\nwords",
        ] {
            let heading = |(_, style): &(&str, Style)| style.has(Style::HEADING);
            assert!(!styled(text).iter().any(heading), "{text:?}");
        }
        for text in ["words\n---", "words\n===", "# ", "## a", "#\ta"] {
            let heading = |(_, style): &(&str, Style)| style.has(Style::HEADING);
            assert!(styled(text).iter().any(heading), "{text:?}");
        }
    }

    #[test]
    fn code_never_closed_ends_at_a_blank_line() {
        let block = |text: &str| -> Vec<String> {
            styled(text)
                .into_iter()
                .filter(|(_, style)| style.has(Style::BLOCK))
                .map(|(text, _)| text.to_owned())
                .collect()
        };
        let after = "\n\n## Two\n\nwords *here*\n";
        assert_eq!(block(&format!("one\n\n```{after}")), ["```"]);
        assert_eq!(
            block(&format!("```rust\nlet a;{after}")),
            ["```rust", "\nlet a;"]
        );
        let text = format!("```rust\nlet a;{after}");
        assert!(styled(&text).contains(&("Two", Style::HEADING.with(Style::LEVEL_2))));
        assert!(styled(&text).contains(&("here", Style::EMPHASIS)));
        // Closed, or at the end, it is what Markdown says.
        assert_eq!(block("```\na\n\nb\n```\n").concat(), "```\na\n\nb\n```");
        assert_eq!(block("~~~~\na\n\nb\n~~~~\n\n").len(), 3);
        assert_eq!(block("```\na\nb"), ["```\n", "a\nb"]);
        // Many of them take no longer.
        highlight(&"```\na\n\n~~~~\n\n".repeat(20_000));
    }

    #[test]
    fn nests_styles() {
        let both = Style::STRONG.with(Style::EMPHASIS);
        assert!(styled("**a *b* c**").contains(&("b", both)));
    }

    fn valid(highlights: &Highlights, len: usize) -> bool {
        let mut position = 0;
        let cuts = highlights.cuts.iter().map(|cut| &cut.range);
        let marks = cuts
            .clone()
            .zip(cuts.skip(1))
            .all(|(a, b)| a.end <= b.start);
        marks
            && highlights.cuts.iter().all(|cut| cut.range.end <= len)
            && highlights.spans.iter().all(|s| {
                let ok =
                    s.range.start >= position && s.range.start < s.range.end && s.range.end <= len;
                position = s.range.end;
                ok
            })
    }

    proptest! {
        #[test]
        fn spans_are_ordered_and_on_character_boundaries(text in "[a-zế*_`#>\\[\\]()~|<&;!\\-\t \r\n0-9.\\\\]{0,80}") {
            let highlights = highlight(&text);
            prop_assert!(valid(&highlights, text.len()));
            for span in highlights.spans() {
                prop_assert!(text.is_char_boundary(span.range.start));
                prop_assert!(text.is_char_boundary(span.range.end));
            }
        }

        #[test]
        fn spans_stay_valid_through_an_edit(
            text in any_note(), a in 0usize..60, b in 0usize..60, new_len in 0usize..10,
        ) {
            let mut highlights = highlight(&text);
            prop_assert!(valid(&highlights, text.len()), "{:?}", text);
            let (a, b) = (a.min(text.len()), b.min(text.len()));
            let edit = Edit { range: a.min(b)..a.max(b), new_len };
            highlights.apply(&edit);
            prop_assert!(valid(&highlights, text.len() - edit.range.len() + new_len));
        }
    }
}
