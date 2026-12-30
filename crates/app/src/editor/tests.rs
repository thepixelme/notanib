use super::*;
use crate::config::Settings;
use gpui::{
    Bounds, ClipboardItem, DevicePixels, Entity, EntityInputHandler, Font, FontId, FontMetrics,
    FontRun, GlyphId, Keystroke, LineLayout, Modifiers, PlatformTextSystem, RenderGlyphParams,
    ShapedGlyph, ShapedRun, Size, TestAppContext, TestDispatcher, TextRenderingMode,
    VisualTestContext, point,
};
use notanib_core::fold::Query;
use std::borrow::Cow;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

pub fn note<'a>(
    text: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<Editor>, &'a mut VisualTestContext) {
    cx.update(set_up);
    let text = Rope::from(text);
    let (editor, cx) = cx.add_window_view(|window, cx| Editor::note(text, window, cx));
    cx.update(|window, cx| {
        window.activate_window();
        window.focus(&editor.focus_handle(cx), cx);
    });
    cx.run_until_parked();
    (editor, cx)
}

pub fn set_up(cx: &mut App) {
    cx.set_global(crate::themes::ours());
    cx.set_global(Typography::new(&Settings::default(), 0, cx.text_system()));
    crate::keys::bind(cx);
}

pub trait State {
    /// The text with `|` at the caret, or `<` and `>` around the selection.
    fn shown(&self, cx: &mut VisualTestContext) -> String;
}

impl State for Entity<Editor> {
    fn shown(&self, cx: &mut VisualTestContext) -> String {
        self.read_with(cx, |editor, _| {
            let mut text = editor.buffer.rope().to_string();
            let range = editor.selection.range();
            if range.is_empty() {
                text.insert(range.start, '|');
            } else {
                text.insert(range.end, '>');
                text.insert(range.start, '<');
            }
            text
        })
    }
}

fn main_key(key: &str) -> String {
    let main = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    format!("{main}-{key}")
}

#[gpui::test]
fn types_moves_and_deletes(cx: &mut TestAppContext) {
    let (editor, cx) = note("", cx);
    cx.simulate_input("một hai");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("ba");
    assert_eq!(editor.shown(cx), "một hai\nba|");
    cx.simulate_keystrokes("left left left");
    assert_eq!(editor.shown(cx), "một hai|\nba");
    cx.simulate_keystrokes("shift-left shift-left shift-left");
    assert_eq!(editor.shown(cx), "một <hai>\nba");
    cx.simulate_keystrokes("left");
    assert_eq!(editor.shown(cx), "một |hai\nba");
    cx.simulate_keystrokes("backspace backspace delete");
    assert_eq!(editor.shown(cx), "mộ|ai\nba");
}

#[gpui::test]
fn undo_and_redo_restore_the_caret(cx: &mut TestAppContext) {
    let (editor, cx) = note("start", cx);
    cx.simulate_keystrokes(&main_key("a"));
    cx.simulate_input("new");
    assert_eq!(editor.shown(cx), "new|");
    cx.simulate_keystrokes(&main_key("z"));
    assert_eq!(editor.shown(cx), "<start>");
    cx.simulate_keystrokes(&main_key("shift-z"));
    assert_eq!(editor.shown(cx), "new|");
}

#[gpui::test]
fn cut_copy_and_paste_keep_the_notes_line_endings(cx: &mut TestAppContext) {
    let (editor, cx) = note("a\r\nb", cx);
    cx.write_to_clipboard(ClipboardItem::new_string("x\ny".into()));
    cx.simulate_keystrokes(&main_key("v"));
    assert_eq!(editor.shown(cx), "x\r\ny|a\r\nb");
    cx.simulate_keystrokes(&main_key("a"));
    cx.simulate_keystrokes(&main_key("x"));
    assert_eq!(editor.shown(cx), "|");
    let cut = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(cut.as_deref(), Some("x\r\nya\r\nb"));
}

#[gpui::test]
fn an_input_method_composes_vietnamese_with_marked_text(cx: &mut TestAppContext) {
    let (editor, cx) = note("chữ ", cx);
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.selection = Selection::caret(editor.buffer.len());
            for text in ["v", "vi", "vie", "viê", "viêt", "viết"] {
                let end = text.encode_utf16().count();
                editor.replace_and_mark_text_in_range(None, text, Some(end..end), window, cx);
            }
            assert_eq!(editor.marked_text_range(window, cx), Some(4..8));
            editor.replace_text_in_range(None, "viết", window, cx);
            assert_eq!(editor.marked_text_range(window, cx), None);
        });
    });
    assert_eq!(editor.shown(cx), "chữ viết|");
    cx.simulate_keystrokes(&main_key("z"));
    assert_eq!(editor.shown(cx), "chữ |");
}

#[gpui::test]
fn an_input_method_composes_vietnamese_by_replacing_ranges(cx: &mut TestAppContext) {
    // Others never mark text. They put accents on by replacing what was typed.
    let (editor, cx) = note("", cx);
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            for (range, text) in [
                (None, "v"),
                (None, "i"),
                (None, "e"),
                (Some(2..3), "ê"),
                (None, "t"),
                (Some(2..4), "ết"),
            ] {
                editor.replace_text_in_range(range, text, window, cx);
            }
        });
    });
    assert_eq!(editor.shown(cx), "viết|");
    cx.simulate_keystrokes(&main_key("z"));
    assert_eq!(editor.shown(cx), "|");
}

