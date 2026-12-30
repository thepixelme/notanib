//! Text as people remember it: without capitals, accents, line breaks or the
//! marks around words. Searching compares this, so "dep" finds "đẹp" and "the
//! quiet morning" finds "the *quiet*\nmorning".

mod table;

use std::ops::Range;
use std::sync::LazyLock;

/// Whether accents count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accents {
    Ignored,
    Kept,
}

struct Table {
    start: u32,
    letters: Vec<char>,
}

static TABLES: LazyLock<[Table; 3]> = LazyLock::new(|| {
    [
        (0xC0, table::LATIN),
        (0x370, table::GREEK_CYRILLIC),
        (0x1E00, table::MORE),
    ]
    .map(|(start, letters)| Table {
        start,
        letters: letters.chars().collect(),
    })
});

/// Accents written as characters of their own.
fn is_accent(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}')
}

/// Shows nothing, and can sit inside a word.
fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}'
    )
}

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{2032}')
}

/// Marks that Markdown puts around words.
fn is_mark(c: char) -> bool {
    matches!(c, '*' | '_' | '~' | '`')
}

/// Hands over each letter of the folded text, with where it came from.
fn walk(text: &str, accents: Accents, mut each: impl FnMut(char, Range<usize>)) {
    let tables = &*TABLES;
    let mut space: Option<Range<usize>> = None;
    let mut started = false;
    let mut line_start = true;
    let mut before = ' ';
    for (at, c) in text.char_indices() {
        let end = at + c.len_utf8();
        if c.is_whitespace() {
            line_start |= c == '\n' || c == '\r';
            space.get_or_insert(at..end).end = end;
            before = ' ';
            continue;
        }
        // The mark beside a quote, which can fall in the middle of a sentence.
        if is_invisible(c) || line_start && c == '>' {
            continue;
        }
        line_start = false;
        if is_mark(c) {
            let after = text[end..].chars().find(|c| !is_mark(*c));
            if !(before.is_alphanumeric() && after.is_some_and(char::is_alphanumeric)) {
                continue;
            }
        } else if is_apostrophe(c) {
            // Left out as often as it is typed: "its" for "it's".
            let after = text[end..].chars().next();
            if before.is_alphanumeric() && after.is_some_and(char::is_alphanumeric) {
                continue;
            }
            before = c;
        } else {
            before = c;
        }
        if is_accent(c) && accents == Accents::Ignored {
            continue;
        }
        if let Some(space) = space.take()
            && started
        {
            each(' ', space);
        }
        started = true;
        let from = at..end;
        if c.is_ascii() {
            each(c.to_ascii_lowercase(), from);
            continue;
        }
        let pair = match c {
            '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{2032}' => ['\'', '\0'],
            '\u{201c}' | '\u{201d}' | '\u{201e}' | '\u{ab}' | '\u{bb}' => ['"', '\0'],
            '\u{2010}'..='\u{2015}' | '\u{2212}' => ['-', '\0'],
            'æ' | 'Æ' if accents == Accents::Ignored => ['a', 'e'],
            'œ' | 'Œ' if accents == Accents::Ignored => ['o', 'e'],
            'ß' | 'ẞ' if accents == Accents::Ignored => ['s', 's'],
            _ => ['\0', '\0'],
        };
        if pair[0] != '\0' {
            each(pair[0], from.clone());
            if pair[1] != '\0' {
                each(pair[1], from);
            }
            continue;
        }
        let known = (accents == Accents::Ignored)
            .then(|| {
                tables.iter().find_map(|table| {
                    let ix = (c as u32).checked_sub(table.start)?;
                    table.letters.get(ix as usize)
                })
            })
            .flatten();
        match known {
            Some(letter) => each(*letter, from),
            None => c.to_lowercase().for_each(|c| each(c, from.clone())),
        }
    }
}

pub fn fold(text: &str, accents: Accents) -> String {
    let mut folded = String::with_capacity(text.len());
    walk(text, accents, |c, _| folded.push(c));
    folded
}

