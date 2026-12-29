//! Formatted words from another program, which come as HTML, written as
//! Markdown: headings, lists, quotes, links, tables, code, and styles inside a
//! line. Fonts, colours and sizes are left behind, so that the words look like
//! the note they come into.
//!
//! What other programs write is taken as it is and never trusted: nothing in it
//! is loaded or run, and whatever isn't known is read as plain words.

use crate::format::{is_address, target};
use std::collections::HashMap;
use std::rc::Rc;

/// More than this is left to be pasted as plain words.
const MOST: usize = 8 * 1024 * 1024;
/// How far elements go into each other before they are read as one.
const DEEPEST: usize = 120;

/// The Markdown for it. None if there is no formatting in it, or none that
/// means anything here, and the plain words say it better.
pub fn to_markdown(html: &str) -> Option<String> {
    if html.len() > MOST {
        return None;
    }
    let mut reader = Reader::default();
    let nodes = parse(html, &mut reader.classes);
    let blocks = reader.blocks(&nodes, &Look::default());
    let text = join(&blocks, false);
    (reader.formatted && !reader.program && !text.is_empty()).then_some(text)
}

// Reading HTML.

enum Node {
    Text(String),
    Element(Element),
}

#[derive(Default)]
struct Element {
    name: String,
    attributes: Vec<(String, String)>,
    inside: Vec<Node>,
}

impl Element {
    fn get(&self, name: &str) -> &str {
        let found = self.attributes.iter().find(|(key, _)| key == name);
        found.map_or("", |(_, value)| value)
    }

    fn elements(&self) -> impl Iterator<Item = &Element> {
        self.inside.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
    }

    /// It has words of its own, outside any element in it.
    fn has_words(&self) -> bool {
        let words = |node: &Node| matches!(node, Node::Text(text) if !text.trim().is_empty());
        self.inside.iter().any(words)
    }

    /// Whether one of these is somewhere in it.
    fn holds(&self, names: &[&str]) -> bool {
        self.elements()
            .any(|it| names.contains(&it.name.as_str()) || it.holds(names))
    }

    /// Its words as they are, with their line breaks.
    fn text(&self, out: &mut String) {
        for node in &self.inside {
            match node {
                Node::Text(text) => out.push_str(text),
                Node::Element(element) if element.name == "br" => out.push('\n'),
                Node::Element(element) => {
                    // Some give every line of code an element of its own.
                    if element.name == "div" && !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                    element.text(out);
                }
            }
        }
    }
}

/// The parts of some CSS, in small letters.
fn css(text: &str) -> impl Iterator<Item = (String, String)> + '_ {
    text.split(';').filter_map(|part| {
        let (key, value) = part.split_once(':')?;
        let small = |text: &str| text.trim().to_ascii_lowercase();
        Some((small(key), small(value)))
    })
}

/// What a style sheet says of classes. Only names as programs write them for
/// what is copied: `span.s1` or `.s1`.
fn classes(sheet: &str, out: &mut HashMap<String, String>) {
    for rule in sheet.split('}') {
        let Some((names, style)) = rule.split_once('{') else {
            continue;
        };
        for name in names.split(',') {
            let name = name.trim();
            if name.contains('.') && !name.contains(char::is_whitespace) {
                let kept = out.entry(name.to_ascii_lowercase()).or_default();
                kept.push_str(style.trim());
                kept.push(';');
            }
        }
    }
}

const EMPTY: &str = "br img hr input meta link col wbr area base source track embed param";
/// What isn't read, whatever is in it.
const UNREAD: &str = "style script title template noscript svg math iframe object select \
    textarea button";
const BLOCKS: &str = "p div section article header footer main aside nav figure figcaption \
    address dl dt dd details summary form fieldset center body html caption ul ol li \
    blockquote pre hr table thead tbody tfoot tr td th h1 h2 h3 h4 h5 h6";

fn is_one_of(names: &str, name: &str) -> bool {
    names.split(' ').any(|it| it == name)
}

fn is_block(name: &str) -> bool {
    is_one_of(BLOCKS, name)
}

