use super::*;
use crate::markdown::{Align, Highlights};
use crate::table::TableEdit;
use crate::{Merge, Selection};
use proptest::prelude::*;

/// A note as the formatted view edits it. `|` is the caret, or `<` and `>`
/// around the selection, as `‹` and `›` where the text has its own.
pub(crate) struct Desk {
    pub buffer: Buffer,
    pub marks: Highlights,
    pub selection: Selection,
    style: Option<Vec<Kind>>,
    /// The caret is `¦`, for there are bars in the text.
    bars: bool,
}

impl Desk {
    pub(crate) fn new(shown: &str) -> Self {
        let bars = shown.contains('¦');
        let caret = shown
            .find(if bars { '¦' } else { '|' })
            .filter(|_| !shown.contains('‹'));
        let (text, selection) = if let Some(at) = caret {
            (
                shown.replacen(if bars { '¦' } else { '|' }, "", 1),
                Selection::caret(at),
            )
        } else {
            let anchor = shown.find('‹').unwrap();
            let text = shown.replacen('‹', "", 1);
            let head = text.find('›').unwrap();
            (text.replacen('›', "", 1), Selection { anchor, head })
        };
        Self {
            marks: highlight(&text),
            buffer: Buffer::new(Rope::from(text)),
            selection,
            style: None,
            bars,
        }
    }

    pub(crate) fn page(&self) -> Page<'_> {
        Page {
            buffer: &self.buffer,
            fields: false,
            marks: &self.marks,
        }
    }

    pub(crate) fn make(&mut self, change: Change) {
        self.buffer.replace(
            change.range,
            &change.text,
            Merge::Never,
            self.selection,
            change.selection,
        );
        self.selection = change.selection;
        self.style = change.style;
        self.marks = highlight(&self.buffer.rope().to_string());
    }

    pub(crate) fn shown(&self) -> String {
        let mut text = self.buffer.rope().to_string();
        let range = self.selection.range();
        if range.is_empty() {
            text.insert(range.start, if self.bars { '¦' } else { '|' });
        } else {
            text.insert(range.end, '›');
            text.insert(range.start, '‹');
        }
        text
    }

    /// Types letter by letter, as a person does.
    pub(crate) fn typed(mut self, text: &str) -> Self {
        for letter in text.chars() {
            let range = self.selection.range();
            let change = if letter == '\n' {
                self.page().new_line(self.selection)
            } else {
                let style = self.style.clone();
                self.page()
                    .write(range, &letter.to_string(), style.as_deref())
            };
            self.make(change);
        }
        self
    }

    pub(crate) fn backspace(mut self) -> Self {
        let at = self.selection.head;
        let range = self.selection.range();
        let special = range
            .is_empty()
            .then(|| self.page().backspace(at))
            .flatten();
        let change = special.unwrap_or_else(|| {
            let range = if range.is_empty() {
                self.page().previous(at)..at
            } else {
                range
            };
            self.page().write(range, "", None)
        });
        self.make(change);
        self
    }

    fn toggled(mut self, kind: Kind) -> Self {
        match self.page().toggle(self.selection, kind) {
            Some(change) => self.make(change),
            None => {
                let at = self.selection.head;
                let mut style = self.style.take();
                let style = style.get_or_insert_with(|| self.page().kinds_at(at));
                if style.contains(&kind) {
                    style.retain(|has| *has != kind);
                } else {
                    style.push(kind);
                }
                self.style = Some(style.clone());
            }
        }
        self
    }

    pub(crate) fn block(mut self, block: Block) -> Self {
        let change = self.page().set_block(self.selection, block);
        self.make(change);
        self
    }
}

fn typed(from: &str, text: &str) -> String {
    Desk::new(from).typed(text).shown()
}