/// What someone is looking for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// As typed, for when it is nothing but marks.
    raw: String,
    pub(crate) text: String,
    /// With its accents, if it has any. They count, but don't have to match.
    pub(crate) exact: Option<String>,
    /// Every letter counts.
    literal: bool,
}

impl Query {
    pub fn new(raw: &str) -> Self {
        // Put in quotes, as other searches want a phrase. The quotes aren't in it.
        let trimmed = raw.trim();
        let words = trimmed
            .strip_prefix(['"', '\u{201c}'])
            .and_then(|rest| rest.strip_suffix(['"', '\u{201d}']))
            .unwrap_or(raw);
        let text = fold(words, Accents::Ignored);
        let exact = Some(fold(words, Accents::Kept)).filter(|exact| *exact != text);
        Self {
            raw: raw.to_owned(),
            text,
            exact,
            literal: false,
        }
    }

    /// For words that will be replaced. Finding can be generous, but what is
    /// replaced has to be just what was typed: accents, spaces and marks count.
    /// Only capitals and the shape of quotes don't.
    pub fn literal(raw: &str) -> Self {
        Self {
            literal: true,
            ..Self::new(raw)
        }
    }

    pub fn is_literal(&self) -> bool {
        self.literal
    }

    /// As it was typed.
    pub fn raw(&self) -> &str {
        &self.raw
    }

    pub fn is_empty(&self) -> bool {
        if self.literal {
            return self.raw.is_empty();
        }
        self.raw.trim().is_empty()
    }

    /// Everywhere the whole query is in a text. If it was typed with accents and
    /// is there with the same ones, only those places count.
    pub fn find(&self, text: &str) -> Vec<Range<usize>> {
        if self.is_empty() {
            return Vec::new();
        }
        if self.literal {
            let mut wanted = String::new();
            walk_literally(&self.raw, &mut |c, _| wanted.push(c));
            let mut found = find_by(text, &wanted, walk_literally);
            // Without its accent it would be another letter.
            let whole = |range: &Range<usize>| !text[range.end..].starts_with(is_accent);
            found.retain(whole);
            return found;
        }
        if self.text.is_empty() {
            let raw = self.raw.trim();
            return text
                .match_indices(raw)
                .map(|(at, _)| at..at + raw.len())
                .collect();
        }
        if let Some(exact) = &self.exact {
            let found = find(text, exact, Accents::Kept);
            if !found.is_empty() {
                return found;
            }
        }
        find(text, &self.text, Accents::Ignored)
    }
}

/// Where a folded piece of text is in an ordinary one.
pub(crate) fn find(text: &str, folded: &str, accents: Accents) -> Vec<Range<usize>> {
    let mut found = find_by(text, folded, |text, each| walk(text, accents, each));
    for range in &mut found {
        // An accent after the last letter belongs to it.
        let rest = text[range.end..].chars().take_while(|c| is_accent(*c));
        range.end += rest.map(char::len_utf8).sum::<usize>();
    }
    found
}

/// Hands over every letter as it is, but small, and quotes as they are typed.
fn walk_literally(text: &str, each: &mut dyn FnMut(char, Range<usize>)) {
    for (at, c) in text.char_indices() {
        let from = at..at + c.len_utf8();
        match c {
            _ if is_apostrophe(c) => each('\'', from),
            '\u{201c}' | '\u{201d}' => each('"', from),
            _ => c.to_lowercase().for_each(|c| each(c, from.clone())),
        }
    }
}