#[gpui::test]
fn input_method_ranges_count_utf16(cx: &mut TestAppContext) {
    let (editor, cx) = note("👩‍🚀ế!", cx);
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            // The astronaut is five UTF-16 units and ế is one.
            assert_eq!(editor.text_length_utf16(window, cx), Some(7));
            let mut adjusted = None;
            let text = editor.text_for_range(5..6, &mut adjusted, window, cx);
            assert_eq!(text.as_deref(), Some("ế"));
            // A range that splits a character is widened to whole ones.
            editor.text_for_range(1..5, &mut adjusted, window, cx);
            assert_eq!(adjusted, Some(0..5));
            editor.set_selected_text_range(0..5, window, cx);
            editor.replace_text_in_range(None, "", window, cx);
        });
    });
    assert_eq!(editor.shown(cx), "|ế!");
}

#[gpui::test]
fn up_and_down_follow_wrapped_rows_and_keep_the_column(cx: &mut TestAppContext) {
    let long = "word ".repeat(100);
    let (editor, cx) = note(&format!("{long}\nx\n{long}"), cx);
    let rows = cx.update(|window, cx| {
        let editor = editor.read(cx);
        editor.line(0, window, cx).rows.len()
    });
    assert!(rows > 2, "the line should wrap, but has {rows} rows");
    cx.simulate_keystrokes("right right right right right right down");
    let (head, line) = editor.read_with(cx, |e, _| {
        (e.selection.head, e.buffer.line_of(e.selection.head))
    });
    assert_eq!(line, 0);
    assert!(head > 20);
    // Through the short line and out the other side, at the same column.
    for _ in 0..rows {
        cx.simulate_keystrokes("down");
    }
    let start = long.len() + 3;
    let head = editor.read_with(cx, |e, _| e.selection.head);
    assert_eq!(head, start + 6);
    for _ in 0..=rows {
        cx.simulate_keystrokes("up");
    }
    assert_eq!(editor.read_with(cx, |e, _| e.selection.head), 6);
}

#[gpui::test]
fn the_end_of_a_wrapped_row_is_not_the_start_of_the_next(cx: &mut TestAppContext) {
    let (editor, cx) = note(&"word ".repeat(100), cx);
    let (home, end) = if cfg!(target_os = "macos") {
        ("cmd-left", "cmd-right")
    } else {
        ("home", "end")
    };
    cx.simulate_keystrokes(end);
    let first = editor.read_with(cx, |e, _| (e.selection.head, e.upstream));
    assert!(first.0 > 0 && first.1);
    cx.simulate_keystrokes(end);
    assert_eq!(
        editor.read_with(cx, |e, _| (e.selection.head, e.upstream)),
        first
    );
    cx.simulate_keystrokes(home);
    assert_eq!(editor.read_with(cx, |e, _| e.selection.head), 0);
}