#[test]
fn a_style_goes_on_over_spaces_and_never_shows_its_marks() {
    assert_eq!(typed("**two|**", "!"), "**two!|**");
    assert_eq!(typed("**two|**", " "), "**two** |");
    assert_eq!(typed("**two|**", " w"), "**two w|**");
    assert_eq!(typed("**two|**", "  words here"), "**two  words here|**");
    assert_eq!(typed("***two|** x*", " y"), "***two y|** x*");
    // Past the marks, as after typing them, the style is over.
    assert_eq!(typed("**two**|", " w"), "**two** w|");
    assert_eq!(typed("|", "**two** w"), "**two** w|");
    assert_eq!(typed("|", "a `b` _c_ d"), "a `b` _c_ d|");
}

#[test]
fn a_style_can_be_chosen_before_the_words() {
    let desk = Desk::new("a |").toggled(Kind::Strong).typed("b c");
    assert_eq!(desk.shown(), "a **b c|**");
    let desk = desk.toggled(Kind::Strong).typed(" d");
    assert_eq!(desk.shown(), "a **b c** d|");
    let desk = Desk::new("|")
        .toggled(Kind::Emphasis)
        .toggled(Kind::Strong)
        .typed("ế x");
    assert_eq!(desk.shown(), "***ế x|***");
}

#[test]
fn taking_letters_away_leaves_no_marks_behind() {
    let back = |from: &str| Desk::new(from).backspace().shown();
    assert_eq!(back("**two w|**"), "**two** |");
    assert_eq!(back("a **b|** c"), "a | c");
    assert_eq!(back("a‹b **c› d** e"), "a| **d** e");
    assert_eq!(back("**a‹b** c *d›e*"), "**a|***e*");
    assert_eq!(back("‹**a**›"), "|");
    assert_eq!(back("[a|](b) c"), "| c");
    assert_eq!(back("a\\*|"), "a|");
    // What was bold is bold again.
    let desk = Desk::new("a **b|**").backspace().typed("c");
    assert_eq!(desk.shown(), "a **c|**");
}

#[test]
fn styles_are_put_on_and_taken_off() {
    let toggled = |from: &str, kind| Desk::new(from).toggled(kind).shown();
    use Kind::*;
    assert_eq!(toggled("a ‹b c› d", Strong), "a **‹b c›** d");
    assert_eq!(toggled("a **‹b c›** d", Strong), "a ‹b c› d");
    assert_eq!(toggled("a ‹b ›c", Strong), "a **‹b›** c");
    assert_eq!(toggled("**a ‹b› c**", Strong), "**a** ‹b› **c**");
    assert_eq!(toggled("**a** ‹b›", Strong), "**a** **‹b›**");
    assert_eq!(toggled("**a**‹b›", Strong), "**a‹b›**");
    assert_eq!(toggled("‹a **b** c›", Emphasis), "*‹a **b** c›*");
    assert_eq!(toggled("‹a **b› c**", Emphasis), "*‹a **b›*** **c**");
    assert_eq!(toggled("wo|rd x", Strong), "**wo|rd** x");
    assert_eq!(toggled("**wo|rd** x", Strong), "wo|rd x");
    assert_eq!(toggled("- ‹a\n- b›", Strong), "- **‹a**\n- **b›**");
    assert_eq!(toggled("‹a`b›", Code), "`` ‹a`b› ``");
    assert_eq!(toggled("`‹a*b*›`", Code), "‹a\\*b\\*›");
    assert_eq!(toggled("`‹a_b›`", Code), "‹a_b›");
    assert_eq!(toggled("**‹a›**b", Emphasis), "***‹a›***b");
    // Beside a letter, a mark can't stand outside a bracket.
    assert_eq!(toggled("a‹(b)›c", Strong), "a‹(**b**)›c");
    assert_eq!(toggled("a‹b›", Strike), "a~~‹b›~~");
}

