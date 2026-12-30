//! Links from one note to another.
//!
//! What notanib writes is Markdown's own link, with an address that counts from
//! the note it is in, so any other program can follow it. It also understands
//! the `[[Note]]` that some programs write, and leaves it in that form.

use crate::markdown::{bracketed, front_matter, options};
use crate::store::{is_note, title, with_slashes};
use pulldown_cmark::{Event, LinkType, Parser, Tag, TagEnd};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::ops::Range;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// `[words](address)`, a picture, or a line at the foot of the note that
    /// says where links go.
    Markdown,
    /// `[[Note]]`
    Brackets,
}

/// Something in a note that goes to another file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// All of it.
    pub range: Range<usize>,
    pub form: Form,
    /// Where it goes, without what stands for a letter and without the heading.
    pub to: String,
    /// The part of the text that says so, if it can be written anew.
    pub written: Option<Range<usize>>,
    /// It only says where links go, and isn't one itself.
    pub is_definition: bool,
}

/// The links in a note that go to files beside it, in order. Those to the web,
/// and to places in the same note, are left out.
pub fn links(text: &str) -> Vec<Link> {
    if !text.contains("](") && !text.contains("]:") && !text.contains("[[") {
        return Vec::new();
    }
    let from = front_matter(text);
    let body = &text[from..];
    let parser = Parser::new_ext(body, options());
    let mut found = Vec::new();
    for (_, definition) in parser.reference_definitions().iter() {
        let span = definition.span.clone();
        let written = body[span.clone()]
            .find("]:")
            .and_then(|at| destination(body, span.start + at + 2, &definition.dest));
        found.extend(link(span, Form::Markdown, &definition.dest, written, true));
    }
    // The links it is inside of, and where the words of each have ended so far.
    let mut open: Vec<(Range<usize>, LinkType, String, usize)> = Vec::new();
    // Words that belong together, for the parser hands them out in pieces.
    let mut run = 0..0;
    let mut in_code = false;
    let in_brackets = |run: &Range<usize>, found: &mut Vec<Link>| {
        let all = bracketed(body, run.clone()).into_iter();
        found.extend(all.filter_map(|it| {
            let to = &body[it.name.clone()];
            link(it.range, Form::Brackets, to, Some(it.name), false)
        }));
    };
    for (event, range) in parser.into_offset_iter() {
        match &event {
            Event::Text(_) if open.is_empty() && !in_code => {
                if range.start == run.end {
                    run.end = range.end;
                } else {
                    in_brackets(&run, &mut found);
                    run = range.clone();
                }
            }
            Event::Start(Tag::CodeBlock(_)) => in_code = true,
            Event::End(TagEnd::CodeBlock) => in_code = false,
            _ => {}
        }
        match event {
            Event::Start(
                Tag::Link {
                    link_type,
                    dest_url,
                    ..
                }
                | Tag::Image {
                    link_type,
                    dest_url,
                    ..
                },
            ) => {
                let words = range.start + 1;
                open.push((range, link_type, dest_url.to_string(), words));
            }
            Event::End(TagEnd::Link | TagEnd::Image) => {
                let Some((range, kind, to, words)) = open.pop() else {
                    continue;
                };
                let (form, written) = match kind {
                    LinkType::Inline => {
                        let after = body[words..range.end].find("](");
                        let at = after.map(|at| words + at + 2);
                        let written = at.and_then(|at| destination(body, at, &to));
                        (Form::Markdown, written)
                    }
                    LinkType::Autolink | LinkType::Email => continue,
                    _ => (Form::Markdown, None),
                };
                if let Some(over) = open.last_mut() {
                    over.3 = over.3.max(range.end);
                }
                found.extend(link(range, form, &to, written, false));
            }
            _ => {
                if let Some(over) = open.last_mut() {
                    over.3 = over.3.max(range.end);
                }
            }
        }
    }
    in_brackets(&run, &mut found);
    found.sort_by_key(|link| (link.range.start, link.range.end));
    for link in &mut found {
        link.range = link.range.start + from..link.range.end + from;
        if let Some(written) = &mut link.written {
            *written = written.start + from..written.end + from;
        }
    }
    found
}