/// Whether an element ends when another of these begins beside it.
fn ends_before(open: &str, next: &str) -> bool {
    match open {
        "p" => is_block(next),
        "li" => next == "li",
        "dt" | "dd" => matches!(next, "dt" | "dd"),
        "td" | "th" => matches!(next, "td" | "th" | "tr" | "tbody" | "tfoot"),
        "tr" => matches!(next, "tr" | "tbody" | "tfoot"),
        _ => false,
    }
}

fn parse(html: &str, sheet: &mut HashMap<String, String>) -> Vec<Node> {
    let mut open = vec![Element::default()];
    let mut rest = html;
    while !rest.is_empty() {
        let at = rest.find('<').unwrap_or(rest.len());
        if at > 0 {
            put(&mut open, Node::Text(decoded(&rest[..at])));
            rest = &rest[at..];
            continue;
        }
        if let Some(comment) = rest.strip_prefix("<!--") {
            // Word keeps what is for itself in these.
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            rest = rest.find('>').map_or("", |end| &rest[end + 1..]);
        } else if let Some(after) = rest.strip_prefix("</") {
            let end = after.find('>').unwrap_or(after.len());
            let name = after[..end].trim().to_ascii_lowercase();
            // One that was never opened ends nothing.
            if let Some(at) = open
                .iter()
                .rposition(|it| it.name == name)
                .filter(|at| *at > 0)
            {
                close(&mut open, at);
            }
            rest = after.get(end + 1..).unwrap_or("");
        } else if let Some((element, shut, after)) = tag(rest) {
            rest = after;
            while open.len() > 1 && ends_before(&open[open.len() - 1].name, &element.name) {
                let last = open.len() - 1;
                close(&mut open, last);
            }
            if is_one_of(UNREAD, &element.name) && !shut {
                let end = format!("</{}", element.name);
                let end = find_small(rest, &end).unwrap_or(rest.len());
                if element.name == "style" {
                    classes(&rest[..end], sheet);
                }
                rest = &rest[end..];
            } else if shut || is_one_of(EMPTY, &element.name) || open.len() >= DEEPEST {
                put(&mut open, Node::Element(element));
            } else {
                open.push(element);
            }
        } else {
            // A sign that opens nothing.
            put(&mut open, Node::Text("<".into()));
            rest = &rest[1..];
        }
    }
    close(&mut open, 1);
    open.pop().unwrap_or_default().inside
}

/// Finds a text that is in small letters, whatever the letters there are.
fn find_small(text: &str, small: &str) -> Option<usize> {
    let bytes = text.as_bytes().windows(small.len());
    let mut bytes = bytes.enumerate();
    bytes
        .find(|(_, part)| part.eq_ignore_ascii_case(small.as_bytes()))
        .map(|(at, _)| at)
}

fn put(open: &mut [Element], node: Node) {
    if let Some(last) = open.last_mut() {
        last.inside.push(node);
    }
}

/// Ends the element at `at` and those in it.
fn close(open: &mut Vec<Element>, at: usize) {
    while open.len() > at.max(1) {
        if let Some(done) = open.pop() {
            put(open, Node::Element(done));
        }
    }
}

/// The element that a text starts with, whether it is shut already, and what
/// comes after it.
fn tag(text: &str) -> Option<(Element, bool, &str)> {
    let mut rest = text.strip_prefix('<')?;
    if !rest.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let ends = |c: char| c.is_whitespace() || c == '>' || c == '/';
    let end = rest.find(ends).unwrap_or(rest.len());
    let mut element = Element {
        name: rest[..end].to_ascii_lowercase(),
        ..Element::default()
    };
    rest = &rest[end..];
    let mut shut = false;
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            return Some((element, shut, rest));
        }
        if let Some(after) = rest.strip_prefix('>') {
            return Some((element, shut, after));
        }
        if let Some(after) = rest.strip_prefix('/') {
            shut = after.starts_with('>');
            rest = after;
            continue;
        }
        let ends = |c: char| c.is_whitespace() || matches!(c, '>' | '/' | '=');
        let end = rest.find(ends).unwrap_or(rest.len());
        // A stray = has no name before it.
        let end = if end == 0 { 1 } else { end };
        let name = rest[..end].to_ascii_lowercase();
        rest = rest[end..].trim_start();
        let mut value = "";
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            if let Some(quote) = after.chars().next().filter(|c| matches!(c, '"' | '\'')) {
                let inside = &after[1..];
                let end = inside.find(quote).unwrap_or(inside.len());
                value = &inside[..end];
                rest = inside.get(end + 1..).unwrap_or("");
            } else {
                let ends = |c: char| c.is_whitespace() || c == '>';
                let end = after.find(ends).unwrap_or(after.len());
                value = &after[..end];
                rest = &after[end..];
            }
        }
        element.attributes.push((name, decoded(value)));
    }
}

