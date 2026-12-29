//! The formatted view: writing without seeing Markdown.

use super::tests::{State, note};
use super::*;
use gpui::{Entity, EntityInputHandler, Modifiers, TestAppContext, VisualTestContext};
use layout::Sign;
use notanib_core::format::Block;

fn formatted<'a>(
    text: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<Editor>, &'a mut VisualTestContext) {
    // `|` is the caret, if there is one.
    let caret = text.find('|');
    let (editor, cx) = note(&text.replacen('|', "", 1), cx);
    editor.update(cx, |editor, cx| {
        editor.set_formatted(true, cx);
        editor.selection = Selection::caret(caret.unwrap_or(0));
    });
    cx.run_until_parked();
    (editor, cx)
}

/// What is on the page, with the signs beside each line.
fn page(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> String {
    cx.run_until_parked();
    editor.read_with(cx, |editor, _| {
        let frame = editor.frame.borrow().clone().unwrap();
        let lines = frame.lines.iter().map(|(_, line)| {
            let sign = match line.formatted.as_ref().unwrap().sign {
                Some(Sign::Bullet(depth)) => format!("({depth}) "),
                Some(Sign::Task(true)) => "(x) ".into(),
                Some(Sign::Task(false)) => "( ) ".into(),
                Some(Sign::Rule) => "---".into(),
                Some(Sign::Picture(_)) => "[picture]".into(),
                None => match &line.marker {
                    Some(marker) => format!("({}) ", marker.text),
                    None => String::new(),
                },
            };
            let rows: String = (0..line.rows.len()).map(|row| line.shown(row)).collect();
            sign + &rows
        });
        lines.collect::<Vec<_>>().join("\n")
    })
}

fn key(key: &str) -> String {
    let main = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    format!("{main}-{key}")
}

#[gpui::test]
fn shows_no_marks(cx: &mut TestAppContext) {
    let text = "# Title\n\nSome **bold**, *slanted*, ~~old~~ and `code`, and a \
                [link](https://example.com).\n\n- one\n  - two\n- [ ] three\n- [x] four\n\n\
                3. five\n4. six\n\n> said\n\n---\n\n```rust\nlet a = **b**;\n```";
    let (editor, cx) = formatted(text, cx);
    assert_eq!(
        page(&editor, cx),
        "Title\n\nSome bold, slanted, old and code, and a link.\n\n(1) one\n(2) two\n\
         ( ) three\n(x) four\n\n(3.) five\n(4.) six\n\nsaid\n\n---\n\n(rust) \nlet a = **b**;\n"
    );
    editor.read_with(cx, |editor, _| assert_eq!(editor.text().to_string(), text));
}

#[gpui::test]
fn someone_without_markdown_can_write(cx: &mut TestAppContext) {
    let (editor, cx) = formatted("", cx);
    cx.dispatch_action(Heading1);
    cx.simulate_input("Shopping");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("We need ");
    cx.simulate_keystrokes(&key("b"));
    cx.simulate_input("fresh bread");
    cx.simulate_keystrokes(&key("b"));
    cx.simulate_input(" today.");
    cx.simulate_keystrokes("enter");
    cx.dispatch_action(BulletedList);
    cx.simulate_input("milk");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("eggs");
    cx.simulate_keystrokes("enter tab");
    cx.simulate_input("six");
    cx.simulate_keystrokes("enter enter enter");
    cx.simulate_input("Done");
    assert_eq!(
        page(&editor, cx),
        "Shopping\nWe need fresh bread today.\n(1) milk\n(1) eggs\n(2) six\n\nDone"
    );
    assert_eq!(
        editor.shown(cx),
        "# Shopping\nWe need **fresh bread** today.\n- milk\n- eggs\n  - six\n\nDone|"
    );
}

#[gpui::test]
fn someone_with_markdown_can_type_it(cx: &mut TestAppContext) {
    let (editor, cx) = formatted("", cx);
    for (line, enter) in [
        ("## Plan", "enter"),
        ("a **b** c", "enter"),
        ("- [ ] one", "enter"),
        ("two", "enter enter"),
        ("1. x", "enter"),
        ("y", "enter enter"),
    ] {
        cx.simulate_input(line);
        cx.simulate_keystrokes(enter);
    }
    assert_eq!(
        page(&editor, cx),
        "Plan\na b c\n( ) one\n( ) two\n\n(1.) x\n(2.) y\n\n"
    );
    editor.read_with(cx, |editor, _| {
        assert_eq!(
            editor.text().to_string(),
            "## Plan\na **b** c\n- [ ] one\n- [ ] two\n\n1. x\n2. y\n\n"
        );
    });
}

#[gpui::test]
fn the_caret_goes_letter_by_letter_over_what_is_shown(cx: &mut TestAppContext) {
    let text = "a **b** [c](d.e)\n- f\n\n```\ng\n```\nh";
    let (editor, cx) = formatted(text, cx);
    let shown = "a b c\nf\n\ng\nh";
    let mut stops = vec![0];
    for _ in 1..=shown.len() {
        cx.simulate_keystrokes("right");
        stops.push(editor.read_with(cx, |editor, _| editor.selection.head));
    }
    assert!(stops.is_sorted_by(|a, b| a < b), "{stops:?}");
    assert_eq!(stops.last(), Some(&text.len()));
    cx.simulate_keystrokes("right");
    assert_eq!(editor.shown(cx), format!("{text}|"));
    for stop in stops.iter().rev().skip(1) {
        cx.simulate_keystrokes("left");
        assert_eq!(
            editor.read_with(cx, |editor, _| editor.selection.head),
            *stop
        );
    }
}

#[gpui::test]
fn up_and_down_pass_over_the_lines_around_code(cx: &mut TestAppContext) {
    let (editor, cx) = formatted("|a\n```\nb\nc\n```\nd", cx);
    page(&editor, cx);
    for shown in [
        "a\n```\n|b\nc\n```\nd",
        "a\n```\nb\n|c\n```\nd",
        "a\n```\nb\nc\n```\n|d",
    ] {
        cx.simulate_keystrokes("down");
        assert_eq!(editor.shown(cx), shown);
    }
    cx.simulate_keystrokes("up up up");
    assert_eq!(editor.shown(cx), "|a\n```\nb\nc\n```\nd");
}

#[gpui::test]
fn every_click_lands_where_the_caret_can_be(cx: &mut TestAppContext) {
    let text = "# T\n\n- a **bold** word and `code` in [a link](https://example.com) that goes on \
                for long enough to need another row on the page, **with more** at its end\n\
                1. b\n> c\n---\n```\nd\n```\n";
    let (editor, cx) = formatted(text, cx);
    page(&editor, cx);
    editor.update_in(cx, |editor, _, _| {
        let frame = editor.frame.borrow().clone().unwrap();
        for y in (0..900).step_by(7) {
            for x in (0..1200).step_by(5) {
                let at = point(px(x as f32), px(y as f32));
                let Some((offset, upstream)) = frame.offset_at(at) else {
                    continue;
                };
                let settled = editor.settled(offset);
                assert_eq!(editor.settled(settled), settled);
                // Drawing the caret there and asking again gives the same place.
                let caret = frame.caret_bounds(settled, upstream).unwrap();
                let (again, _) = frame.offset_at(caret.center()).unwrap();
                assert_eq!(editor.settled(again), settled, "{at:?}");
            }
        }
    });
}

#[gpui::test]
fn switching_changes_nothing_but_the_view(cx: &mut TestAppContext) {
    let text: String = (0..200)
        .map(|n| {
            format!("## Part {n}\n\nSome **bold** words and a [link](https://a.example/{n}).\n\n")
        })
        .collect();
    let at = text.find("link](https://a.example/90").unwrap();
    let (editor, cx) = formatted(&text, cx);
    editor.update_in(cx, |editor, window, cx| {
        editor.select(Selection::caret(at), false, window, cx);
        editor.reveal(cx);
    });
    page(&editor, cx);
    cx.simulate_input("new ");
    page(&editor, cx);
    let top = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        editor.read_with(cx, |editor, _| {
            let frame = editor.frame.borrow().clone().unwrap();
            frame.caret(editor.selection.head, false).unwrap().origin.y
        })
    };
    let before = (editor.shown(cx), top(cx));
    for formatted in [false, true, false, true] {
        editor.update(cx, |editor, cx| editor.set_formatted(formatted, cx));
        let after = (editor.shown(cx), top(cx));
        assert_eq!(after.0, before.0);
        assert!((after.1 - before.1).abs() < px(1.), "{after:?} {before:?}");
    }
    // The same history, whichever view an edit was made in.
    editor.update(cx, |editor, cx| editor.set_formatted(false, cx));
    cx.simulate_keystrokes(&key("z"));
    editor.read_with(cx, |editor, _| assert_eq!(editor.text().to_string(), text));
    editor.update(cx, |editor, cx| editor.set_formatted(true, cx));
    cx.simulate_keystrokes(&key("shift-z"));
    assert_eq!(editor.shown(cx), before.0);
}