#[test]
fn links_are_made_changed_and_taken_off() {
    let link = |from: &str, to: &str| {
        let mut desk = Desk::new(from);
        let change = desk.page().link(desk.selection, to).unwrap();
        desk.make(change);
        desk.shown()
    };
    assert_eq!(link("a ‹b c› d", "https://e.f"), "a [‹b c›](https://e.f) d");
    assert_eq!(link("[a|](b)", "c d"), "[a|](<c d>)");
    assert_eq!(link("[a|](b)", ""), "a|");
    assert_eq!(link("x |", "https://e.f"), "x [https://e.f](https://e.f)|");
    assert_eq!(link("**‹a›**", "b"), "**[‹a›](b)**");
    // Typing after one isn't part of it.
    assert_eq!(typed("[a|](b)", " c"), "[a](b) c|");
    assert!(is_address(" https://a.b/c?d "));
    assert!(!is_address("https://a.b and more"));
    assert!(!is_address("javascript:alert(1)"));
}

#[test]
fn lines_become_things_and_words_again() {
    use Block::*;
    let made = |from: &str, block| Desk::new(from).block(block).shown();
    assert_eq!(made("a|", Heading(2)), "## a|");
    assert_eq!(made("## a|", Heading(2)), "a|");
    assert_eq!(made("## a|", Heading(1)), "# a|");
    assert_eq!(made("- a|", Heading(1)), "# a|");
    assert_eq!(made("‹a\nb›", Bullets), "- ‹a\n- b›");
    assert_eq!(made("‹a\n\nb›\n", Numbers), "1. ‹a\n\n2. b›\n");
    assert_eq!(made("- a\n- b|", Text), "- a\n\nb|");
    assert_eq!(made("* a\nb|", Bullets), "* a\n* b|");
    assert_eq!(made("- a|", Tasks), "- [ ] a|");
    assert_eq!(made("- [x] a|", Bullets), "- a|");
    assert_eq!(made("1. a\nb|", Numbers), "1. a\n2. b|");
    assert_eq!(made("a|\nb", Bullets), "- a|\n\nb");
    // What is in an item stays in it.
    assert_eq!(made("- a|\n  - b", Numbers), "1. a|\n   - b");
    assert_eq!(made("‹a\nb›", Quote), "> ‹a\n> b›");
    assert_eq!(made("> a\n> b|", Quote), "> a\n\nb|");
    assert_eq!(made("a|\nb", Quote), "> a|\n\nb");
    assert_eq!(made("> a|", Bullets), "> - a|");
    assert_eq!(made("|", Code), "```\n|\n```");
    assert_eq!(made("a|", Code), "```\na|\n```");
    assert_eq!(made("```\na|\n```\nb", Code), "a|\nb");
    assert_eq!(made("‹a\n```\nb›", Code), "````\n‹a\n```\nb›\n````");
    assert_eq!(made("a\r\nb|", Quote), "a\r\n> b|");
}

#[test]
fn return_goes_on_with_a_list_and_ends_it() {
    assert_eq!(typed("- a|", "\n"), "- a\n- |");
    assert_eq!(typed("- a|", "\n\n"), "- a\n\n|");
    assert_eq!(typed("- a|", "\nb"), "- a\n- b|");
    assert_eq!(typed("9. a|", "\n"), "9. a\n10. |");
    assert_eq!(typed("1. a\n1. b|", "\n"), "1. a\n1. b\n1. |");
    assert_eq!(typed("- [x] a|", "\n"), "- [x] a\n- [ ] |");
    assert_eq!(typed("> a|", "\n"), "> a\n> |");
    assert_eq!(typed("> a|", "\n\n"), "> a\n\n|");
    assert_eq!(typed("- a\n  - b|", "\n\n"), "- a\n  - b\n- |");
    assert_eq!(typed("# a|", "\nb"), "# a\nb|");
    assert_eq!(typed("- **a| b**", "\n"), "- **a**\n- | **b**");
    assert_eq!(typed("a\r\n- b|", "\n"), "a\r\n- b\r\n- |");
    assert_eq!(typed("```\n  a|\n```", "\n"), "```\n  a\n  |\n```");
    // Out of the code from an empty last line.
    assert_eq!(typed("```\na|\n```", "\n\n"), "```\na\n```\n|");
    assert_eq!(typed("```\na\n```|", "b"), "```\na\n```\nb|");
}