/// Signs written by their name or number, as themselves.
fn decoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.bytes().take(12).position(|byte| byte == b';');
        let sign = end.and_then(|end| Some((end, sign(&rest[1..end])?)));
        match sign {
            Some((end, sign)) => {
                out.push(sign);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    // Signs nobody sees, which programs leave to find their way back.
    out.retain(|c| !matches!(c, '\u{200b}' | '\u{feff}' | '\0' | '\r'));
    out
}

fn sign(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let hex = number.strip_prefix(['x', 'X']);
        let number = match hex {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(number);
    }
    // Browsers write only the first few by name.
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "hellip" => '…',
        "ndash" => '–',
        "mdash" => '—',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "laquo" => '«',
        "raquo" => '»',
        "bull" => '•',
        "middot" => '·',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "deg" => '°',
        "times" => '×',
        "euro" => '€',
        "pound" => '£',
        _ => return None,
    })
}

// Writing Markdown.

/// How many styles there are, a link being the outermost and code the innermost.
const STYLES: usize = 10;
const LINK: usize = 0;
const STRONG: usize = 1;
const EMPHASIS: usize = 2;
const STRIKE: usize = 3;
const UNDERLINE: usize = 4;
const MARKED: usize = 5;
const RAISED: usize = 6;
const LOWERED: usize = 7;
const KEYS: usize = 8;
const CODE: usize = 9;

/// The marks before and after, for those that don't depend on the words.
const MARKS: [(&str, &str); STYLES] = [
    ("", ""),
    ("**", "**"),
    ("*", "*"),
    ("~~", "~~"),
    ("<u>", "</u>"),
    ("<mark>", "</mark>"),
    ("<sup>", "</sup>"),
    ("<sub>", "</sub>"),
    ("<kbd>", "</kbd>"),
    ("", ""),
];

/// How words are to look, as far as Markdown can say it.
#[derive(Clone, Default, PartialEq)]
struct Look {
    styles: [bool; STYLES],
    link: Option<Rc<str>>,
    /// Line breaks in the words are breaks.
    breaks: bool,
}

struct Piece {
    text: String,
    look: Look,
}

#[derive(Clone, Copy, PartialEq)]
enum Sort {
    /// With space around it.
    Paragraph,
    /// A line right after another.
    Line,
    List,
    /// An item that isn't in a list, as Word writes them.
    Item,
    Other,
}

struct Block {
    text: String,
    sort: Sort,
}

/// Puts blocks under each other. In an item, a list stays with what it is of.
fn join(blocks: &[Block], in_item: bool) -> String {
    let mut out = String::new();
    let mut before: Option<Sort> = None;
    let mut parted = false;
    for block in blocks {
        if block.text.is_empty() {
            parted = true;
            continue;
        }
        if let Some(before) = before {
            let near = match (before, block.sort) {
                (Sort::Line, Sort::Line) => !parted,
                (Sort::Item, Sort::Item) => true,
                (_, Sort::List) => in_item,
                _ => false,
            };
            out += if near { "\n" } else { "\n\n" };
        }
        out += &block.text;
        before = Some(block.sort);
        parted = false;
    }
    out
}

/// Puts something before every line that has words, after the first.
fn indented(text: &str, by: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (ix, line) in text.split('\n').enumerate() {
        if ix > 0 {
            out.push('\n');
            if !line.is_empty() {
                out += by;
            }
        }
        out += line;
    }
    out
}

#[derive(Default)]
struct Reader {
    /// There is something plain words can't say.
    formatted: bool,
    /// It is from an editor of code: colours, and no meaning.
    program: bool,
    /// The styles of classes.
    classes: HashMap<String, String>,
}