#[gpui::test]
fn a_style_is_one_step_to_undo(cx: &mut TestAppContext) {
    let (editor, cx) = formatted("one tw|o three", cx);
    for (action, marked) in [
        ("b", "one **tw|o** three"),
        ("i", "one *tw|o* three"),
        ("shift-x", "one ~~tw|o~~ three"),
    ] {
        cx.simulate_keystrokes(&key(action));
        assert_eq!(editor.shown(cx), marked);
        cx.simulate_keystrokes(&key("z"));
        assert_eq!(editor.shown(cx), "one tw|o three");
    }
}

#[gpui::test]
fn bold_goes_on_until_it_is_turned_off(cx: &mut TestAppContext) {
    let (editor, cx) = formatted("", cx);
    cx.simulate_keystrokes(&key("b"));
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.styles().kinds, [Kind::Strong]);
    });
    cx.simulate_input("one two");
    cx.simulate_keystrokes(&key("b"));
    cx.simulate_input(" three");
    assert_eq!(editor.shown(cx), "**one two** three|");
    // Word by word, as anywhere else.
    for left in ["**one two** |", "**one two|**", "**one** |"] {
        cx.simulate_keystrokes(&key("z"));
        assert_eq!(editor.shown(cx), left);
    }
}

#[gpui::test]
fn in_source_a_style_shows_its_marks(cx: &mut TestAppContext) {
    let (editor, cx) = note("", cx);
    cx.simulate_keystrokes(&key("b"));
    assert_eq!(editor.shown(cx), "**|**");
    cx.simulate_input("one");
    cx.simulate_keystrokes(&key("b"));
    assert_eq!(editor.shown(cx), "**one**|");
    cx.simulate_input(" ");
    cx.simulate_keystrokes(&key("i"));
    cx.simulate_keystrokes(&key("i"));
    assert_eq!(editor.shown(cx), "**one** |");
}

