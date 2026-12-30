//! How hard a note in English is to read, in words anyone knows.
//!
//! It is the Flesch-Kincaid measure: longer sentences and longer words are
//! harder. That was made for English and says nothing about other languages, so
//! there is no answer for them, nor for a text too short to tell.
//!
//! Only sentences are read: paragraphs, quotes and lists. Headings, tables, code
//! and pictures are left out.

use crate::markdown;
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use unicode_segmentation::UnicodeSegmentation;

/// With fewer words one long name would decide it.
const FEWEST: usize = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    VeryEasy,
    Easy,
    Plain,
    FairlyHard,
    Hard,
    VeryHard,
}

impl Level {
    /// From the American school year in which most can read it.
    fn of(year: f64) -> Self {
        match year {
            ..5.5 => Self::VeryEasy,
            ..7.5 => Self::Easy,
            ..9.5 => Self::Plain,
            ..12.5 => Self::FairlyHard,
            ..15.5 => Self::Hard,
            _ => Self::VeryHard,
        }
    }

    pub fn says(self) -> &'static str {
        match self {
            Self::VeryEasy => "Very easy to read",
            Self::Easy => "Easy to read",
            Self::Plain => "Easy for most adults",
            Self::FairlyHard => "Fairly hard to read",
            Self::Hard => "Hard to read",
            Self::VeryHard => "Very hard to read",
        }
    }
}

/// The level of a whole note. It reads all of it, so it is work for the
/// background.
pub fn level(text: &str) -> Option<Level> {
    let mut all = Tally::default();
    for block in blocks(text) {
        all.read(&block);
    }
    let words = all.words as f64;
    if all.words < FEWEST || !all.is_english() {
        return None;
    }
    let year = 0.39 * words / all.sentences as f64 + 11.8 * all.syllables as f64 / words - 15.59;
    Some(Level::of(year))
}

/// The paragraphs, and the items of lists, as they are read.
fn blocks(text: &str) -> Vec<String> {
    let (mut blocks, mut now, mut skipped) = (Vec::new(), String::new(), 0_usize);
    let text = text.get(markdown::front_matter(text)..).unwrap_or(text);
    for event in Parser::new_ext(text, markdown::options()) {
        match event {
            Event::Start(tag) => {
                if is_left_out(&tag) {
                    skipped += 1;
                } else if matches!(tag, Tag::List(_) | Tag::Item | Tag::Paragraph) {
                    blocks.push(std::mem::take(&mut now));
                }
            }
            Event::End(
                TagEnd::Heading(_)
                | TagEnd::CodeBlock
                | TagEnd::Table
                | TagEnd::Image
                | TagEnd::HtmlBlock,
            ) => skipped = skipped.saturating_sub(1),
            Event::End(TagEnd::Paragraph | TagEnd::Item) => {
                blocks.push(std::mem::take(&mut now));
            }
            Event::Text(text) if skipped == 0 => now.push_str(&text),
            // A name out of some program is a word, but no word of the language.
            Event::Code(_) if skipped == 0 => now.push_str("it"),
            Event::SoftBreak | Event::HardBreak => now.push(' '),
            _ => {}
        }
    }
    blocks.push(now);
    blocks
}

fn is_left_out(tag: &Tag) -> bool {
    matches!(
        tag,
        Tag::Heading { .. }
            | Tag::CodeBlock(_)
            | Tag::Table(_)
            | Tag::Image { .. }
            | Tag::HtmlBlock
    )
}

#[derive(Default)]
struct Tally {
    words: usize,
    sentences: usize,
    syllables: usize,
    common: usize,
    /// Written with letters that English borrows only now and then.
    foreign: usize,
}

impl Tally {
    fn read(&mut self, block: &str) {
        let mut open = false;
        let mut rest = block.split_whitespace().peekable();
        while let Some(piece) = rest.next() {
            if piece.contains("://") || piece.starts_with("www.") {
                continue;
            }
            let mut any = false;
            for word in piece.split(['-', '\u{2014}', '\u{2013}', '/']) {
                for word in word.unicode_words() {
                    if word.chars().any(char::is_alphabetic) {
                        self.word(word);
                        any = true;
                    }
                }
            }
            open |= any;
            let bare = piece.trim_end_matches(['"', '\'', ')', ']', '\u{201d}', '\u{2019}', '*']);
            // "Mr. Hale" and "about 3 p.m. on Monday" go on.
            let mut goes_on = || {
                let next = rest.peek().and_then(|next| next.chars().next());
                bare.ends_with('.') && (is_shortened(bare) || next.is_some_and(char::is_lowercase))
            };
            if open && bare.ends_with(['.', '!', '?', '\u{2026}']) && !goes_on() {
                self.sentences += 1;
                open = false;
            }
        }
        self.sentences += usize::from(open);
    }