impl Reader {
    /// The CSS for an element, its own last.
    fn css(&self, element: &Element) -> Vec<(String, String)> {
        let mut found = Vec::new();
        if !self.classes.is_empty() {
            for class in element.get("class").split_whitespace() {
                let class = format!(".{}", class.to_ascii_lowercase());
                for name in [class.clone(), format!("{}{class}", element.name)] {
                    found.extend(self.classes.get(&name).into_iter().flat_map(|it| css(it)));
                }
            }
        }
        found.extend(css(element.get("style")));
        found
    }

    /// Whether the next paragraph comes right under this one.
    fn is_close(&self, element: &Element) -> bool {
        let below = self
            .css(element)
            .into_iter()
            .rev()
            .find_map(|(key, value)| {
                let mut sides = value.split_whitespace();
                match key.as_str() {
                    "margin-bottom" => Some(value),
                    "margin" => match value.split_whitespace().count() {
                        3 | 4 => sides.nth(2).map(str::to_owned),
                        _ => sides.next().map(str::to_owned),
                    },
                    _ => None,
                }
            });
        below.is_some_and(|below| {
            let number = below.trim_end_matches(|c: char| !c.is_ascii_digit());
            number.parse::<f32>() == Ok(0.)
        })
    }

    fn blocks(&mut self, nodes: &[Node], look: &Look) -> Vec<Block> {
        let mut blocks = Vec::new();
        let mut line = Vec::new();
        self.read(nodes, look, &mut line, &mut blocks);
        self.end(&mut line, Sort::Line, &mut blocks);
        blocks
    }

    /// Ends a paragraph.
    fn end(&mut self, line: &mut Vec<Piece>, sort: Sort, blocks: &mut Vec<Block>) {
        if line.is_empty() {
            return;
        }
        let only_space = line.iter().all(|piece| piece.text.trim().is_empty());
        let breaks = line.iter().any(|piece| piece.text == "\n");
        if !only_space || breaks {
            let text = self.lines(line).join("\n");
            blocks.push(Block { text, sort });
        }
        line.clear();
    }

    fn read(
        &mut self,
        nodes: &[Node],
        look: &Look,
        line: &mut Vec<Piece>,
        blocks: &mut Vec<Block>,
    ) {
        for node in nodes {
            let element = match node {
                Node::Text(text) => {
                    for (ix, part) in text.split('\n').enumerate() {
                        let between = if look.breaks { "\n" } else { " " };
                        if ix > 0 {
                            line.push(Piece {
                                text: between.into(),
                                look: look.clone(),
                            });
                        }
                        line.push(Piece {
                            text: part.into(),
                            look: look.clone(),
                        });
                    }
                    continue;
                }
                Node::Element(element) => element,
            };
            let Some(look) = self.look(element, look) else {
                continue;
            };
            let name = element.name.as_str();
            if !is_block(name) {
                match name {
                    "br" => line.push(Piece {
                        text: "\n".into(),
                        look,
                    }),
                    "img" => self.picture(element, look, line),
                    _ => self.read(&element.inside, &look, line, blocks),
                }
                continue;
            }
            // What came before it ends here.
            self.end(line, Sort::Line, blocks);
            if let Some(text) = self.block(element, &look) {
                self.formatted = true;
                blocks.push(text);
            } else {
                self.read(&element.inside, &look, line, blocks);
                let sort = if name == "p" && !self.is_close(element) {
                    Sort::Paragraph
                } else {
                    Sort::Line
                };
                self.end(line, sort, blocks);
            }
        }
    }