#[test]
fn backspace_at_the_start_of_a_line_makes_it_words() {
    let back = |from: &str| Desk::new(from).backspace().shown();
    assert_eq!(back("# |a"), "|a");
    assert_eq!(back("- |a"), "|a");
    assert_eq!(back("- a\n  - |b"), "- a\n- |b");
    assert_eq!(back("> |a"), "|a");
    assert_eq!(back("a\n|b"), "a|b");
    assert_eq!(back("**a**\n|b"), "**a|**b");
    assert_eq!(back("a\n\n---\n|b"), "a\n\n|b");
    assert_eq!(back("a\n\n---|\nb"), "a\n\n|\nb");
    assert_eq!(back("```\n|a\n```"), "|a");
    assert_eq!(back("```\na\n```\n|"), "```\na|\n```");
    assert_eq!(back("```\na\n```\n|b"), "```\na|\n```\nb");
}

#[test]
fn a_block_of_code_never_keeps_one_fence() {
    let back = |from: &str| Desk::new(from).backspace().shown();
    assert_eq!(back("x‹y\n```\na›b\nc\n```\nd"), "x|b\nc\nd");
    assert_eq!(back("```\na‹b\n```\nc›d"), "```\na\n```\n|d");
    assert_eq!(back("a‹b\n```\nc\n```\nd›e"), "a|e");
    assert_eq!(back("```\n‹a\nb›\n```"), "```\n|\n```");
}

#[test]
fn items_move_in_and_out_with_all_that_is_in_them() {
    let moved = |from: &str, out| {
        let mut desk = Desk::new(from);
        let change = desk.page().indent(desk.selection, out)?;
        desk.make(change);
        Some(desk.shown())
    };
    let some = |text: &str| Some(text.to_owned());
    assert_eq!(moved("- a\n- b|", false), some("- a\n  - b|"));
    assert_eq!(moved("- a\n  - b|", true), some("- a\n- b|"));
    assert_eq!(moved("1. a\n2. b|", false), some("1. a\n   1. b|"));
    assert_eq!(moved("1. a\n   1. b|", true), some("1. a\n2. b|"));
    assert_eq!(
        moved("- a\n- b|\n  - c", false),
        some("- a\n  - b|\n    - c")
    );
    assert_eq!(moved("- a\n- ‹b\n- c›", false), some("- a\n  - ‹b\n  - c›"));
    assert_eq!(moved("> - a\n> - b|", false), some("> - a\n>   - b|"));
    assert_eq!(moved("- a|", false), None);
    assert_eq!(moved("- a|", true), None);
    assert_eq!(moved("- a\n  - b|", false), None);
    assert_eq!(moved("a|", false), None);
}

#[test]
fn a_task_is_ticked_in_place() {
    let mut desk = Desk::new("- [ ] a|\n- [X] b");
    let change = desk.page().tick(0, desk.selection).unwrap();
    assert_eq!((change.range.clone(), change.text.as_str()), (3..4, "x"));
    desk.make(change);
    let change = desk.page().tick(1, desk.selection).unwrap();
    desk.make(change);
    assert_eq!(desk.shown(), "- [x] a|\n- [ ] b");
    assert_eq!(Desk::new("- a|").page().tick(0, Selection::caret(0)), None);
}