#[gpui::test]
fn clicks_select_a_place_a_word_and_a_line(cx: &mut TestAppContext) {
    let (editor, cx) = note("one two\nthree", cx);
    let at = |offset: usize, cx: &mut VisualTestContext| {
        editor.read_with(cx, |e, _| {
            let frame = e.frame.borrow().clone().unwrap();
            let caret = frame.caret_bounds(offset, false).unwrap();
            point(caret.left() + px(1.), caret.center().y)
        })
    };
    let position = at(4, cx);
    cx.simulate_click(position, Modifiers::none());
    assert_eq!(editor.shown(cx), "one |two\nthree");
    let click = |count, cx: &mut VisualTestContext| {
        cx.simulate_event(MouseDownEvent {
            position,
            click_count: count,
            button: gpui::MouseButton::Left,
            ..MouseDownEvent::default()
        });
    };
    click(2, cx);
    assert_eq!(editor.shown(cx), "one <two>\nthree");
    click(3, cx);
    assert_eq!(editor.shown(cx), "<one two\n>three");
    let end = at(10, cx);
    cx.simulate_mouse_down(position, gpui::MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(end, gpui::MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(end, gpui::MouseButton::Left, Modifiers::none());
    assert_eq!(editor.shown(cx), "one <two\nth>ree");
}

#[gpui::test]
fn the_caret_stays_in_view(cx: &mut TestAppContext) {
    let (editor, cx) = note(&"line\n".repeat(500), cx);
    let visible = |cx: &mut VisualTestContext| {
        editor.read_with(cx, |e, _| {
            let frame = e.frame.borrow().clone().unwrap();
            let caret = frame.caret_bounds(e.selection.head, e.upstream);
            caret.is_some_and(|caret| {
                caret.top() >= frame.bounds.top() && caret.bottom() <= frame.bounds.bottom()
            })
        })
    };
    let (end, start) = if cfg!(target_os = "macos") {
        ("cmd-down", "cmd-up")
    } else {
        ("ctrl-end", "ctrl-home")
    };
    cx.simulate_keystrokes(end);
    cx.run_until_parked();
    assert!(visible(cx));
    let page = if cfg!(target_os = "macos") {
        "alt-pageup"
    } else {
        "pageup"
    };
    cx.simulate_keystrokes(&format!("{page} {page} up"));
    cx.run_until_parked();
    assert!(visible(cx));
    cx.simulate_keystrokes(start);
    cx.run_until_parked();
    assert!(visible(cx));
    assert_eq!(editor.read_with(cx, |e, _| e.scroll.line), 0);
}

#[gpui::test]
fn scrolling_stops_at_both_ends(cx: &mut TestAppContext) {
    let (editor, cx) = note(&"line\n".repeat(500), cx);
    let scroll = |by: f32, cx: &mut VisualTestContext| {
        editor.update(cx, |e, cx| e.scroll_by(px(by), cx));
        cx.run_until_parked();
        editor.read_with(cx, |e, _| e.scroll)
    };
    let top = scroll(0., cx);
    assert_eq!(scroll(-500., cx), top);
    let end = scroll(1e7, cx);
    assert!(end.line > 450 && end.line < 500);
    assert_eq!(scroll(500., cx), end);
    // Down and back the same distance is the same place.
    scroll(-1e7, cx);
    scroll(1234., cx);
    assert_eq!(scroll(-1234., cx), top);
}

#[gpui::test]
fn a_reload_above_the_view_does_not_move_it(cx: &mut TestAppContext) {
    let text = "line\n".repeat(500);
    let (editor, cx) = note(&text, cx);
    editor.update(cx, |e, cx| e.scroll_by(px(5000.), cx));
    cx.run_until_parked();
    let before = editor.read_with(cx, |e, _| e.scroll);
    let new = Rope::from(format!("new\nnew\n{text}"));
    editor.update(cx, |e, cx| e.reload(&new, cx));
    cx.run_until_parked();
    let after = editor.read_with(cx, |e, _| e.scroll);
    assert_eq!((after.line, after.offset), (before.line + 2, before.offset));
}

#[gpui::test]
fn a_large_note_is_styled_in_the_background(cx: &mut TestAppContext) {
    let text = "Some **strong** words.\n\n".repeat(10_000);
    let (editor, cx) = note(&text, cx);
    let spans = editor.read_with(cx, |e, _| {
        assert!(e.parsing.is_none());
        e.highlights.spans().len()
    });
    assert_eq!(spans, 30_000);
    cx.simulate_input("*new* ");
    cx.run_until_parked();
    let spans = editor.read_with(cx, |e, _| e.highlights.spans().len());
    assert_eq!(spans, 30_003);
}

#[gpui::test]
fn a_name_field_stays_on_one_line(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.set_global(crate::themes::ours());
        cx.set_global(Typography::new(&Settings::default(), 0, cx.text_system()));
        crate::keys::bind(cx);
    });
    let (editor, cx) = cx.add_window_view(|window, cx| Editor::field("Old", window, cx));
    cx.update(|window, cx| window.focus(&editor.focus_handle(cx), cx));
    cx.write_to_clipboard(ClipboardItem::new_string("two\nlines".into()));
    cx.simulate_keystrokes(&main_key("v"));
    assert_eq!(editor.shown(cx), "two lines|");
}

#[gpui::test]
fn typing_ends_a_drag_and_outlives_a_stale_frame(cx: &mut TestAppContext) {
    // Once, a click whose release went unheard kept selecting what was typed,
    // by offsets from the last frame, until one was past the end.
    let (editor, cx) = note("a longer line", cx);
    let y = drawn(&editor, cx, |frame| frame.lines[0].0 + px(5.));
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            let event = MouseDownEvent {
                position: point(px(700.), y),
                click_count: 1,
                button: gpui::MouseButton::Left,
                ..MouseDownEvent::default()
            };
            // No frame is drawn between these.
            editor.mouse_down(&event, window, cx);
            assert!(editor.selection.head > 1);
            editor.select_all(&SelectAll, window, cx);
            editor.replace_text_in_range(None, "x", window, cx);
            editor.mouse_drag(event.position, window, cx);
            assert_eq!(editor.selection, Selection::caret(1));
            for clicks in 1..=3 {
                let event = MouseDownEvent {
                    click_count: clicks,
                    ..event.clone()
                };
                editor.mouse_down(&event, window, cx);
                editor.mouse_drag(event.position, window, cx);
                assert!(editor.selection.range().end <= 1);
            }
            editor.replace_text_in_range(None, "y", window, cx);
        });
    });
}

#[gpui::test]
fn a_click_that_ends_before_the_next_frame_is_only_a_click(cx: &mut TestAppContext) {
    let (editor, cx) = note("one two", cx);
    let position = point(px(700.), px(60.));
    cx.update(|window, cx| {
        for event in [
            gpui::PlatformInput::MouseDown(MouseDownEvent {
                position,
                click_count: 1,
                button: gpui::MouseButton::Left,
                ..MouseDownEvent::default()
            }),
            gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                position,
                button: gpui::MouseButton::Left,
                ..gpui::MouseUpEvent::default()
            }),
        ] {
            window.dispatch_event(event, cx);
        }
    });
    assert!(editor.read_with(cx, |editor, _| editor.drag.is_none()));
}