    /// How the words in an element look. None if they aren't seen at all.
    fn look(&mut self, element: &Element, outside: &Look) -> Option<Look> {
        let mut look = outside.clone();
        let name = element.name.as_str();
        let style = match name {
            "b" | "strong" => Some(STRONG),
            "i" | "em" | "cite" | "dfn" | "var" => Some(EMPHASIS),
            "s" | "del" | "strike" => Some(STRIKE),
            "u" | "ins" => Some(UNDERLINE),
            "mark" => Some(MARKED),
            "sup" => Some(RAISED),
            "sub" => Some(LOWERED),
            "kbd" => Some(KEYS),
            "code" | "tt" | "samp" => Some(CODE),
            _ => None,
        };
        if let Some(style) = style {
            look.styles[style] = true;
        }
        if name == "a" && is_address(element.get("href")) {
            look.styles[LINK] = true;
            look.link = Some(element.get("href").trim().into());
        }
        let (mut kept, mut even) = (false, false);
        for (key, value) in self.css(element) {
            match key.as_str() {
                "font-weight" => {
                    let number = value.parse::<f32>();
                    look.styles[STRONG] = match number {
                        Ok(number) => number >= 600.,
                        Err(_) => value.starts_with("bold"),
                    };
                }
                "font-style" => {
                    look.styles[EMPHASIS] =
                        value.starts_with("italic") || value.starts_with("oblique");
                }
                "text-decoration" | "text-decoration-line" => {
                    look.styles[STRIKE] |= value.contains("line-through");
                    look.styles[UNDERLINE] |= value.contains("underline");
                }
                "vertical-align" => {
                    look.styles[RAISED] |= value == "super";
                    look.styles[LOWERED] |= value == "sub";
                }
                "white-space" => {
                    kept = value == "pre";
                    look.breaks = value != "normal" && value != "nowrap";
                }
                "font-family" => even = value.contains("monospace"),
                "display" if value == "none" => return None,
                // The dot or number that Word writes out before an item.
                "mso-list" if value == "ignore" => return None,
                _ => {}
            }
        }
        self.program |= kept && even && !matches!(name, "pre" | "code");
        if look.styles[LINK] {
            // Every link is underlined, somewhere.
            look.styles[UNDERLINE] = false;
        }
        Some(look)
    }