fn find_by(
    text: &str,
    folded: &str,
    walk: impl Fn(&str, &mut dyn FnMut(char, Range<usize>)),
) -> Vec<Range<usize>> {
    if folded.is_empty() {
        return Vec::new();
    }
    let mut whole = String::with_capacity(text.len());
    walk(text, &mut |c, _| whole.push(c));
    let mut wanted = whole
        .match_indices(folded)
        .map(|(at, _)| at..at + folded.len())
        .peekable();
    if wanted.peek().is_none() {
        return Vec::new();
    }
    let mut found: Vec<Range<usize>> = Vec::new();
    let mut at = 0;
    walk(text, &mut |c, from| {
        let end = at + c.len_utf8();
        if let Some(range) = wanted.peek() {
            if at == range.start {
                found.push(from.clone());
            }
            if end == range.end {
                if let Some(last) = found.last_mut() {
                    last.end = from.end;
                }
                wanted.next();
            }
        }
        at = end;
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn plain(text: &str) -> String {
        fold(text, Accents::Ignored)
    }

    fn found(text: &str, query: &str) -> Vec<String> {
        let query = Query::new(query);
        let found = query.find(text).into_iter();
        found.map(|range| text[range].to_owned()).collect()
    }

    #[test]
    fn quotes_round_a_phrase_are_not_looked_for() {
        for typed in ["\"paper boat\"", " \u{201c}paper boat\u{201d} "] {
            assert_eq!(Query::new(typed).find("a paper boat").len(), 1, "{typed}");
        }
        assert_eq!(Query::new("say \"no").find("say \"no\"").len(), 1);
    }

    #[test]
    fn vietnamese_is_found_without_its_accents() {
        assert_eq!(plain("Một buổi sáng ĐẸP, Ừ!"), "mot buoi sang dep, u!");
        // Every vowel with every tone, whole and in pieces.
        for c in "aăâeêioôơuưy".chars() {
            for tone in ["", "\u{300}", "\u{301}", "\u{303}", "\u{309}", "\u{323}"] {
                let letter = format!("{c}{tone}");
                assert_eq!(plain(&letter).len(), 1, "{letter}");
            }
        }
        assert_eq!(
            plain("ắằẵẳặấầẫẩậếềễểệốồỗổộớờỡởợứừữửự"),
            "aaaaaaaaaaeeeeeoooooooooouuuuu"
        );
        assert_eq!(
            found("e\u{323}\u{302}p dep", "ep"),
            ["e\u{323}\u{302}p", "ep"]
        );
    }

    #[test]
    fn other_languages_too() {
        assert_eq!(
            plain("Straße Œuvre naïve Łódź Ærø"),
            "strasse oeuvre naive lodz aero"
        );
        assert_eq!(plain("ΆΝΘΡΩΠΟΣ άνθρωπος"), "ανθρωποσ ανθρωποσ");
        assert_eq!(plain("Ёлка"), "елка");
        assert_eq!(plain("日本語 ＡＢ"), "日本語 ａｂ");
    }

    #[test]
    fn a_phrase_is_found_across_lines_and_marks() {
        let text = "> the *quiet*\n> morning, \u{201c}she said\u{201d}\n\n* it\u{2019}s **here**";
        assert_eq!(plain(text), "the quiet morning, \"she said\" its here");
        assert_eq!(found(text, "Quiet morning"), ["quiet*\n> morning"]);
        assert_eq!(found(text, "it's here"), ["it\u{2019}s **here"]);
        assert_eq!(found(text, "its"), ["it\u{2019}s"]);
        assert_eq!(plain("'quoted' rock 'n' roll"), "'quoted' rock 'n' roll");
        // Inside a word they are part of it.
        assert_eq!(plain("snake_case 2*3 _so_"), "snake_case 2*3 so");
    }

    #[test]
    fn accents_that_are_typed_come_first() {
        assert_eq!(found("ma má mà", "ma"), ["ma", "má", "mà"]);
        assert_eq!(found("ma má mà", "má"), ["má"]);
        assert_eq!(found("ma mà", "má"), ["ma", "mà"]);
    }

    #[test]
    fn marks_alone_can_be_looked_for() {
        assert_eq!(found("a ** b", "**"), ["**"]);
        assert!(found("a b", "  ").is_empty());
        assert!(found("", "a").is_empty());
    }

    proptest! {
        #[test]
        fn what_is_there_is_found(text in "\\PC{0,40}", from in 0usize..40, len in 1usize..10) {
            let folded = plain(&text);
            let part: String = folded.chars().skip(from).take(len).collect();
            let ranges = find(&text, &part, Accents::Ignored);
            prop_assert_eq!(ranges.is_empty(), part.is_empty());
            for range in ranges {
                prop_assert!(text.get(range.clone()).is_some());
                prop_assert!(!range.is_empty());
            }
        }
    }
}