fn formatted(editor: &Entity<Editor>, cx: &mut VisualTestContext) {
    editor.update(cx, |editor, cx| editor.set_formatted(true, cx));
    cx.run_until_parked();
}

fn drawn<R>(
    editor: &Entity<Editor>,
    cx: &mut VisualTestContext,
    look: impl FnOnce(&Frame) -> R,
) -> R {
    editor.read_with(cx, |e, _| look(e.frame.borrow().as_ref().unwrap()))
}

/// Who has the Markdown showing writes plain text. Nothing in it stands out,
/// whatever it means, and everything is where it is in the file.
#[gpui::test]
fn markdown_is_plain_text(cx: &mut TestAppContext) {
    let text = "# One\n\n- [x] *a* **b** `c` [d](e)\n  1. two\n> quote\n\n---\n\n\
                | a | b |\n| - | - |\n\n![p](p.png)\n\n```\ncode\n```\n    more";
    let (editor, cx) = note(text, cx);
    let word = "word ".repeat(60);
    editor.update_in(cx, |editor, window, cx| {
        let end = editor.text().byte_len();
        editor.select(Selection::caret(end), false, window, cx);
        editor.insert(&word, Merge::Never, cx);
    });
    cx.run_until_parked();
    let all = format!("{text}{word}");
    drawn(&editor, cx, |frame| {
        let shown: Vec<_> = frame.lines.iter().map(|(_, l)| l.text.as_ref()).collect();
        assert_eq!(shown.join("\n"), all);
        let first = &frame.lines[0].1;
        for (_, line) in &frame.lines {
            assert_eq!(line.setting, first.setting);
            assert_eq!(line.row_height, first.row_height);
            assert_eq!(line.height(), line.row_height * line.rows.len() as f32);
            assert!(line.formatted.is_none() && line.marker.is_none() && line.grid.is_none());
            for (ix, row) in line.rows.iter().enumerate() {
                assert_eq!(line.x_of(line.start + row.range.start, ix), px(0.));
            }
        }
        assert!(frame.lines.last().unwrap().1.rows.len() > 1);
    });
}

/// Colour is all that tells the parts of it apart.
#[gpui::test]
fn markdown_is_told_apart_by_colour_alone(cx: &mut TestAppContext) {
    let text = "# One\n- [x] *a* **b** `c` [d](e) f\n> q\n---\n```\ncode\n```";
    let (editor, cx) = note(text, cx);
    drawn(&editor, cx, |_| ());
    editor.update_in(cx, |editor, window, cx| {
        let theme = crate::theme::Theme::get(cx);
        let shaper = element::Shaper::new(editor, size(px(800.), px(600.)), window, cx);
        let color = |part: &str| {
            let at = text.find(part).unwrap();
            let number = text[..at].matches('\n').count();
            let runs = shaper.plain_runs(editor, number);
            let mut end = text[..at].rfind('\n').map_or(0, |ix| ix + 1);
            let run = runs.iter().find(|run| {
                end += run.len;
                end > at
            });
            for run in &runs {
                assert_eq!(run.font, runs[0].font);
                assert!(run.background_color.is_none() && run.strikethrough.is_none());
                assert!(run.underline.is_none());
            }
            run.unwrap().color
        };
        for (part, ink) in [
            ("# One", theme.faint),
            ("One", theme.accent),
            ("- [x]", theme.accent),
            ("[x]", theme.accent),
            ("*a*", theme.faint),
            ("a* ", theme.inks.emphasis),
            ("b**", theme.inks.strong),
            ("c`", theme.inks.code),
            ("d]", theme.inks.link),
            ("](e)", theme.faint),
            ("f\n", theme.ink),
            ("> q", theme.faint),
            ("q\n", theme.soft),
            ("---", theme.faint),
            ("code", theme.inks.code),
        ] {
            assert_eq!(color(part), ink, "{part}");
        }
    });
}

/// Keys write what they say, and nothing is put in, moved or tidied.
#[gpui::test]
fn markdown_is_written_as_it_is_typed(cx: &mut TestAppContext) {
    let typed = "words\n---\n- one\ntwo\n1. a\n\n> q\n\n| a | b |\n| - | - |\n|c|\n\n```\n  x\ny\n```\n\t- z";
    let (editor, cx) = note("", cx);
    for letter in typed.chars() {
        match letter {
            '\n' => cx.simulate_keystrokes("enter"),
            '\t' => cx.simulate_keystrokes("tab"),
            letter => cx.simulate_input(&letter.to_string()),
        }
    }
    let text = |cx: &mut VisualTestContext| editor.read_with(cx, |e, _| e.text().to_string());
    assert_eq!(text(cx), typed);
    // One key takes back one letter, marks or not.
    for left in (typed.len() - 9..typed.len()).rev() {
        cx.simulate_keystrokes("backspace");
        assert_eq!(text(cx), typed[..left]);
    }
    // An address over some words takes their place.
    cx.simulate_keystrokes(&main_key("a"));
    cx.write_to_clipboard(ClipboardItem::new_string("https://a.example".into()));
    cx.simulate_keystrokes(&main_key("v"));
    assert_eq!(text(cx), "https://a.example");
}