    /// Something that is more than a paragraph.
    fn block(&mut self, element: &Element, look: &Look) -> Option<Block> {
        let other = |text| {
            let sort = Sort::Other;
            Some(Block { text, sort })
        };
        match element.name.as_str() {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = usize::from(element.name.as_bytes()[1] - b'0');
                // Headings are bold already.
                let text = self.in_one_line(element, look, &[STRONG]);
                if text.is_empty() {
                    return other(text);
                }
                other(format!("{} {text}", "#".repeat(level)))
            }
            "hr" => other("---".into()),
            "pre" => other(code(element)),
            "blockquote" => {
                let text = join(&self.blocks(&element.inside, look), false);
                let lines = text.split('\n').map(|line| {
                    let gap = if line.is_empty() { "" } else { " " };
                    format!(">{gap}{line}")
                });
                let lines = lines.collect::<Vec<_>>().join("\n");
                other(if text.is_empty() { text } else { lines })
            }
            "ul" | "ol" => Some(Block {
                text: self.list(element, look),
                sort: Sort::List,
            }),
            "table" => self.table(element, look).and_then(other),
            "p" => self.item_of_word(element, look),
            _ => None,
        }
    }

    fn list(&mut self, list: &Element, look: &Look) -> String {
        let mut number = list.get("start").parse::<u32>().unwrap_or(1);
        let mut items: Vec<String> = Vec::new();
        let mut wide = 2;
        for node in &list.inside {
            let element = match node {
                Node::Element(element) => element,
                // Words that belong in an item, and aren't in one.
                Node::Text(text) => {
                    if !text.trim().is_empty() {
                        let blocks = self.blocks(std::slice::from_ref(node), look);
                        items.push(format!("- {}", join(&blocks, true)));
                    }
                    continue;
                }
            };
            if matches!(element.name.as_str(), "ul" | "ol") {
                // Some put a list beside the item it belongs to.
                let gap = " ".repeat(if items.is_empty() { 0 } else { wide });
                let text = self.list(element, look);
                items.push(format!("{gap}{}", indented(&text, &gap)));
                continue;
            }
            let Some(look) = self.look(element, look) else {
                continue;
            };
            let mark = if list.name == "ol" {
                number = number.saturating_add(1);
                format!("{}. ", number - 1)
            } else {
                "- ".to_owned()
            };
            wide = mark.len();
            let blocks = self.blocks(&element.inside, &look);
            let text = join(&blocks, true);
            let task = first_box(element).map_or("", |done| if done { "[x] " } else { "[ ] " });
            items.push(format!(
                "{mark}{task}{}",
                indented(&text, &" ".repeat(wide))
            ));
        }
        items.join("\n")
    }

    /// Word writes the items of a list as paragraphs that say how far in they are.
    fn item_of_word(&mut self, element: &Element, look: &Look) -> Option<Block> {
        let list = self
            .css(element)
            .into_iter()
            .find(|(key, _)| key == "mso-list")?
            .1;
        let level = list.split_once("level")?.1;
        let level = level.trim_start_matches(|c: char| !c.is_ascii_digit());
        let level = level.chars().next()?.to_digit(10)?.max(1) as usize;
        let mut words = String::new();
        element.text(&mut words);
        let words = words.trim_start();
        let digits = words.len() - words.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let numbered = digits > 0 && words[digits..].starts_with(['.', ')']);
        let mark = if numbered {
            format!("{}. ", &words[..digits])
        } else {
            "- ".to_owned()
        };
        let text = self.in_one_line(element, look, &[]);
        Some(Block {
            text: format!("{}{mark}{text}", " ".repeat((level - 1) * 3)),
            sort: Sort::Item,
        })
    }

    /// None if it is only there to put things beside each other.
    fn table(&mut self, table: &Element, look: &Look) -> Option<String> {
        /// Whether everything in it is in a cell.
        fn rows<'a>(element: &'a Element, out: &mut Vec<Vec<&'a Element>>) -> bool {
            let mut whole = !element.has_words();
            for inside in element.elements() {
                match inside.name.as_str() {
                    "tr" => {
                        let is_cell = |it: &&Element| matches!(it.name.as_str(), "td" | "th");
                        whole &= !inside.has_words() && inside.elements().all(|it| is_cell(&it));
                        out.push(inside.elements().filter(is_cell).collect());
                    }
                    "thead" | "tbody" | "tfoot" => whole &= rows(inside, out),
                    "caption" | "col" | "colgroup" => {}
                    _ => whole = false,
                }
            }
            whole
        }
        if table.holds(&["table", "ul", "ol", "pre", "h1", "h2", "h3", "blockquote"]) {
            return None;
        }
        let mut found = Vec::new();
        if !rows(table, &mut found) {
            return None;
        }
        found.retain(|cells| !cells.is_empty());
        let wide = found.iter().map(Vec::len).max().filter(|wide| *wide > 1)?;
        let mut lines = Vec::new();
        for cells in &found {
            let mut line = String::from("|");
            for ix in 0..wide {
                // The first row is bold already.
                let without: &[usize] = if lines.is_empty() { &[STRONG] } else { &[] };
                let text = cells
                    .get(ix)
                    .map(|cell| self.in_one_line(cell, look, without));
                let text = text.unwrap_or_default().replace('|', "\\|");
                line += &format!(" {text} |");
            }
            lines.push(line);
            if lines.len() == 1 {
                lines.push(format!("|{}", " --- |".repeat(wide)));
            }
        }
        let mut text = lines.join("\n");
        if let Some(caption) = table.elements().find(|it| it.name == "caption") {
            let caption = self.in_one_line(caption, look, &[]);
            if !caption.is_empty() {
                text = format!("{caption}\n\n{text}");
            }
        }
        Some(text)
    }

    /// Everything in an element as one line, without some of the styles.
    fn in_one_line(&mut self, element: &Element, look: &Look, without: &[usize]) -> String {
        fn gather(reader: &mut Reader, nodes: &[Node], look: &Look, out: &mut Vec<Piece>) {
            for node in nodes {
                let space = || Piece {
                    text: " ".into(),
                    look: Look::default(),
                };
                match node {
                    Node::Text(text) => out.push(Piece {
                        text: text.clone(),
                        look: look.clone(),
                    }),
                    Node::Element(element) => {
                        let Some(look) = reader.look(element, look) else {
                            continue;
                        };
                        let parted = is_block(&element.name) || element.name == "br";
                        if parted {
                            out.push(space());
                        }
                        gather(reader, &element.inside, &look, out);
                        if parted {
                            out.push(space());
                        }
                    }
                }
            }
        }
        let Some(look) = self.look(element, look) else {
            return String::new();
        };
        let mut line = Vec::new();
        gather(self, &element.inside, &look, &mut line);
        for piece in &mut line {
            piece.text = piece.text.replace('\n', " ");
            for style in without {
                piece.look.styles[*style] = false;
            }
        }
        self.lines(&line).concat()
    }

    /// A picture on the web stays where it is. Only what is said about it comes
    /// along, and where it is, as notanib writes any picture.
    fn picture(&mut self, element: &Element, look: Look, line: &mut Vec<Piece>) {
        let (words, address) = (element.get("alt").trim(), element.get("src").trim());
        if words.is_empty() {
            return;
        }
        let text = words.to_owned();
        if look.link.is_some() || !address.starts_with("http") || !is_address(address) {
            line.push(Piece { text, look });
            return;
        }
        let mut look = Look {
            link: Some(format!("!{address}").into()),
            ..Look::default()
        };
        look.styles[LINK] = true;
        line.push(Piece { text, look });
    }

    /// Writes pieces out, one text for each line, with their spaces in order.
    fn lines(&mut self, pieces: &[Piece]) -> Vec<String> {
        let mut lines: Vec<Vec<Piece>> = vec![Vec::new()];
        let mut space = true;
        for piece in pieces {
            if piece.text == "\n" {
                lines.push(Vec::new());
                space = true;
                continue;
            }
            let mut text = String::new();
            for c in piece.text.chars() {
                if !c.is_whitespace() {
                    text.push(c);
                } else if !space {
                    text.push(' ');
                }
                space = c.is_whitespace();
            }
            let line = lines.last_mut().filter(|_| !text.is_empty());
            let Some(line) = line else { continue };
            match line.last_mut() {
                Some(last) if last.look == piece.look => last.text += &text,
                _ => line.push(Piece {
                    text,
                    look: piece.look.clone(),
                }),
            }
        }
        let written = lines.iter().map(|line| {
            let mut out = String::new();
            self.write(line, LINK, None, &mut out);
            at_start(out.trim())
        });
        let mut written: Vec<String> = written.collect();
        // Breaks at either end part nothing.
        while written.len() > 1 && written.last().is_some_and(String::is_empty) {
            written.pop();
        }
        while written.len() > 1 && written[0].is_empty() {
            written.remove(0);
        }
        written
    }

    /// Styles from the outer to the inner ones, so that no two ever cross.
    fn write(&mut self, pieces: &[Piece], style: usize, after: Option<char>, out: &mut String) {
        if style == STYLES {
            for piece in pieces {
                escape(&piece.text, out);
            }
            return;
        }
        let same = |a: &Piece, b: &Piece| {
            let link = style != LINK || a.look.link == b.look.link;
            a.look.styles[style] == b.look.styles[style] && link
        };
        let mut groups = pieces.chunk_by(same).peekable();
        while let Some(group) = groups.next() {
            let next = groups.peek().and_then(|next| next[0].text.chars().next());
            let next = next.or(after);
            if !group[0].look.styles[style] {
                self.write(group, style + 1, next, out);
                continue;
            }
            let mut inside = String::new();
            if style == CODE {
                group.iter().for_each(|piece| inside += &piece.text);
            } else {
                self.write(group, style + 1, None, &mut inside);
            }
            // Marks go right around the words, and spaces outside them.
            let words = inside.trim();
            if words.is_empty() {
                out.push_str(&inside);
                continue;
            }
            self.formatted = true;
            let start = inside.len() - inside.trim_start().len();
            let (mut front, mut back) = (start, start + words.len());
            if matches!(style, STRONG | EMPHASIS | STRIKE) {
                // Between a letter and a sign, such marks don't open or close.
                let bare = |c: char| {
                    !c.is_alphanumeric()
                        && !c.is_whitespace()
                        && !matches!(c, '*' | '_' | '`' | '~' | '[' | ']' | '<' | '>' | '\\')
                };
                let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
                if back == inside.len() && letter(next) {
                    back = front + inside[front..back].trim_end_matches(bare).len();
                }
                if front == 0 && letter(out.chars().next_back()) {
                    front = back - inside[..back].trim_start_matches(bare).len();
                }
            }
            out.push_str(&inside[..front]);
            let words = &inside[front..back];
            match style {
                _ if words.is_empty() => {}
                LINK => {
                    let address = group[0].look.link.as_deref().unwrap_or_default();
                    let picture = address.strip_prefix('!');
                    let words = words.replace('[', "\\[").replace(']', "\\]");
                    let words = words.replace("\\\\[", "\\[").replace("\\\\]", "\\]");
                    let sign = if picture.is_some() { "!" } else { "" };
                    let address = target(picture.unwrap_or(address));
                    out.push_str(&format!("{sign}[{words}]({address})"));
                }
                CODE => out.push_str(&in_ticks(words)),
                _ => {
                    out.push_str(MARKS[style].0);
                    out.push_str(words);
                    out.push_str(MARKS[style].1);
                }
            }
            out.push_str(&inside[back..]);
        }
    }
}