/// Where the address itself is written, from the bracket before it. Nothing,
/// unless what is written there is surely what the parser read.
fn destination(text: &str, at: usize, to: &str) -> Option<Range<usize>> {
    let rest = &text[at..];
    let start = at + rest.len() - rest.trim_start().len();
    let rest = &text[start..];
    let bracket = rest.starts_with('<');
    let start = start + usize::from(bracket);
    let rest = &text[start..];
    let mut depth = 0usize;
    let mut escaped = false;
    let end = rest.find(|c: char| {
        if std::mem::take(&mut escaped) {
            return false;
        }
        match c {
            '\\' => escaped = true,
            '>' if bracket => return true,
            '(' if !bracket => depth += 1,
            ')' if !bracket => {
                if depth == 0 {
                    return true;
                }
                depth -= 1;
            }
            _ => return !bracket && c.is_whitespace(),
        }
        false
    });
    let end = start + end.unwrap_or(rest.len());
    let mut read = String::new();
    let mut letters = text[start..end].chars().peekable();
    while let Some(c) = letters.next() {
        let escaped = c == '\\' && letters.peek().is_some_and(char::is_ascii_punctuation);
        read.push(if escaped {
            letters.next().unwrap_or(c)
        } else {
            c
        });
    }
    (read == to).then_some(start..end)
}

fn link(
    range: Range<usize>,
    form: Form,
    to: &str,
    written: Option<Range<usize>>,
    is_definition: bool,
) -> Option<Link> {
    // The heading in the note, which stays as it is wherever the note goes.
    let end = to.find('#').unwrap_or(to.len());
    let path = &to[..end];
    let written = written.map(|it| it.start..it.end - (to.len() - end).min(it.len()));
    let to = match form {
        Form::Markdown => {
            if path.is_empty() || path.starts_with("//") || has_scheme(path) {
                return None;
            }
            decoded(path)?
        }
        Form::Brackets => path.trim().to_owned(),
    };
    (!to.is_empty()).then_some(Link {
        range,
        form,
        to,
        written,
        is_definition,
    })
}