#[test]
fn a_marker_is_only_what_markdown_says() {
    for (text, marker) in [
        ("- a", "- "),
        ("  * a", "  * "),
        ("3) a", "3) "),
        ("- [x] a", "- [x] "),
        (">> - a", ">> - "),
        ("  a", "  "),
        ("# a", "# "),
        ("   ###   a", "   ###   "),
        ("#a", ""),
        ("####### a", ""),
        ("    # a", "    "),
        ("-5 degrees", ""),
        ("1984 was", ""),
        ("3.5 kg", ""),
        ("**a** b", ""),
        ("- ", ""),
        ("   ", ""),
        ("", ""),
        ("- \u{301}a", ""),
    ] {
        assert_eq!(&text[..element::marker_len(text)], marker, "{text:?}");
    }
}

#[gpui::test]
fn headings_and_code_have_rows_of_their_own_height(cx: &mut TestAppContext) {
    let text = "# One\ntext\n\n## Two\n### Three\n#### Four\n```\na\n\nb\n```\nsome `code` here";
    let (editor, cx) = note(text, cx);
    formatted(&editor, cx);
    drawn(&editor, cx, |frame| {
        let settings: Vec<_> = frame.lines.iter().map(|(_, l)| l.setting).collect();
        let scales: Vec<_> = settings.iter().map(|s| s.scale).collect();
        let code = element::BLOCK_SCALE;
        assert_eq!(
            scales,
            [1.7, 1., 1., 1.4, 1.15, 1., code, code, code, code, code, 1.]
        );
        assert_eq!(settings.iter().filter(|s| s.block).count(), 5);
        // The first line has the margin above it.
        let leads: Vec<_> = settings.iter().map(|s| s.lead > 0.).collect();
        let spaced: Vec<_> = (0..leads.len()).filter(|ix| leads[*ix]).collect();
        assert_eq!(spaced, [3, 4, 5]);
        // Larger letters, but no more space between their rows.
        let size = px(18.);
        let space = frame.line_height - size;
        for (_, line) in frame.lines.iter().filter(|(_, l)| !l.setting.block) {
            let wanted = size * line.setting.scale + space;
            assert!((line.row_height - wanted).abs() <= px(0.5));
        }
        // Lines follow each other with no gap, and a click finds each one.
        for pair in frame.lines.windows(2) {
            let bottom = pair[0].0 + pair[0].1.height();
            assert_eq!(bottom, pair[1].0);
            for y in [pair[0].0 + px(1.), bottom - px(1.)] {
                let left = frame.left + pair[0].1.marker_x;
                let (offset, _) = frame.offset_at(point(left, y)).unwrap();
                assert!((pair[0].1.start..=pair[0].1.end()).contains(&offset));
            }
        }
    });
}

#[gpui::test]
fn typing_keeps_paper_below_the_caret_without_jumping(cx: &mut TestAppContext) {
    let (editor, cx) = note("", cx);
    let view = drawn(&editor, cx, |frame| frame.bounds.size.height);
    let bottom = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        editor.read_with(cx, |e, _| e.caret_bottom.unwrap())
    };
    let mut before = bottom(cx);
    for _ in 0..60 {
        cx.simulate_keystrokes("enter");
        let after = bottom(cx);
        // Down by a row or not at all: never up, never further.
        assert!(
            after >= before && after - before <= px(31.),
            "{before} {after}"
        );
        before = after;
    }
    assert!(before < view - px(29.), "{before} of {view}");
}

#[gpui::test]
fn a_screen_reader_can_move_the_caret(cx: &mut TestAppContext) {
    use gpui::accesskit::{NodeId, TextPosition, TextSelection};
    let long = "chữ ".repeat(60);
    let (editor, cx) = note(&format!("một\n{long}"), cx);
    let rows = drawn(&editor, cx, |frame| frame.lines[1].1.rows.clone());
    let at = |node, character_index| TextPosition {
        node: NodeId(node),
        character_index,
    };
    let select = |anchor, focus, cx: &mut VisualTestContext| {
        // As describe() does, when a screen reader is on.
        drawn(&editor, cx, |frame| {
            let rows = [(NodeId(1), (0, 0)), (NodeId(2), (1, 1))];
            frame.nodes.borrow_mut().extend(rows);
        });
        cx.update(|window, cx| {
            editor.update(cx, |editor, cx| {
                editor.select_for_reader(&TextSelection { anchor, focus }, window, cx);
                (editor.selection, editor.upstream)
            })
        })
    };
    let line = "một\n".len();
    let (selection, _) = select(at(1, 2), at(2, 3), cx);
    assert_eq!(selection.anchor, "mộ".len());
    assert_eq!(selection.head, line + rows[1].range.start + "chữ".len());
    // Past the end of a row is its end, not the start of the next.
    let (selection, upstream) = select(at(2, 999), at(2, 999), cx);
    assert_eq!(selection.head, line + rows[1].range.end);
    assert!(upstream);
    // A row that is no longer there changes nothing.
    assert_eq!(select(at(9, 0), at(9, 0), cx), (selection, true));
}