#[gpui::test]
fn a_box_is_ticked_with_a_click(cx: &mut TestAppContext) {
    let (editor, cx) = formatted("|note\n\n- [ ] one\n- [ ] two", cx);
    page(&editor, cx);
    let at = editor.read_with(cx, |editor, _| {
        let frame = editor.frame.borrow().clone().unwrap();
        let top = frame.lines[3].0;
        (0..400)
            .map(|x| frame.bounds.origin + point(px(x as f32 * 3.), top + px(14.)))
            .find(|at| frame.task_at(*at) == Some(3))
            .unwrap()
    });
    cx.simulate_click(at, Modifiers::default());
    assert_eq!(editor.shown(cx), "|note\n\n- [ ] one\n- [x] two");
    cx.simulate_click(at, Modifiers::default());
    assert_eq!(editor.shown(cx), "|note\n\n- [ ] one\n- [ ] two");
    cx.simulate_keystrokes("down down");
    cx.simulate_keystrokes(&key("enter"));
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.text().to_string(), "note\n\n- [x] one\n- [ ] two");
    });
}

#[gpui::test]
fn copies_words_and_keeps_their_style_here(cx: &mut TestAppContext) {
    let (editor, cx) = formatted("a **bold** word", cx);
    cx.simulate_keystrokes(&key("a"));
    cx.simulate_keystrokes(&key("c"));
    let copied = cx.read_from_clipboard().unwrap();
    assert_eq!(copied.text().unwrap(), "a bold word");
    cx.simulate_keystrokes("right enter");
    cx.simulate_keystrokes(&key("v"));
    assert_eq!(editor.shown(cx), "a **bold** word\na **bold** word|");
    editor.update(cx, |editor, cx| editor.set_formatted(false, cx));
    cx.simulate_keystrokes(&key("a"));
    cx.simulate_keystrokes(&key("c"));
    let copied = cx.read_from_clipboard().unwrap();
    assert_eq!(copied.text().unwrap(), "a **bold** word\na **bold** word");
}