    fn word(&mut self, word: &str) {
        let word = word.to_lowercase().replace('\u{2019}', "'");
        self.words += 1;
        self.syllables += syllables(&word);
        self.common += usize::from(COMMON.contains(&word.as_str()));
        self.foreign += usize::from(!word.is_ascii());
    }

    /// Two or three words in ten are among the commonest in any English prose,
    /// and hardly one in ten in its nearest relatives.
    fn is_english(&self) -> bool {
        self.common * 100 >= self.words * 22 && self.foreign * 100 <= self.words * 8
    }
}

/// Words English can't do without. Those that other languages in the same
/// letters use as much are left out: "a", "in", "is", "was", "we", "on", "as",
/// "or", "me", "he".
const COMMON: [&str; 62] = [
    "the", "of", "and", "to", "that", "it", "for", "with", "you", "this", "have", "are", "be",
    "not", "but", "from", "they", "his", "her", "she", "my", "i", "by", "at", "an", "which",
    "what", "when", "there", "their", "your", "our", "were", "been", "has", "had", "would", "will",
    "can", "could", "if", "one", "all", "so", "out", "up", "about", "who", "them", "then", "than",
    "into", "its", "it's", "don't", "i'm", "just", "how", "some", "do", "no", "because",
];

fn is_shortened(piece: &str) -> bool {
    let word = piece.trim_start_matches(|c: char| !c.is_alphanumeric());
    let known = [
        "Mr.", "Mrs.", "Ms.", "Dr.", "St.", "Prof.", "vs.", "etc.", "e.g.", "i.e.", "No.",
    ];
    // An initial, as in "E. B. White".
    let initial = word.len() == 2 && word.starts_with(|c: char| c.is_ascii_uppercase() && c != 'I');
    known.contains(&word) && word != "etc." || initial
}