/// Whether an item starts with a box to tick, and whether it is ticked.
fn first_box(item: &Element) -> Option<bool> {
    let boxed = |it: &Element| it.name == "input" && it.get("type") == "checkbox";
    let ticked = |it: &Element| it.attributes.iter().any(|(name, _)| name == "checked");
    item.elements().find_map(|element| {
        if boxed(element) {
            Some(ticked(element))
        } else if matches!(element.name.as_str(), "ul" | "ol") {
            None
        } else {
            element.elements().find(|it| boxed(it)).map(ticked)
        }
    })
}

/// The longest row of backticks in a text.
fn ticks(text: &str) -> usize {
    let rows = text.split(|c| c != '`').map(str::len);
    rows.max().unwrap_or(0)
}

fn in_ticks(words: &str) -> String {
    let mark = "`".repeat(ticks(words) + 1);
    let beside = words.starts_with('`') || words.ends_with('`');
    let gap = if beside { " " } else { "" };
    format!("{mark}{gap}{words}{gap}{mark}")
}

fn code(element: &Element) -> String {
    let mut text = String::new();
    element.text(&mut text);
    let text = text.replace('\u{a0}', " ");
    let text = text.strip_prefix('\n').unwrap_or(&text).trim_end();
    let inner = element.elements().find(|it| it.name == "code");
    let classes = [Some(element), inner].into_iter().flatten();
    let language = classes
        .flat_map(|it| it.get("class").split_whitespace())
        .find_map(|class| {
            let after = class.strip_prefix("language-");
            after.or_else(|| class.strip_prefix("lang-"))
        });
    let language =
        language.filter(|it| it.chars().all(|c| c.is_alphanumeric() || "+-#".contains(c)));
    let fence = "`".repeat((ticks(text) + 1).max(3));
    format!("{fence}{}\n{text}\n{fence}", language.unwrap_or(""))
}