#[gpui::test]
fn an_address_over_words_makes_a_link(cx: &mut TestAppContext) {
    let (editor, cx) = formatted("|here", cx);
    cx.write_to_clipboard(gpui::ClipboardItem::new_string("https://a.example".into()));
    cx.simulate_keystrokes("alt-shift-right");
    cx.simulate_keystrokes(&key("v"));
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.text().to_string(), "[here](https://a.example)");
        assert_eq!(editor.link_address(), "https://a.example");
        // Nothing but the web and mail is opened from a note.
        assert_eq!(editor.web_link(2).as_deref(), Some("https://a.example"));
    });
    let (editor, cx) = formatted("[x](file:///etc/passwd)", cx);
    editor.read_with(cx, |editor, _| assert_eq!(editor.web_link(1), None));
}

#[gpui::test]
fn finds_words_across_marks_and_never_in_them(cx: &mut TestAppContext) {
    let (editor, cx) = formatted("a **bold** move to [here](https://bold.example)", cx);
    let count = |words: &str, cx: &mut VisualTestContext| {
        editor.update(cx, |editor, cx| {
            editor.find(notanib_core::fold::Query::new(words), None, cx);
            editor.found().unwrap().1
        })
    };
    assert_eq!(count("bold move", cx), 1);
    assert_eq!(count("bold", cx), 1);
    assert_eq!(count("example", cx), 0);
    editor.update(cx, |editor, cx| editor.set_formatted(false, cx));
    assert_eq!(count("bold", cx), 2);
}

#[gpui::test]
fn input_methods_work_beside_marks(cx: &mut TestAppContext) {
    let (editor, cx) = formatted("**vi|**", cx);
    editor.update_in(cx, |editor, window, cx| {
        for text in ["e", "ê", "êt", "ệt"] {
            let end = Some(text.encode_utf16().count());
            let end = end.map(|end| end..end);
            editor.replace_and_mark_text_in_range(None, text, end, window, cx);
        }
        editor.replace_text_in_range(None, "ệt", window, cx);
    });
    assert_eq!(editor.shown(cx), "**việt|**");
    assert_eq!(page(&editor, cx), "việt");
    cx.simulate_keystrokes(&key("z"));
    assert_eq!(editor.shown(cx), "**vi|**");
    // And with a style that has no letters yet.
    let (editor, cx) = formatted("a |", cx);
    cx.simulate_keystrokes(&key("b"));
    editor.update_in(cx, |editor, window, cx| {
        for text in ["o", "ô", "ôn"] {
            let end = text.encode_utf16().count();
            editor.replace_and_mark_text_in_range(None, text, Some(end..end), window, cx);
        }
        editor.unmark_text(window, cx);
    });
    assert_eq!(editor.shown(cx), "a **ôn|**");
}

#[gpui::test]
fn a_reader_is_told_what_the_signs_say(cx: &mut TestAppContext) {
    let (editor, cx) = formatted("- [x] one **two**\n1. three\n\n---", cx);
    page(&editor, cx);
    editor.read_with(cx, |editor, _| {
        let frame = editor.frame.borrow().clone().unwrap();
        let spoken = |line: usize| {
            let line = &frame.lines[line].1;
            let spoken = line.formatted.as_ref().unwrap().spoken.clone();
            format!("{}{}", spoken.unwrap_or_default(), line.shown(0))
        };
        assert_eq!(spoken(0), "Done: one two");
        assert_eq!(spoken(1), "1. three");
        assert_eq!(spoken(3), "Divider");
    });
}

/// Keys pressed at random never leave the caret among hidden marks, and undo
/// goes all the way back.
#[gpui::test]
fn any_keys_can_be_undone(cx: &mut TestAppContext) {
    // More of them: SEED=31 and up, thirty at a time.
    let first = std::env::var("SEED").map_or(1, |it| it.parse().unwrap());
    for seed in first..first + 30 {
        press_any_keys(seed, cx);
    }
}