/// About how many syllables an English word has. Spelling doesn't say exactly,
/// and over a note the mistakes even out.
fn syllables(word: &str) -> usize {
    let word = word.strip_suffix("'s").unwrap_or(word);
    let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
    let is_vowel = |c: char| "aeiouyàáâäèéêëìíîïòóôöùúûü".contains(c);
    let mut count = 0;
    let mut before = false;
    for (ix, &c) in letters.iter().enumerate() {
        // "yes", "beyond".
        let vowel = is_vowel(c) && !(c == 'y' && letters.get(ix + 1).is_some_and(|c| is_vowel(*c)));
        count += usize::from(vowel && !before);
        before = vowel;
    }
    let ends = |end: &str| word.ends_with(end);
    let before_end = |back: usize| {
        let at = letters.len().checked_sub(back + 1);
        at.map(|at| letters[at])
    };
    // An e nobody says: "make", "makes", "walked", but not "table", "boxes",
    // "wanted".
    let silent = if ends("le") {
        before_end(2).is_some_and(is_vowel)
    } else if ends("e") {
        before_end(1).is_some_and(|c| !is_vowel(c))
    } else if ends("ed") {
        before_end(2).is_some_and(|c| !is_vowel(c) && !matches!(c, 't' | 'd'))
    } else if ends("es") {
        before_end(2)
            .is_some_and(|c| !is_vowel(c) && !matches!(c, 's' | 'x' | 'z' | 'h' | 'c' | 'g'))
    } else {
        false
    };
    // Two vowels that are said apart: "idea", "science", "create".
    let apart = ["ia", "io", "iet", "ien", "eo", "ua", "eat"];
    let joined = [
        "tio", "sio", "cia", "tia", "gio", "peo", "qua", "gua", "geo", "cio",
    ];
    let apart: usize = apart.iter().map(|it| word.matches(it).count()).sum();
    let joined: usize = joined.iter().map(|it| word.matches(it).count()).sum();
    let last = usize::from(ends("ea") && count > 1);
    // "eat" is said apart only in "create" and its family.
    let one = word.matches("eat").count() - word.matches("creat").count();
    (count + apart + last)
        .saturating_sub(joined + one + usize::from(silent && count > 1))
        .max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EASY: &str = "The cat sat on the mat. It was a big, red mat. The cat had a nap. \
        Then a dog came in. The dog ran at the cat. The cat got up and ran out of the door. \
        \"Come back!\" said the boy.";
    const GETTYSBURG: &str = "Four score and seven years ago our fathers brought forth, upon this \
        continent, a new nation, conceived in liberty, and dedicated to the proposition that all \
        men are created equal. Now we are engaged in a great civil war, testing whether that \
        nation, or any nation so conceived, and so dedicated, can long endure.";
    const LAW: &str = "Notwithstanding any provision of this agreement to the contrary, the \
        obligations of the indemnifying party shall not be enforceable to the extent that \
        applicable legislation prohibits contractual indemnification, and any determination of \
        unenforceability regarding a particular provision shall not invalidate the remaining \
        provisions, which the parties acknowledge to be independently negotiated.";

    #[test]
    fn harder_words_and_longer_sentences_are_harder() {
        assert_eq!(level(EASY), Some(Level::VeryEasy));
        assert!(level(GETTYSBURG).unwrap() >= Level::FairlyHard);
        assert_eq!(level(LAW), Some(Level::VeryHard));
    }

    #[test]
    fn only_sentences_are_read() {
        let note = format!(
            "# Characteristically incomprehensible internationalization\n\n{EASY}\n\n\
             ```\nconfiguration.initialize(authentication)\n```\n\n\
             | Characteristics | Representation |\n| --- | --- |\n| a | b |\n"
        );
        assert_eq!(level(&note), level(EASY));
        // Lines broken by hand are one sentence, and items are one each.
        let broken = GETTYSBURG.replace(", ", ",\n");
        assert_eq!(level(&broken), level(GETTYSBURG));
        let items = "- the milk for them\n- a tin of beans\n".repeat(6);
        assert_eq!(level(&items), Some(Level::VeryEasy));
    }

    #[test]
    fn other_languages_and_short_notes_have_no_level() {
        assert_eq!(level(""), None);
        assert_eq!(level("The cat sat on the mat."), None);
        for text in [
            "Một buổi sáng yên tĩnh, tôi mở trang giấy trắng và bắt đầu viết. Mực chưa khô, tay \
             còn lạnh, nhưng câu chữ đã đến trước khi tôi kịp nghĩ ra chúng từ đâu tới hôm nay.",
            "Mot buoi sang yen tinh, toi mo trang giay trang va bat dau viet. Muc chua kho, tay \
             con lanh, nhung cau chu da den truoc khi toi kip nghi ra chung tu dau toi hom nay.",
            "In de ochtend was het stil in huis. We had al koffie gedronken en hij las de krant \
             aan tafel, terwijl de kat in de zon lag te slapen. Of het zo is gebleven weet ik niet, \
             want ik ben daarna naar de stad gegaan om inkt te kopen.",
            "Am Morgen war es still im Haus. Wir hatten schon Kaffee getrunken, und er las die \
             Zeitung am Tisch, als die Katze in der Sonne lag. Was dann kam, will ich hier nicht \
             sagen, denn es war ein langer Tag und ich bin noch immer sehr froh.",
            "Le matin, la maison dormait encore. On a bu un café, puis il a lu le journal sur la \
             table pendant que le chat dormait au soleil. Je ne sais pas si tu as vu la lettre, \
             mais on y parle de toi et de ton frère.",
            "Por la mañana la casa estaba en silencio. No me he dado cuenta de la hora, y en la \
             mesa había un libro con una nota para mi hermano. A veces es mejor no decir nada y \
             esperar a que todo pase con calma.",
            "Om morgenen var der stille i huset. Vi havde drukket kaffe, og han sad ved bordet for \
             at skrive et brev til sin bror, men katten lå på papiret. Så gik vi ud i haven, og der \
             var solen allerede varm.",
            "朝の家は静かだった。コーヒーを飲んで、彼は新聞を読んでいた。猫は日なたで眠っていた。",
        ] {
            assert_eq!(level(text), None, "{text}");
        }
    }

    #[test]
    fn sentences_end_where_they_do() {
        let sentences = |text: &str| {
            let mut all = Tally::default();
            all.read(text);
            all.sentences
        };
        assert_eq!(
            sentences("Mr. Hale met E. B. White at 3 p.m. on Monday. He paid 3.50!"),
            2
        );
        assert_eq!(
            sentences("\"Is it?\" (It is.) Then \u{201c}no.\u{201d} And so on\u{2026}"),
            4
        );
        assert_eq!(sentences("so did I. It rained"), 2);
        assert_eq!(sentences("..."), 0);
    }

    #[test]
    fn syllables_are_about_right() {
        let words = [
            ("make", 1),
            ("makes", 1),
            ("walked", 1),
            ("wanted", 2),
            ("table", 2),
            ("boxes", 2),
            ("the", 1),
            ("me", 1),
            ("yes", 1),
            ("beyond", 2),
            ("idea", 3),
            ("create", 2),
            ("created", 3),
            ("nation", 2),
            ("people", 2),
            ("reading", 2),
            ("eat", 1),
            ("whole", 1),
            ("science", 2),
            ("question", 2),
            ("beautiful", 3),
            ("nib", 1),
            ("rhythm", 1),
            ("paper", 2),
            ("mechanism", 3),
            ("legislation", 4),
        ];
        let wrong = words.map(|(word, count)| (word, count, syllables(word)));
        let wrong: Vec<_> = wrong.iter().filter(|it| it.1 != it.2).collect();
        assert!(wrong.is_empty(), "{wrong:?}");
    }
}