#[gpui::test]
fn every_character_has_a_place_for_a_screen_reader(cx: &mut TestAppContext) {
    let long = "chữ ".repeat(60);
    let (editor, cx) = note(&format!("## một\n\n- {long}\n"), cx);
    drawn(&editor, cx, |frame| {
        for (_, line) in frame.lines.iter() {
            for (ix, row) in line.rows.iter().enumerate() {
                let places = line.places(ix);
                let characters = line.text[row.range.clone()].graphemes(true).count();
                assert_eq!(places.len(), characters + 1, "{:?} {ix}", line.text);
                assert!(places.is_sorted(), "{places:?}");
            }
        }
    });
}

/// Two fonts with the proportions of Georgia and Menlo. The test platform's own
/// draws every font alike.
struct TwoFonts;

impl TwoFonts {
    const WORDS: FontId = FontId(0);
    const CODE: FontId = FontId(1);
}

impl PlatformTextSystem for TwoFonts {
    fn add_fonts(&self, _: Vec<Cow<'static, [u8]>>) -> gpui::Result<()> {
        Ok(())
    }

    fn all_font_names(&self) -> Vec<String> {
        Vec::new()
    }

    fn font_id(&self, font: &Font) -> gpui::Result<FontId> {
        let code = font.family == Settings::default().code_font_family;
        Ok(if code { Self::CODE } else { Self::WORDS })
    }

    fn font_metrics(&self, font: FontId) -> FontMetrics {
        let (ascent, descent, x_height) = if font == Self::CODE {
            (928., -236., 547.)
        } else {
            (917., -219., 481.)
        };
        FontMetrics {
            units_per_em: 1000,
            ascent,
            descent,
            line_gap: 0.,
            underline_position: -95.,
            underline_thickness: 60.,
            cap_height: 700.,
            x_height,
            bounding_box: Bounds::default(),
        }
    }

    fn typographic_bounds(&self, _: FontId, _: GlyphId) -> gpui::Result<Bounds<f32>> {
        Ok(Bounds::default())
    }

    fn advance(&self, font: FontId, _: GlyphId) -> gpui::Result<Size<f32>> {
        Ok(size(if font == Self::CODE { 602. } else { 439. }, 0.))
    }

    fn glyph_for_char(&self, _: FontId, _: char) -> Option<GlyphId> {
        Some(GlyphId(1))
    }

    fn glyph_raster_bounds(&self, _: &RenderGlyphParams) -> gpui::Result<Bounds<DevicePixels>> {
        Ok(Bounds::default())
    }

    fn rasterize_glyph(
        &self,
        _: &RenderGlyphParams,
        bounds: Bounds<DevicePixels>,
    ) -> gpui::Result<(Size<DevicePixels>, Vec<u8>)> {
        Ok((bounds.size, Vec::new()))
    }

    /// One glyph for each character as a reader sees it, right to left in Hebrew.
    fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        let mut layout = LineLayout {
            font_size,
            len: text.len(),
            ..LineLayout::default()
        };
        let mut at = 0;
        for run in runs {
            let mut places: Vec<_> = text[at..at + run.len]
                .grapheme_indices(true)
                .map(|(ix, _)| at + ix)
                .collect();
            // Only the letters that are read that way.
            let hebrew = |ix: &usize| text[*ix..].starts_with(|c| ('א'..='ת').contains(&c));
            let turned = places.iter().take_while(|ix| hebrew(ix)).count();
            places[..turned].reverse();
            let advance = self.advance(run.font_id, GlyphId(1)).unwrap().width;
            let glyphs = places.into_iter().map(|index| {
                let x = layout.width;
                layout.width += font_size * advance / 1000.;
                ShapedGlyph {
                    id: GlyphId(1),
                    position: point(x, px(0.)),
                    index,
                    is_emoji: false,
                }
            });
            let glyphs = glyphs.collect();
            layout.runs.push(ShapedRun {
                font_id: run.font_id,
                glyphs,
            });
            let metrics = self.font_metrics(run.font_id);
            layout.ascent = layout.ascent.max(metrics.ascent(font_size));
            layout.descent = layout.descent.max(-metrics.descent(font_size));
            at += run.len;
        }
        layout
    }

    fn recommended_rendering_mode(&self, _: FontId, _: Pixels) -> TextRenderingMode {
        TextRenderingMode::Grayscale
    }
}

pub fn with_fonts(text: &str, check: impl FnOnce(&Entity<Editor>, &mut VisualTestContext)) {
    let dispatcher = TestDispatcher::new(0);
    let mut cx = TestAppContext::build_with_text_system(dispatcher, None, Arc::new(TwoFonts));
    let (editor, window) = note(text, &mut cx);
    check(&editor, window);
    cx.quit();
}