fn press_any_keys(seed: u64, cx: &mut TestAppContext) {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut pick = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 33) as usize % below
    };
    let text = "# T\n\na **b c** d [e](f) `g`\n\n- h\n  - i\n1. j\n\n> k\n\n```\nl\n```\n\n- [ ] m\n\n\
         | n | o |\n|---|--:|\n| p | **q** |\n\nr[^s] <u>t</u>&amp;\n\nu\n---\n\n---\n\n\
         > [!TIP]\n> v\n\n![w](x.png)\n\n[^s]: y\n";
    let (editor, cx) = formatted("", cx);
    editor.update(cx, |editor, cx| {
        editor.buffer = Buffer::new(Rope::from(text));
        editor.parse(cx);
    });
    let keys = [
        "left",
        "right",
        "up",
        "down",
        "backspace",
        "delete",
        "enter",
        "tab",
        "shift-tab",
        "space",
        "x",
        "y",
        "*",
        "-",
        "#",
        "`",
        "shift-left",
        "shift-right",
        "shift-down",
        "shift-up",
        "home",
        "end",
    ];
    for _ in 0..120 {
        match pick(46) {
            0 => cx.simulate_keystrokes(&key("b")),
            1 => cx.simulate_keystrokes(&key("i")),
            2 => cx.dispatch_action(BulletedList),
            3 => cx.dispatch_action(Quote),
            4 => cx.dispatch_action(CodeBlock),
            5 => cx.dispatch_action(TickTask),
            6 => cx.dispatch_action(Heading2),
            7 => cx.simulate_keystrokes(&key("z")),
            8 => cx.dispatch_action(InsertTable),
            9 => cx.dispatch_action(InsertLine),
            10 => cx.dispatch_action(InsertFootnote),
            11 => cx.dispatch_action(RowAbove),
            12 => cx.dispatch_action(ColumnAfter),
            13 => cx.dispatch_action(DeleteRow),
            14 => cx.dispatch_action(DeleteColumn),
            15 => cx.dispatch_action(AlignCenter),
            16 => cx.dispatch_action(TipBox),
            17 => cx.dispatch_action(Highlight),
            18 => cx.dispatch_action(Superscript),
            _ => {
                let key = keys[pick(keys.len())];
                match key {
                    "*" | "-" | "#" | "`" | "x" | "y" => cx.simulate_input(key),
                    "space" => cx.simulate_input(" "),
                    key => cx.simulate_keystrokes(key),
                }
            }
        }
        cx.run_until_parked();
        editor.read_with(cx, |editor, _| {
            let head = editor.selection.head;
            assert_eq!(editor.buffer.snap(head), head);
            let _ = editor.styles();
        });
    }
    for _ in 0..200 {
        cx.simulate_keystrokes(&key("z"));
    }
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.text().to_string(), text, "{seed}")
    });
}

#[gpui::test]
fn the_bar_hears_of_every_change_of_style(cx: &mut TestAppContext) {
    let (editor, cx) = formatted("|# a\nb **c**\n- d", cx);
    let mut seen = Vec::new();
    for _ in 0..7 {
        let styles = editor.read_with(cx, |editor, _| editor.styles());
        seen.push((styles.block, styles.kinds.len()));
        cx.simulate_keystrokes("right");
    }
    seen.dedup();
    let text = Block::Text;
    let expected = [
        (Block::Heading(1), 0),
        (text, 0),
        (text, 1),
        (Block::Bullets, 0),
    ];
    assert_eq!(seen, expected);
}

const TABLE: &str =
    "Before\n\n| Item | Count |\n|:-----|------:|\n| Pen | 2 |\n| Ink | 14 |\n\nAfter";

/// The line, by its number, and what each of its rows says.
fn rows(editor: &Entity<Editor>, line: usize, cx: &mut VisualTestContext) -> Vec<String> {
    editor.read_with(cx, |editor, _| {
        let frame = editor.frame.borrow().clone().unwrap();
        let (_, line) = frame.lines.iter().find(|it| it.1.number == line).unwrap();
        (0..line.rows.len())
            .map(|row| line.shown(row).to_owned())
            .collect()
    })
}