/// `https:`, `mailto:` and the like.
fn has_scheme(address: &str) -> bool {
    let Some((scheme, _)) = address.split_once(':') else {
        return false;
    };
    scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

/// `%20` and the like, as the letters they stand for.
fn decoded(address: &str) -> Option<String> {
    let bytes = address.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let digits = bytes.get(at + 1..at + 3).filter(|_| bytes[at] == b'%');
        let code = digits
            .and_then(|it| std::str::from_utf8(it).ok())
            .filter(|it| it.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|it| u8::from_str_radix(it, 16).ok());
        match code {
            Some(code) => {
                out.push(code);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8(out).ok().filter(|it| !it.contains('\0'))
}

/// How a note in `folder` writes where a file is. Letters of any language stay
/// readable, and what would end the address or mean something in it is coded.
pub fn address(folder: &Path, file: &Path) -> String {
    let mut from = folder.components().peekable();
    let mut to = file.components().peekable();
    // On Windows each disk is a tree of its own, with no way from one to the
    // other. Then only the whole address will do, as other programs write it.
    let whole = match (from.peek(), to.peek()) {
        (from, Some(there @ Component::Prefix(_))) if from != Some(there) => {
            let there = with_slashes(file);
            let there = there.trim_start_matches("//?/");
            Some(match there.strip_prefix("//") {
                Some(shared) => format!("file://{shared}"),
                None => format!("file:///{there}"),
            })
        }
        _ => None,
    };
    while from.peek().is_some() && from.peek() == to.peek() {
        from.next();
        to.next();
    }
    let up = from.map(|_| "..".to_owned());
    let down = to.map(|part| part.as_os_str().to_string_lossy().into_owned());
    let path = up.chain(down).collect::<Vec<_>>().join("/");
    let path = whole.as_ref().unwrap_or(&path);
    let mut out = String::with_capacity(path.len());
    for c in path.chars() {
        let means_something = matches!(
            c,
            '%' | '#'
                | '?'
                | '('
                | ')'
                | '<'
                | '>'
                | '\\'
                | '&'
                | '*'
                | '_'
                | '`'
                | '['
                | ']'
                | '|'
                | '~'
                | '"'
        );
        // An underline inside a name is common, and harmless in an address.
        if c != '_' && means_something || c.is_whitespace() || c.is_control() {
            for byte in c.encode_utf8(&mut [0; 4]).bytes() {
                out += &format!("%{byte:02X}");
            }
        } else {
            out.push(c);
        }
    }
    if whole.is_none() && has_scheme(&out) {
        // "Plan: B.md" would be read as a program to open.
        out.insert_str(0, "./");
    }
    out
}

/// A path without `.` and `..` in it, by its letters alone.
fn tidy(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

/// Letters that would mean something in the words of a link.
fn escaped(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    for c in words.chars() {
        if matches!(
            c,
            '\\' | '[' | ']' | '*' | '_' | '`' | '<' | '~' | '&' | '|' | '='
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A link from the note `from` to another, as Markdown.
pub fn link_to(from: &Path, note: &Path, words: &str) -> String {
    link_around(from, note, &escaped(words))
}

/// The same around words that are Markdown already.
pub fn link_around(from: &Path, note: &Path, words: &str) -> String {
    let folder = from.parent().unwrap_or(Path::new(""));
    format!("[{words}]({})", address(folder, note))
}

/// Where a link leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Goes {
    Note(PathBuf),
    /// To a note that isn't there: what it is called, and where it would be, if
    /// that is a place in the notes.
    Gone {
        name: String,
        path: Option<PathBuf>,
    },
    /// To the web, to another kind of file, or nowhere.
    Elsewhere,
}

/// The notes there are, by what links call them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Names {
    /// The folders that notes are kept in. None is inside another.
    roots: Vec<PathBuf>,
    /// Capitals don't count, as they don't on most disks.
    paths: HashMap<String, PathBuf>,
    /// Those that differ from one in `paths` only in capitals. Hardly any disk
    /// has them.
    twins: Vec<PathBuf>,
    titles: HashMap<String, Vec<PathBuf>>,
}

fn key(path: &Path) -> String {
    with_slashes(path).to_lowercase()
}

impl Names {
    pub fn new<'a>(roots: &[impl AsRef<Path>], notes: impl IntoIterator<Item = &'a Path>) -> Self {
        let mut names = Self {
            roots: roots.iter().map(|it| it.as_ref().to_owned()).collect(),
            ..Self::default()
        };
        for note in notes {
            names.enter(note);
            let title = title(note).to_lowercase();
            names.titles.entry(title).or_default().push(note.to_owned());
        }
        for same in names.titles.values_mut() {
            // The one nearest the top comes first.
            same.sort_by_key(|path| (path.components().count(), path.clone()));
        }
        names
    }

    /// False if it was known.
    fn enter(&mut self, note: &Path) -> bool {
        match self.paths.entry(key(note)) {
            Entry::Vacant(place) => {
                place.insert(note.to_owned());
                true
            }
            Entry::Occupied(there) => {
                let new = there.get() != note && !self.twins.iter().any(|it| it == note);
                if new {
                    self.twins.push(note.to_owned());
                }
                new
            }
        }
    }

    /// By its own name first, and then by one with other capitals.
    fn known(&self, path: &Path) -> Option<&PathBuf> {
        let twin = self.twins.iter().find(|it| *it == path);
        twin.or_else(|| self.paths.get(&key(path)))
    }

    /// The folder of notes that a note is in.
    fn root(&self, note: &Path) -> &Path {
        let mut roots = self.roots.iter();
        let inside = roots.find(|root| note.starts_with(root));
        let root = inside.or(self.roots.first());
        root.map_or(Path::new(""), PathBuf::as_path)
    }

    /// Of several, the first in the same folder of notes, or else in any.
    fn nearest<'a>(
        &self,
        from: &Path,
        mut all: impl Iterator<Item = &'a PathBuf>,
    ) -> Option<&'a PathBuf> {
        let root = self.root(from);
        let first = all.next()?;
        if first.starts_with(root) {
            return Some(first);
        }
        Some(all.find(|it| it.starts_with(root)).unwrap_or(first))
    }

    /// The same with one more.
    #[must_use]
    pub fn with(&self, note: &Path) -> Self {
        let mut names = self.clone();
        if names.enter(note) {
            let same = names.titles.entry(title(note).to_lowercase());
            let same = same.or_default();
            same.push(note.to_owned());
            same.sort_by_key(|path| (path.components().count(), path.clone()));
        }
        names
    }

    /// The same once a note is at another place.
    #[must_use]
    pub fn moved(&self, from: &Path, to: &Path) -> Self {
        let mut names = self.clone();
        if let Some(twin) = names.twins.iter().position(|it| it == from) {
            names.twins.remove(twin);
        } else {
            let key = key(from);
            names.paths.remove(&key);
            let twin = names.twins.iter().position(|it| self::key(it) == key);
            if let Some(twin) = twin {
                names.paths.insert(key, names.twins.remove(twin));
            }
        }
        if let Some(same) = names.titles.get_mut(&title(from).to_lowercase()) {
            same.retain(|path| path != from);
        }
        names.titles.retain(|_, same| !same.is_empty());
        names.with(to)
    }

    fn at(&self, path: &Path) -> Option<&PathBuf> {
        let path = tidy(path);
        let found = self.known(&path);
        found.or_else(|| {
            if is_note(&path) {
                return None;
            }
            // Some programs leave the ending out.
            ["md", "markdown", "txt"].iter().find_map(|ending| {
                let whole = format!("{}.{ending}", path.to_string_lossy());
                self.known(Path::new(&whole))
            })
        })
    }

    /// The same, for a link whose address counts from the note it is in.
    fn beside(&self, from: &Path, link: &Link) -> Option<&Path> {
        if link.form == Form::Brackets || link.to.starts_with('/') {
            return None;
        }
        let folder = from.parent().unwrap_or(self.root(from));
        self.at(&folder.join(&link.to)).map(PathBuf::as_path)
    }

    /// The note that a link in another goes to.
    pub fn note(&self, from: &Path, link: &Link) -> Option<&Path> {
        let root = self.root(from);
        let folder = from.parent().unwrap_or(root);
        let to = link.to.trim_start_matches('/');
        let beside = || self.at(&folder.join(to));
        let from_top = || self.at(&root.join(to));
        let found = match link.form {
            Form::Markdown if link.to.starts_with('/') => from_top(),
            Form::Markdown => beside().or_else(from_top),
            Form::Brackets => {
                if to.contains('/') {
                    from_top()
                        .or_else(beside)
                        .or_else(|| self.ending_in(from, to))
                } else {
                    beside().or_else(|| self.titled(from, to))
                }
            }
        };
        found.map(PathBuf::as_path)
    }

    /// Where a link with this address leads, from the note it is in.
    pub fn goes(&self, from: &Path, address: &str, form: Form) -> Goes {
        // A file can say anything, so an address can too.
        let Some(link) = link(0..0, form, address, None, false) else {
            return Goes::Elsewhere;
        };
        if let Some(note) = self.note(from, &link) {
            return Goes::Note(note.to_owned());
        }
        let to = Path::new(&link.to);
        let other_file = !is_note(to)
            && match form {
                // Without an ending it may be a folder.
                Form::Markdown => true,
                Form::Brackets => to.extension().is_some_and(|ending| {
                    let ending = ending.as_encoded_bytes();
                    (2..=5).contains(&ending.len())
                        && ending.iter().all(u8::is_ascii_alphanumeric)
                        && ending.iter().any(u8::is_ascii_alphabetic)
                }),
            };
        if other_file || link.to.ends_with('/') {
            return Goes::Elsewhere;
        }
        let root = self.root(from);
        let folder = match form {
            Form::Brackets if link.to.contains('/') => root,
            _ if link.to.starts_with('/') => root,
            _ => from.parent().unwrap_or(root),
        };
        let mut path = tidy(&folder.join(link.to.trim_start_matches('/')));
        if !is_note(&path) {
            path.as_mut_os_string().push(".md");
        }
        let inside = path.strip_prefix(root).is_ok_and(|path| {
            let mut parts = path.components().map(|part| part.as_os_str());
            parts.all(|part| !part.as_encoded_bytes().starts_with(b"."))
        });
        Goes::Gone {
            name: title(&path),
            path: inside.then_some(path),
        }
    }

    /// What a link in brackets calls a note, if it can.
    pub fn in_brackets(&self, from: &Path, note: &Path) -> Option<String> {
        let name = note.with_extension("");
        let short = name.file_name()?.to_string_lossy().into_owned();
        let goes = |to: &str| self.goes(from, to, Form::Brackets) == Goes::Note(note.to_owned());
        std::iter::once(short)
            .chain(self.whole(&name))
            .find(|name| !name.contains(['[', ']', '|', '#', '^']) && goes(name))
    }

    /// A note's name with the folders it is in, and with the folder of notes too
    /// for when another has the same.
    fn whole(&self, name: &Path) -> impl Iterator<Item = String> + use<> {
        let from = |top: &Path| Some(with_slashes(name.strip_prefix(top).ok()?));
        let root = self.root(name);
        let inside = from(root).unwrap_or_else(|| with_slashes(name));
        // With only one there is no such name in its links, and other programs
        // wouldn't know it.
        let several = self.roots.len() > 1;
        let above = root.parent().filter(|_| several).and_then(from);
        [Some(inside), above].into_iter().flatten()
    }

    fn titled(&self, from: &Path, name: &str) -> Option<&PathBuf> {
        let titles = |name: &str| self.nearest(from, self.titles.get(&name.to_lowercase())?.iter());
        titles(name).or_else(|| {
            let path = Path::new(name);
            is_note(path).then(|| titles(&title(path))).flatten()
        })
    }

    /// `[[Trips/Oslo]]` can leave out the folders that Trips is in.
    fn ending_in(&self, from: &Path, name: &str) -> Option<&PathBuf> {
        let path = Path::new(name);
        let last = if is_note(path) {
            title(path)
        } else {
            path.file_name()?.to_string_lossy().into_owned()
        };
        let folder = path.parent()?.to_string_lossy().to_lowercase();
        let same = self.titles.get(&last.to_lowercase())?;
        let ends = |it: &&PathBuf| {
            it.parent()
                .is_some_and(|it| Path::new(&key(it)).ends_with(&folder))
        };
        self.nearest(from, same.iter().filter(ends))
    }
}

/// One piece of a text to write anew.
pub type Piece = (Range<usize>, String);

/// A note that is at another place now, and the notes there were before and
/// after that.
#[derive(Clone, Copy, Debug)]
pub struct Move<'a> {
    pub from: &'a Path,
    pub to: &'a Path,
    pub before: &'a Names,
    pub after: &'a Names,
}

impl Move<'_> {
    /// Where a note is now that was here before.
    pub fn now<'b>(&'b self, note: &'b Path) -> &'b Path {
        if note == self.from { self.to } else { note }
    }

    /// The address a link needs to go on going where it went. Nothing if it
    /// does already, or if there is no saying. `from` is the note it is in, as
    /// it was called before.
    pub fn anew(&self, from: &Path, link: &Link) -> Option<String> {
        let now = self.now(from);
        let note = self.before.note(from, link);
        let target = match note {
            Some(note) => note.to_owned(),
            // A picture, or something that isn't there. If the note it is in
            // goes to another folder, it has to go on pointing to the same.
            None if link.form == Form::Markdown && !link.to.starts_with('/') => {
                let folder = from.parent().unwrap_or(Path::new(""));
                tidy(&folder.join(&link.to))
            }
            None => return None,
        };
        let target = self.now(&target);
        let right = match note {
            // One that any program could follow stays such a one.
            Some(_) if self.before.beside(from, link).is_some() => {
                self.after.beside(now, link) == Some(target)
            }
            Some(_) => self.after.note(now, link) == Some(target),
            None => now.parent() == from.parent(),
        };
        if right {
            return None;
        }
        let name = match note {
            Some(_) if !is_note(Path::new(&link.to)) => target.with_extension(""),
            _ => target.to_owned(),
        };
        if link.form == Form::Markdown {
            return Some(address(now.parent().unwrap_or(Path::new("")), &name));
        }
        let short = name.file_name().unwrap_or_default().to_string_lossy();
        let goes = |to: &String| {
            let link = Link {
                to: to.clone(),
                ..link.clone()
            };
            self.after.note(now, &link) == Some(target)
        };
        let short = (!link.to.contains('/')).then(|| short.into_owned());
        let anew = short
            .into_iter()
            .chain(self.after.whole(&name))
            .find(goes)?;
        // These end the name, and there is no other way to write them.
        (!anew.contains(['[', ']', '|', '#', '^'])).then_some(anew)
    }

    /// What has to change in a note so that its links still go where they went.
    /// Only the addresses change, and only those that would be wrong.
    pub fn pieces(&self, from: &Path, text: &str) -> Vec<Piece> {
        let links = links(text).into_iter();
        let mut pieces: Vec<Piece> = links
            .filter_map(|link| Some((link.written.clone()?, self.anew(from, &link)?)))
            .collect();
        pieces.sort_by_key(|(range, _)| range.start);
        pieces.dedup_by(|next, last| next.0.start < last.0.end);
        pieces
    }
}

pub fn with_pieces(text: &str, pieces: &[Piece]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (range, new) in pieces {
        out += &text[at..range.start];
        out += new;
        at = range.end;
    }
    out + &text[at..]
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod tests;