proptest! {
    /// Read as letters and written back, a note is the same to the byte.
    #[test]
    fn letters_are_written_back_as_they_were(text in crate::markdown::any_note()) {
        let marks = highlight(&text);
        let buffer = Buffer::new(Rope::from(text.as_str()));
        let page = Page { buffer: &buffer, marks: &marks, fields: false };
        let region = Region::read(page, 0, buffer.line_count() - 1, true);
        prop_assert_eq!(region.write().0, text);
    }

    /// Whatever is done anywhere, one undo brings every byte back, and only
    /// letters that were in the way are gone.
    #[test]
    fn everything_is_undone_in_one_step(
        text in crate::markdown::any_note(), a in 0usize..80, b in 0usize..80, what in 0usize..41,
    ) {
        let buffer = Buffer::new(Rope::from(text.as_str()));
        let selection = Selection { anchor: buffer.snap(a), head: buffer.snap(b) };
        let mut desk = Desk {
            marks: highlight(&text), buffer, selection, style: None, bars: false,
        };
        let page = desk.page();
        let range = selection.range();
        let blocks = [
            Block::Text, Block::Heading(2), Block::Bullets, Block::Numbers,
            Block::Tasks, Block::Quote, Block::Code,
        ];
        let kinds = [Kind::Strong, Kind::Emphasis, Kind::Strike, Kind::Code];
        let change = match what {
            0..7 => Some(page.set_block(selection, blocks[what])),
            7..11 => page.toggle(selection, kinds[what - 7]),
            11 => page.link(selection, "https://a.b/(c)"),
            12 => page.indent(selection, false),
            13 => page.indent(selection, true),
            14 => page.backspace(selection.head),
            15 => page.delete(selection.head),
            16 => Some(page.new_line(selection)),
            17 => Some(page.write(range.clone(), "-", None)),
            18 => Some(page.write(range.clone(), "", None)),
            19 => Some(page.write(range.clone(), " ", None)),
            20 => Some(page.write(range.clone(), "x", Some(&[Kind::Strong]))),
            21 => Some(page.insert_rule(selection)),
            22 => Some(page.insert_table(selection, 2, 2)),
            23 => page.insert_footnote(selection),
            24 => Some(page.insert_picture(selection, "a", "b c.png")),
            25 => Some(page.set_block(selection, Block::Box(BoxKind::Tip))),
            26 => page.edit_table(selection, TableEdit::RowAbove),
            27 => page.edit_table(selection, TableEdit::RowBelow),
            28 => page.edit_table(selection, TableEdit::ColumnBefore),
            29 => page.edit_table(selection, TableEdit::ColumnAfter),
            30 => page.edit_table(selection, TableEdit::Align(Align::Center)),
            31 => page.edit_table(selection, TableEdit::DeleteRow),
            32 => page.edit_table(selection, TableEdit::DeleteColumn),
            33 => page.edit_table(selection, TableEdit::DeleteTable),
            34 => Some(page.write(range.clone(), "a\n|b", None)),
            35 => Some(page.write(range.clone(), "-", None)),
            _ => Some(page.write(range.clone(), "ế", None)),
        };
        if let Some(change) = change {
            let len = text.len() - change.range.len() + change.text.len();
            prop_assert!(change.selection.range().end <= len);
            prop_assert!(change.landed.end <= len);
            desk.make(change);
            desk.buffer.undo();
            prop_assert_eq!(desk.buffer.rope().to_string(), text);
        }
    }

    /// A style put on a word shows no marks, and taken off leaves the note as
    /// it was.
    #[test]
    fn a_style_on_a_word_leaves_the_words_alone(
        words in "[a-c]{1,3}( [a-cế.,]{1,3}){1,6}", a in 0usize..30, b in 0usize..30, kind in 0usize..4,
    ) {
        let kind = [Kind::Strong, Kind::Emphasis, Kind::Strike, Kind::Code][kind];
        let buffer = Buffer::new(Rope::from(words.as_str()));
        let selection = Selection { anchor: buffer.snap(a), head: buffer.snap(b) };
        if selection.is_empty() { return Ok(()) }
        let mut desk = Desk { marks: highlight(&words), buffer, selection, style: None, bars: false };
        let Some(change) = desk.page().toggle(selection, kind) else { return Ok(()) };
        desk.make(change);
        prop_assert_eq!(desk.page().shown(0), words.clone());
    }

    /// Typing in the formatted view never brings out a mark.
    #[test]
    fn typing_words_never_shows_marks(
        text in "(a|b |\\*\\*c d\\*\\* |\\*e\\* |`f` | ){1,8}", at in 0usize..40, new in "[xế ]{1,6}",
    ) {
        let mut desk = Desk::new(&format!("|{text}"));
        let before = desk.page().shown(0);
        prop_assume!(!before.contains(['*', '`']));
        desk.selection = Selection::caret(desk.page().settle(desk.buffer.snap(at)));
        let desk = desk.typed(&new);
        let after = desk.page().shown(0);
        prop_assert!(!after.contains(['*', '`']), "{:?}", desk.shown());
        prop_assert_eq!(after.trim(), after.trim_matches(['*', '`', ' ']));
        prop_assert!(after.len() <= before.len() + new.len());
    }
}