/// Words that only look like Markdown get a backslash, and no others do.
fn escape(text: &str, out: &mut String) {
    let mut before = out.chars().next_back();
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        let next = rest.peek().copied();
        let blank = |c: Option<char>| c.is_none_or(char::is_whitespace);
        let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        let means = match c {
            '`' => true,
            '*' => !(blank(before) && blank(next)),
            '_' => !(blank(before) && blank(next)) && !(letter(before) && letter(next)),
            '~' => next == Some('~') || before == Some('~'),
            '<' => next.is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?')),
            '\\' => next.is_some_and(|c| c.is_ascii_punctuation()),
            // What would be a link or a footnote.
            ']' => matches!(next, Some('(' | '[' | ':')),
            '[' => next == Some('^'),
            '&' => {
                let name: String = rest.clone().take(12).take_while(|c| *c != ';').collect();
                let ends = rest.clone().nth(name.chars().count()) == Some(';');
                ends && !name.is_empty()
                    && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '#')
            }
            _ => false,
        };
        if means {
            out.push('\\');
        }
        out.push(c);
        before = Some(c);
    }
}

/// The same for signs that mean something only where a line starts.
fn at_start(line: &str) -> String {
    let mark = |end: usize| line[end..].is_empty() || line[end..].starts_with(' ');
    let hashes = line.len() - line.trim_start_matches('#').len();
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let row = |c: char| line.len() > 1 && line.chars().all(|other| other == c || other == ' ');
    let at = if (1..=6).contains(&hashes) && mark(hashes)
        || line.starts_with('>')
        || line.starts_with(['-', '+', '*']) && mark(1)
        || row('-')
        || row('=')
        || line.starts_with('|')
    {
        0
    } else if (1..=9).contains(&digits)
        && line[digits..].starts_with(['.', ')'])
        && mark(digits + 1)
    {
        digits
    } else {
        return line.to_owned();
    };
    format!("{}\\{}", &line[..at], &line[at..])
}

#[cfg(test)]
#[path = "html_tests.rs"]
mod tests;