#[gpui::test]
fn shows_the_rest_of_markdown(cx: &mut TestAppContext) {
    let text = "Title\n===\n\nCopy &copy; a<br>b, H<sub>2</sub>O[^n]\n\n---\n\n> [!TIP]\n> early\n\n\
                [^n]: said\n\n![a](https://a.b/c.png)";
    let (editor, cx) = formatted(text, cx);
    assert_eq!(
        page(&editor, cx),
        "Title\n\n\nCopy \u{a9} a\u{21b5}b, H2O1\n\n---\n\n(Tip) \nearly\n\n(1.) said\n\n[picture]"
    );
    editor.read_with(cx, |editor, _| assert_eq!(editor.text().to_string(), text));
}

#[gpui::test]
fn the_cells_of_a_table_stand_in_columns(cx: &mut TestAppContext) {
    let (editor, cx) = formatted(TABLE, cx);
    assert_eq!(rows(&editor, 4, cx), ["Pen", "2"]);
    editor.read_with(cx, |editor, _| {
        let frame = editor.frame.borrow().clone().unwrap();
        let table: Vec<_> = frame.lines[2..6].iter().map(|(_, line)| line).collect();
        let edges = |line: &Line| line.grid.as_ref().unwrap().edges.clone();
        assert!(table.iter().all(|line| edges(line) == edges(table[0])));
        assert_eq!(table[1].height(), px(0.), "the line under the first row");
        // Numbers on the right end in one place.
        let end = |line: &Line| line.x_of(line.start + line.cells[1].range.end, 1);
        assert!((end(table[2]) - end(table[3])).abs() < px(0.5));
        assert!(end(table[2]) > line_left(table[2]) + px(20.));
    });
}

fn line_left(line: &Line) -> Pixels {
    line.cells[1].left
}

#[gpui::test]
fn the_caret_keeps_to_its_column(cx: &mut TestAppContext) {
    let (editor, cx) = formatted("", cx);
    let end = TABLE.find("14").unwrap() + 2;
    editor.update(cx, |editor, cx| {
        editor.reload(&Rope::from(TABLE), cx);
        editor.selection = Selection::caret(end);
    });
    cx.run_until_parked();
    let at = |cx: &mut VisualTestContext| {
        editor.read_with(cx, |editor, _| {
            let head = editor.selection.head;
            let line = editor.buffer.line_of(head);
            (
                line,
                editor
                    .buffer
                    .slice(editor.buffer.line_range(line).start..head)
                    .into_owned(),
            )
        })
    };
    assert_eq!(at(cx).0, 5);
    cx.simulate_keystrokes("up");
    assert_eq!(at(cx), (4, "| Pen | 2".into()));
    cx.simulate_keystrokes("up");
    assert_eq!(at(cx).0, 2, "over the line that parts them");
    assert!(at(cx).1.starts_with("| Item | "));
    cx.simulate_keystrokes("down down down down");
    assert_eq!(at(cx).0, 7);
}

#[gpui::test]
fn a_click_lands_in_the_cell_under_it(cx: &mut TestAppContext) {
    let (editor, cx) = formatted(TABLE, cx);
    let point = editor.read_with(cx, |editor, _| {
        let frame = editor.frame.borrow().clone().unwrap();
        let (top, line) = &frame.lines[5];
        gpui::point(frame.left + line.cells[1].left + px(1.), *top + px(12.))
    });
    cx.simulate_click(point, Modifiers::none());
    cx.simulate_input("9");
    editor.read_with(cx, |editor, _| {
        assert!(editor.text().to_string().contains("| Ink | 914 |"));
    });
}

#[gpui::test]
fn a_table_is_never_wider_than_the_page(cx: &mut TestAppContext) {
    let long = "a good many words that go on ".repeat(12);
    let text = format!("| a | b |\n|---|---|\n| {long} | {long} |\n| x | y | z | w |");
    let (editor, cx) = formatted(&text, cx);
    editor.read_with(cx, |editor, _| {
        let frame = editor.frame.borrow().clone().unwrap();
        for (_, line) in &frame.lines {
            let edges = &line.grid.as_ref().unwrap().edges;
            assert!(*edges.last().unwrap() <= frame.width + px(1.));
        }
        let tall = &frame.lines[2].1;
        assert!(tall.rows.len() > 4);
        // The cells are beside each other, not below.
        assert!(tall.height() < tall.row_height * tall.rows.len() as f32);
    });
}