#[test]
fn three_dashes_are_a_line_wherever_they_are_typed() {
    assert_eq!(typed("|", "---"), "---|");
    assert_eq!(typed("words|", "\n---"), "words\n\n---|");
    assert_eq!(typed("> words|", "\n---"), "> words\n>\n> ---|");
    assert_eq!(typed("words|", "\n---\nmore"), "words\n\n---\nmore|");
    // The other line under words is only ever meant.
    assert_eq!(typed("words|", "\n==="), "words\n===|");
    // Nothing above it to be a heading.
    assert_eq!(typed("# a|", "\n---"), "# a\n---|");
    let desk = Desk::new("a|").typed("\n---");
    assert_eq!(desk.page().line(2).kind, LineKind::Rule);
}

#[test]
fn a_heading_with_a_line_under_it_is_one_thing() {
    assert_eq!(typed("One| two\n===\nb", "\n"), "One\n===\n| two\nb");
    assert_eq!(typed("One|\n---\nb", "\nx"), "One\n---\nx|\nb");
    let block = |from: &str, block| Desk::new(from).block(block).shown();
    assert_eq!(block("One|\n===\nb", Block::Text), "One|\nb");
    assert_eq!(block("One|\n---\nb", Block::Heading(3)), "### One|\nb");
    assert_eq!(Desk::new("|One\n===\nb").backspace().shown(), "|One\nb");
    // Without its last letter, nothing is left of it.
    assert_eq!(Desk::new("O|\n===\nb").backspace().shown(), "|\nb");
}

#[test]
fn a_box_is_put_on_and_taken_off() {
    let set = |from: &str, kind| Desk::new(from).block(Block::Box(kind)).shown();
    assert_eq!(set("a|", BoxKind::Note), "> [!NOTE]\n> a|");
    assert_eq!(set("> a|", BoxKind::Tip), "> [!TIP]\n> a|");
    assert_eq!(
        set("> [!TIP]\n> a|", BoxKind::Warning),
        "> [!WARNING]\n> a|"
    );
    assert_eq!(set("> [!TIP]\n> a|\n> b", BoxKind::Tip), "a|\nb");
}

#[test]
fn a_sign_goes_whole() {
    assert_eq!(Desk::new("a &copy;|b").backspace().shown(), "a |b");
    assert_eq!(typed("a &copy;|b", "x"), "a &copy;x|b");
    assert_eq!(
        Desk::new("a[^1]|\n\n[^1]: b").backspace().shown(),
        "a|\n\n[^1]: b"
    );
    assert_eq!(Desk::new("a <b>b|</b>").backspace().shown(), "a |");
    assert_eq!(typed("<u>a|</u> b", "c"), "<u>ac|</u> b");
}

#[test]
fn a_selection_can_start_inside_a_long_mark() {
    let text = "- **[[b|c]]\n\n| a | b |\n|---|--:|\n| c | d |";
    let at = text.find("b|c").unwrap();
    let mut desk = Desk::new(&format!("|{text}"));
    desk.selection = Selection {
        anchor: at,
        head: at + 7,
    };
    let change = desk.page().new_line(desk.selection);
    desk.make(change);
    desk.buffer.undo();
    assert_eq!(desk.buffer.rope().to_string(), text);
}

#[test]
fn spaces_before_words_never_make_code_of_them() {
    assert_eq!(typed("|words", "      "), "   |words");
}

#[test]
fn delete_never_joins_a_fence_to_the_words_before() {
    let desk = Desk::new("words|\n```\ncode\n```\n");
    let change = desk.page().delete(desk.selection.head);
    assert_eq!(
        change.map(|it| (it.range, it.text)),
        Some((5..5, String::new()))
    );
}