#[test]
fn inline_code_is_as_tall_as_the_words_around_it() {
    let text = "xxxx `xxxx` xxxx\nxxxx xxxx xxxx\n# xxxx `xxxx`\n```\nxxxx";
    with_fonts(text, |editor, cx| {
        formatted(editor, cx);
        drawn(editor, cx, |frame| {
            let wide = |line: usize, range: Range<usize>| {
                let line = &frame.lines[line].1;
                line.x_of(line.start + range.end, 0) - line.x_of(line.start + range.start, 0)
            };
            // Menlo is 0.602 of its size wide. Its x is 0.547 tall, Georgia's 0.481.
            let inline = wide(0, 6..10) / 4. / 0.602;
            assert!((inline / px(18.) - 0.88).abs() < 0.005, "{inline}");
            // In a title the letters stand closer.
            let heading = (wide(2, 8..12) / 4. + px(30.6) * 0.045) / 0.602;
            assert!((heading / px(30.6) - 0.88).abs() < 0.005, "{heading}");
            let block = wide(4, 0..4) / 4. / 0.602;
            assert!((block / px(18.) - element::BLOCK_SCALE).abs() < 0.005);
            // The words beside it are as they were, and so is the row.
            assert_eq!(wide(0, 0..4), wide(1, 0..4));
            assert_eq!(frame.lines[0].1.height(), frame.lines[1].1.height());
        });
    });
}

#[test]
fn every_place_in_text_with_code_is_found_where_it_is_drawn() {
    let words = "Chạy `Quyển_Một.md` rồi nhấn `Enter`; 日本語の`手紙`を書く, **bold `code`** \
                 👩\u{200d}🚀 `👩\u{200d}🚀 e\u{301} Vie\u{302}\u{323}t` `cargo test --all-features` \
                 `Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamten`, end. ";
    for before in ["", "- ", "## ", "שלום "] {
        let text = format!("{before}{}", words.repeat(3));
        with_fonts(&text, |editor, cx| {
            drawn(editor, cx, |frame| {
                let line = &frame.lines[0].1;
                assert!(line.rows.len() > 5);
                let mut at = 0;
                for (ix, row) in line.rows.iter().enumerate() {
                    assert_eq!(row.range.start, at);
                    at = row.range.end;
                    let end = line.start + line.text[row.range.clone()].trim_end().len();
                    let right = line.x_of(end + row.range.start, ix);
                    assert!(
                        right <= frame.width + px(0.1),
                        "{before:?} row {ix}: {right}"
                    );
                }
                assert_eq!(at, line.text.len());
                if before == "שלום " {
                    return; // The caret in text that runs right to left is not solved.
                }
                let mut last = (0, px(-1.));
                for (offset, _) in line.text.grapheme_indices(true) {
                    let caret = frame.caret_bounds(offset, false).unwrap();
                    let row = line.row_of(offset, false);
                    assert!((row, caret.left()) > last, "{offset} in {before:?}");
                    last = (row, caret.left());
                    let point = point(caret.left(), caret.center().y);
                    assert_eq!(frame.offset_at(point).unwrap().0, offset);
                }
            });
        });
    }
}

#[test]
fn letters_and_their_marks_measure_the_same_however_they_are_written() {
    // The same words, with one code point for each letter and then with several.
    let text = "Vi\u{1ebf}t Nguy\u{1ec5}n \u{1ed2}n \u{1ea8}m\n\
                Vie\u{302}\u{301}t Nguye\u{302}\u{303}n O\u{302}\u{300}n A\u{302}\u{309}m";
    with_fonts(text, |editor, cx| {
        drawn(editor, cx, |frame| {
            let stops = |line: usize| -> Vec<Pixels> {
                let line = &frame.lines[line].1;
                line.text
                    .grapheme_indices(true)
                    .map(|(ix, _)| line.x_of(line.start + ix, 0))
                    .collect()
            };
            assert_eq!(stops(0).len(), stops(1).len());
            for (a, b) in stops(0).into_iter().zip(stops(1)) {
                assert!((a - b).abs() < px(0.1), "{a} {b}");
            }
        });
    });
}

#[gpui::test]
fn a_note_at_its_top_stays_there_as_the_window_grows(cx: &mut TestAppContext) {
    let (editor, cx) = note(&"line\n".repeat(200), cx);
    let above = |cx: &mut VisualTestContext| {
        drawn(&editor, cx, |frame| frame.lines[0].0 - frame.bounds.top())
    };
    for (height, margin) in [(320., 32.), (800., 32.), (2000., 32.)] {
        cx.simulate_resize(gpui::size(px(700.), px(height)));
        cx.run_until_parked();
        assert_eq!(above(cx), px(margin));
    }
    // In Focus the margin grows, a little at a time.
    for (quiet, from, to) in [(true, 32., 62.), (false, 62., 32.)] {
        editor.update(cx, |e, cx| e.set_quiet(quiet, cx));
        assert_eq!(above(cx), px(from));
        cx.executor().advance_clock(Duration::from_millis(60));
        editor.update(cx, |_, cx| cx.notify());
        assert!(above(cx) > px(32.) && above(cx) < px(62.));
        cx.executor().advance_clock(Duration::from_secs(1));
        editor.update(cx, |_, cx| cx.notify());
        assert_eq!(above(cx), px(to));
    }
    // A little way down is not the top.
    editor.update(cx, |e, cx| e.scroll_by(px(10.), cx));
    cx.simulate_resize(gpui::size(px(700.), px(2000.)));
    cx.run_until_parked();
    assert_eq!(above(cx), px(22.));
}