#[gpui::test]
fn a_new_line_is_drawn_and_then_rests(cx: &mut TestAppContext) {
    let (editor, cx) = formatted("words\n\n|", cx);
    cx.simulate_input("---");
    editor.read_with(cx, |editor, _| assert!(editor.drawn.is_some()));
    cx.simulate_keystrokes("enter");
    cx.simulate_input("more");
    assert_eq!(page(&editor, cx), "words\n\n---\nmore");
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    editor.read_with(cx, |editor, _| assert!(editor.drawn.is_none()));
}

#[gpui::test]
fn nothing_needs_markdown(cx: &mut TestAppContext) {
    let (editor, cx) = formatted("", cx);
    cx.simulate_input("Shopping");
    cx.dispatch_action(InsertTable);
    cx.simulate_input("Item");
    cx.simulate_keystrokes("tab");
    cx.simulate_input("Cost");
    cx.dispatch_action(DeleteColumn);
    cx.dispatch_action(RowAbove);
    cx.dispatch_action(ScrollToEnd);
    cx.simulate_keystrokes(&key("down"));
    cx.dispatch_action(InsertLine);
    cx.simulate_input("The end");
    cx.dispatch_action(InsertFootnote);
    cx.simulate_input("of it");
    let shown = page(&editor, cx);
    assert!(shown.starts_with("Shopping\n\nItem"), "{shown}");
    assert!(shown.ends_with("---\nThe end1\n\n(1.) of it"), "{shown}");
    for _ in 0..60 {
        cx.simulate_keystrokes(&key("z"));
    }
    editor.read_with(cx, |editor, _| assert_eq!(editor.text().to_string(), ""));
}

#[gpui::test]
fn a_footnote_and_its_number_lead_to_each_other(cx: &mut TestAppContext) {
    let (editor, cx) = formatted("Said[^a] so\n\n[^a]: why", cx);
    let click = |line: usize, at: usize, cx: &mut VisualTestContext| {
        let point = editor.read_with(cx, |editor, _| {
            let frame = editor.frame.borrow().clone().unwrap();
            let (top, line) = &frame.lines[line];
            let x = if at == 0 {
                px(4.)
            } else {
                line.x_of(line.start + at, 0) + px(2.)
            };
            gpui::point(frame.left + x, *top + line.lead + line.row_height / 2.)
        });
        let held = cx.update(|_, cx| Modifiers::secondary_key(cx));
        cx.simulate_click(point, held);
        editor.read_with(cx, |editor, _| editor.selection.head)
    };
    assert_eq!(click(0, 4, cx), 22);
    assert_eq!(click(2, 0, cx), 8);
}

/// Someone who has the symbols on, knowingly or not, gets a line all the same.
#[gpui::test]
fn a_line_is_a_line_with_the_symbols_showing(cx: &mut TestAppContext) {
    let (editor, cx) = formatted("words|", cx);
    editor.update(cx, |editor, cx| editor.set_formatted(false, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    for _ in 0..3 {
        cx.simulate_input("-");
    }
    cx.simulate_keystrokes("enter");
    cx.simulate_input("more");
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.text().to_string(), "words\n\n---\nmore");
        let frame = editor.frame.borrow().clone().unwrap();
        let ruled: Vec<_> = frame.lines.iter().map(|it| it.1.setting.ruled).collect();
        assert_eq!(ruled, [false, false, true, false]);
    });
    // What says something about the note, at its top, is left as typed.
    let (editor, cx) = formatted("|", cx);
    editor.update(cx, |editor, cx| editor.set_formatted(false, cx));
    cx.run_until_parked();
    for line in ["---", "title: a", "---"] {
        for letter in line.chars() {
            cx.simulate_input(&letter.to_string());
        }
        cx.simulate_keystrokes("enter");
    }
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.text().to_string(), "---\ntitle: a\n---\n");
    });
}