#[gpui::test]
fn a_heading_of_two_lines_is_one_heading(cx: &mut TestAppContext) {
    let (editor, cx) = note("text\n\nOne\nheading\n===\n", cx);
    formatted(&editor, cx);
    drawn(&editor, cx, |frame| {
        let leads: Vec<_> = frame.lines.iter().map(|(_, l)| l.lead > px(0.)).collect();
        assert_eq!(leads[..5], [false, false, true, false, false]);
    });
}

#[gpui::test]
fn a_nested_item_is_deeper_than_the_one_above(cx: &mut TestAppContext) {
    let (editor, cx) = note("- one\n  - two\n    - three", cx);
    formatted(&editor, cx);
    drawn(&editor, cx, |frame| {
        let indents: Vec<_> = frame.lines.iter().map(|(_, l)| l.indent).collect();
        assert!(indents[1] > indents[0] && indents[2] > indents[1]);
    });
}

#[gpui::test]
fn replaces_one_at_a_time_or_all_at_once(cx: &mut TestAppContext) {
    use notanib_core::fold::Query;
    for marks in [false, true] {
        let (editor, cx) = note("A cat, a **cat** and\n\na concat|", cx);
        editor.update(cx, |editor, cx| editor.set_formatted(!marks, cx));
        let start = editor.shown(cx);
        let with = |cx: &mut VisualTestContext, one: bool| {
            editor.update_in(cx, |editor, window, cx| {
                if one {
                    editor.replace_found("cats", window, cx);
                } else {
                    assert_eq!(editor.replace_all_found("dog", cx), 3);
                }
            });
            cx.run_until_parked();
        };
        editor.update(cx, |editor, cx| {
            editor.find(Query::literal("cat"), None, cx);
        });
        // The first press only shows what will be replaced.
        with(cx, true);
        let shown = "A <cat>, a **cat** and\n\na concat|".replace('|', "");
        assert_eq!(editor.shown(cx), shown + "|");
        with(cx, true);
        assert_eq!(editor.shown(cx), "A cats, a **<cat>** and\n\na concat|");
        cx.dispatch_action(Undo);
        assert_eq!(editor.shown(cx), "A <cat>, a **cat** and\n\na concat|");
        with(cx, false);
        let all = editor.read_with(cx, |editor, _| editor.buffer.rope().to_string());
        assert_eq!(all, "A dog, a **dog** and\n\na condog|");
        // One undo takes all of it back.
        cx.dispatch_action(Undo);
        let text = editor.read_with(cx, |editor, _| editor.buffer.rope().to_string());
        assert_eq!(text, start[1..]);
        cx.dispatch_action(Redo);
        let text = editor.read_with(cx, |editor, _| editor.buffer.rope().to_string());
        assert_eq!(text, all);
    }
}

/// It is found the same way as in a small one, only later.
#[gpui::test]
fn a_large_note_is_searched_in_the_background(cx: &mut TestAppContext) {
    let line = "some **wo**rds, [here](words) and **wo**rds\n\n";
    let count = PARSE_NOW / line.len() + 10;
    let (editor, cx) = note(&line.repeat(count), cx);
    let found = |cx: &mut VisualTestContext| editor.read_with(cx, |it, _| it.found().unwrap().1);
    editor.update(cx, |it, cx| {
        it.set_formatted(true, cx);
        it.find(Query::new("words"), None, cx);
        assert_eq!(it.found(), Some((0, 0)), "not on the spot");
    });
    cx.run_until_parked();
    // Through the marks, and not in the address.
    assert_eq!(found(cx), count * 2);
    // Many keys while it looks end in one right answer.
    for _ in 0..3 {
        cx.update(|window, cx| {
            for key in ["w", "o", "r", "d", "s", "space"] {
                window.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
            }
        });
    }
    cx.simulate_input("words ");
    let typed = editor.read_with(cx, |it, _| it.text().to_string());
    // As a file it has only the addresses, and what was typed.
    let in_file = typed.matches("words").count();
    let more = in_file - count;
    cx.run_until_parked();
    assert_eq!(found(cx), count * 2 + more);
    editor.update(cx, |it, cx| it.set_formatted(false, cx));
    cx.run_until_parked();
    assert_eq!(found(cx), in_file);
}

/// The disk may take long to answer.
#[gpui::test]
fn a_frame_does_not_wait_for_a_picture(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (editor, cx) = note("![a](dot.png)", cx);
    let there = Some(folder.path().to_owned());
    cx.update(|window, cx| {
        editor.update(cx, |it, cx| {
            it.set_formatted(true, cx);
            it.set_folder(there.clone(), there, cx);
            cx.notify();
        });
        window.refresh();
    });
    cx.update(|window, cx| {
        let drawn = window.draw(cx);
        drawn.clear(cx);
        // Not looked for yet, or it would be missing.
        let dot = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dot.png");
        std::fs::copy(dot, folder.path().join("dot.png")).unwrap();
    });
    cx.run_until_parked();
    let look = editor.read_with(cx, |it, _| it.pictures.look("dot.png").0);
    assert!(matches!(look, picture::Look::Here(_)), "{look:?}");
}
