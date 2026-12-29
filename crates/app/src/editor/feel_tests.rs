//! How writing feels: keys, clicks, selection and scrolling, held to what a
//! writer's hands already know.

use super::tests::{State, note};
use super::*;
use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point};

/// The keys of a Mac, held to what AppKit's own text view does with them. See
/// scripts/appkit-keys.swift, which writes the table.
#[cfg(target_os = "macos")]
#[gpui::test]
fn the_keys_do_what_every_mac_text_view_does(cx: &mut TestAppContext) {
    let table = include_str!("appkit.txt");
    let (first, rows) = table.split_once('\n').unwrap();
    let text = first.replace('¶', "\n");
    let range = |range: &str| {
        let (start, end) = range.split_once("..").unwrap();
        start.parse().unwrap()..end.parse().unwrap()
    };
    let (editor, cx) = note(&text, cx);
    let mut wrong = Vec::new();
    for row in rows.lines() {
        let [from, keys, to, left] = row.split('\t').collect::<Vec<_>>()[..] else {
            panic!("not a row: {row}");
        };
        let from: Range<usize> = range(from);
        editor.update_in(cx, |e, window, cx| {
            let all = 0..e.buffer.len();
            e.replace(all, &text, Merge::Never, None, cx);
            let selection = Selection {
                anchor: from.start,
                head: from.end,
            };
            e.select(selection, false, window, cx);
        });
        cx.simulate_keystrokes(keys);
        let (now, words) = editor.read_with(cx, |e, _| {
            (e.selection.range(), e.buffer.rope().to_string())
        });
        let left = if left.is_empty() { first } else { left };
        if now != range(to) || words != left.replace('¶', "\n") {
            wrong.push(format!("{row}\n    here: {now:?} {words:?}"));
        }
    }
    let count = rows.lines().count();
    assert!(
        wrong.is_empty(),
        "{} of {count} differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// Room for the space after a word is not room the word needs.
#[test]
fn a_space_typed_at_the_end_of_a_row_leaves_the_word_where_it_is() {
    for code in ["", "`x` "] {
        super::tests::with_fonts("", |editor, cx| {
            let mut last = (0, px(0.));
            let mut typed = String::new();
            for ch in format!("{code}{}", "some more words ".repeat(12)).chars() {
                typed.push(ch);
                let caret_of_word = |cx: &mut VisualTestContext| {
                    editor.read_with(cx, |e, _| {
                        let frame = e.frame.borrow().clone().unwrap();
                        let (_, line) = &frame.lines[0];
                        let end = line.text.trim_end().len();
                        let row = line.row_of(end, true);
                        assert!(line.x_of(line.text.len(), line.rows.len() - 1) <= frame.width);
                        (row, line.x_of(end, row))
                    })
                };
                if ch == ' ' {
                    last = caret_of_word(cx);
                }
                editor.update_in(cx, |e, _, cx| e.insert(&ch.to_string(), Merge::Typing, cx));
                cx.run_until_parked();
                if ch == ' ' {
                    assert_eq!(caret_of_word(cx), last, "after {typed:?}");
                }
            }
        });
    }
}

fn frame(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> Rc<Frame> {
    cx.run_until_parked();
    editor.read_with(cx, |e, _| e.frame.borrow().clone().unwrap())
}

fn put_caret(editor: &Entity<Editor>, at: usize, cx: &mut VisualTestContext) {
    editor.update_in(cx, |e, window, cx| {
        e.select(Selection::caret(at), false, window, cx);
        e.reveal(cx);
    });
    cx.run_until_parked();
}

/// Prose, a heading and short lines, as notes are.
fn mixed(times: usize) -> String {
    let words = "A nib is a small thing that turns pressure into line. ".repeat(6);
    format!("## Morning\n\n{words}\n\n- one\n- two\n\n").repeat(times)
}

fn swipe(phase: TouchPhase, y: f32, cx: &mut VisualTestContext) {
    cx.simulate_event(ScrollEvent {
        position: point(px(300.), px(300.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(y))),
        touch_phase: phase,
        ..ScrollEvent::default()
    });
    cx.run_until_parked();
}

#[gpui::test]
fn the_caret_is_as_tall_as_the_letters_beside_it(cx: &mut TestAppContext) {
    let (editor, cx) = note("words\n\n# One\n\n```\ncode\n```", cx);
    editor.update(cx, |editor, cx| editor.set_formatted(true, cx));
    cx.run_until_parked();
    let frame = frame(&editor, cx);
    let height = |line: usize| {
        let (top, line) = &frame.lines[line];
        let caret = frame.caret(line.end(), false).unwrap();
        // In the middle of its row.
        let middle = *top + line.lead + line.row_height / 2.;
        assert!((caret.center().y - middle).abs() < px(0.01));
        caret.size.height / px(20.)
    };
    assert!((height(0) - 1.13).abs() < 0.01);
    assert!((height(2) - 1.13 * 1.7).abs() < 0.01);
    assert!((height(5) - 1.13 * element::BLOCK_SCALE).abs() < 0.01);
}

#[gpui::test]
fn the_caret_rests_when_nobody_is_there_to_see_it(cx: &mut TestAppContext) {
    let (editor, cx) = note("words", cx);
    assert!(editor.read_with(cx, |e, _| e.blink.is_some()));
    cx.deactivate_window();
    cx.run_until_parked();
    assert!(editor.read_with(cx, |e, _| e.blink.is_none()));
    // A key lights it at once, wherever it was in its blink.
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.executor()
        .advance_clock(BLINK + Duration::from_millis(10));
    cx.run_until_parked();
    assert!(!editor.read_with(cx, |e, _| e.caret_shown));
    cx.simulate_keystrokes("right");
    assert!(editor.read_with(cx, |e, _| e.caret_shown));
}

#[gpui::test]
fn a_click_past_the_text_goes_to_its_start_or_end(cx: &mut TestAppContext) {
    let (editor, cx) = note("one two\nthree four", cx);
    let bounds = frame(&editor, cx).bounds;
    let left = frame(&editor, cx).left + px(20.);
    cx.simulate_click(point(left, bounds.bottom() - px(20.)), Modifiers::none());
    assert_eq!(editor.shown(cx), "one two\nthree four|");
    cx.simulate_click(point(left, bounds.top() + px(3.)), Modifiers::none());
    assert_eq!(editor.shown(cx), "|one two\nthree four");
}

#[gpui::test]
fn a_shift_click_goes_on_the_way_the_selection_began(cx: &mut TestAppContext) {
    let (editor, cx) = note("one two three\n\n## four five\n\nsix", cx);
    let frame = frame(&editor, cx);
    let at = |offset| {
        let caret = frame.caret_bounds(offset, false).unwrap();
        point(caret.left() + px(2.), caret.center().y)
    };
    let click = |position, count, modifiers, cx: &mut VisualTestContext| {
        cx.simulate_event(MouseDownEvent {
            position,
            modifiers,
            click_count: count,
            button: MouseButton::Left,
            ..MouseDownEvent::default()
        });
        cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::none());
    };
    click(at(5), 1, Modifiers::none(), cx);
    click(at(5), 2, Modifiers::none(), cx);
    assert_eq!(editor.shown(cx), "one <two> three\n\n## four five\n\nsix");
    // By whole words, into a heading, and back over the start without losing
    // the word it began with.
    click(at(20), 1, Modifiers::shift(), cx);
    assert_eq!(editor.shown(cx), "one <two three\n\n## four> five\n\nsix");
    click(at(1), 1, Modifiers::shift(), cx);
    assert_eq!(editor.shown(cx), "<one two> three\n\n## four five\n\nsix");
    // After a key, from the caret again.
    cx.simulate_keystrokes("right");
    click(at(10), 1, Modifiers::shift(), cx);
    assert_eq!(editor.shown(cx), "one two< th>ree\n\n## four five\n\nsix");
}

#[gpui::test]
fn holding_the_mouse_still_scrolls_only_past_an_edge(cx: &mut TestAppContext) {
    let (editor, cx) = note(&mixed(40), cx);
    let bounds = frame(&editor, cx).bounds;
    let edge = point(px(300.), bounds.bottom() - px(1.));
    // A click there is only a click.
    cx.simulate_mouse_down(edge, MouseButton::Left, Modifiers::none());
    let still = editor.read_with(cx, |e, _| e.scroll);
    frame(&editor, cx);
    assert_eq!(editor.read_with(cx, |e, _| e.scroll), still);
    // A drag that can't leave the window still reaches its edge.
    let from = point(px(300.), px(200.));
    cx.simulate_mouse_up(edge, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(edge, MouseButton::Left, Modifiers::none());
    frame(&editor, cx);
    let after = editor.read_with(cx, |e, _| e.scroll);
    assert!((after.line, after.offset) > (still.line, still.offset));
    let selected = editor.read_with(cx, |e, _| e.selection.range());
    assert!(!selected.is_empty());
}

/// Everything on the page moves as one, whole pixels at a time.
#[gpui::test]
fn nothing_shakes_as_the_page_scrolls(cx: &mut TestAppContext) {
    let (editor, cx) = note(&mixed(40), cx);
    let scale = cx.update(|window, _| window.scale_factor());
    for _ in 0..40 {
        swipe(TouchPhase::Moved, -3.3, cx);
        for (top, _) in &frame(&editor, cx).lines {
            let pixels = *top / px(1.) * scale;
            assert!((pixels - pixels.round()).abs() < 1e-3, "{pixels}");
        }
    }
    // Though none of the distance is lost.
    for _ in 0..40 {
        swipe(TouchPhase::Moved, 3.3, cx);
    }
    let top = editor.read_with(cx, |e, _| (e.scroll.line, e.scroll.offset, e.top_margin));
    assert!(top.0 == 0 && (top.1 + top.2).abs() < px(0.05), "{top:?}");
}

#[gpui::test]
fn a_key_stops_the_page_from_coasting(cx: &mut TestAppContext) {
    let (editor, cx) = note(&mixed(40), cx);
    let scroll = |cx: &mut VisualTestContext| editor.read_with(cx, |e, _| e.scroll);
    swipe(TouchPhase::Started, 0., cx);
    swipe(TouchPhase::Moved, -300., cx);
    swipe(TouchPhase::Ended, 0., cx);
    let let_go = scroll(cx);
    swipe(TouchPhase::Moved, -200., cx);
    assert_ne!(scroll(cx), let_go);
    // Typing brings the caret back, and it stays.
    cx.simulate_keystrokes("a");
    let typed = scroll(cx);
    for _ in 0..5 {
        swipe(TouchPhase::Moved, -100., cx);
    }
    assert_eq!(scroll(cx), typed);
    // Fingers on the trackpad again are a new swipe.
    swipe(TouchPhase::Started, 0., cx);
    swipe(TouchPhase::Moved, -100., cx);
    assert_ne!(scroll(cx), typed);
}

#[gpui::test]
fn turning_the_page_keeps_the_caret_where_it_was_on_screen(cx: &mut TestAppContext) {
    let (editor, cx) = note(&mixed(40), cx);
    put_caret(&editor, 200, cx);
    let place = |cx: &mut VisualTestContext| {
        let frame = frame(&editor, cx);
        let (head, up) = editor.read_with(cx, |e, _| (e.selection.head, e.upstream));
        (head, frame.caret_bounds(head, up).map(|caret| caret.top()))
    };
    let (down, up) = if cfg!(target_os = "macos") {
        ("alt-pagedown", "alt-pageup")
    } else {
        ("pagedown", "pageup")
    };
    let first = place(cx);
    let mut before = first;
    for _ in 0..5 {
        cx.simulate_keystrokes(down);
        let after = place(cx);
        assert!(after.0 > before.0);
        assert!(
            (after.1.unwrap() - first.1.unwrap()).abs() <= px(1.),
            "{after:?}"
        );
        before = after;
    }
    for _ in 0..5 {
        cx.simulate_keystrokes(up);
    }
    let back = place(cx);
    assert!(
        (back.1.unwrap() - first.1.unwrap()).abs() <= px(80.),
        "{back:?}"
    );
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn page_keys_look_around_without_moving_the_caret(cx: &mut TestAppContext) {
    let (editor, cx) = note(&mixed(40), cx);
    put_caret(&editor, 200, cx);
    let start = editor.read_with(cx, |e, _| e.scroll);
    cx.simulate_keystrokes("pagedown pagedown");
    // Two rows of the last page are still there to go on from.
    let shown = frame(&editor, cx);
    let page = editor.read_with(cx, |e, _| e.page());
    assert!(page + shown.line_height * 2. <= shown.bounds.size.height);
    cx.simulate_keystrokes("pageup pageup");
    frame(&editor, cx);
    assert_eq!(editor.read_with(cx, |e, _| e.scroll), start);
    cx.simulate_keystrokes("end");
    assert!(frame(&editor, cx).ends);
    cx.simulate_keystrokes("home");
    assert_eq!(frame(&editor, cx).lines[0].1.number, 0);
    assert_eq!(editor.read_with(cx, |e, _| e.selection.head), 200);
    // And typing is where it was left.
    cx.simulate_keystrokes("end x");
    let frame = frame(&editor, cx);
    assert!(frame.caret_bounds(201, false).is_some());
}

#[gpui::test]
fn resizing_holds_the_words_you_were_at(cx: &mut TestAppContext) {
    let long = "A nib is a small thing that turns pressure into line. ".repeat(120);
    let (editor, cx) = note(&format!("{long}\n\n{long}"), cx);
    cx.simulate_resize(size(px(1200.), px(700.)));
    let at = long.len() / 2;
    put_caret(&editor, at, cx);
    let top = |cx: &mut VisualTestContext| {
        let caret = frame(&editor, cx).caret_bounds(at, false);
        caret.map(|caret| caret.top())
    };
    let first = top(cx).unwrap();
    for width in [900., 620., 500., 430., 380., 700., 1200.] {
        cx.simulate_resize(size(px(width), px(700.)));
        let now = top(cx).unwrap();
        assert!((now - first).abs() <= px(1.), "at {width}: {now} {first}");
    }
    // With the caret out of view, the words at the top.
    editor.update(cx, |e, cx| e.scroll_by(px(1500.), cx));
    let first_row = |cx: &mut VisualTestContext| frame(&editor, cx).first_row(px(0.)).unwrap();
    let (offset, _, before) = first_row(cx);
    for width in [500., 430., 800., 1200.] {
        cx.simulate_resize(size(px(width), px(700.)));
        let caret = frame(&editor, cx).caret_bounds(offset, false).unwrap();
        assert!((caret.top() - before).abs() <= px(1.), "at {width}");
    }
}

#[gpui::test]
fn the_scroll_bar_is_steady_and_can_be_pulled(cx: &mut TestAppContext) {
    let (editor, cx) = note(&mixed(60), cx);
    let mut heights = Vec::new();
    let mut tops = Vec::new();
    for _ in 0..60 {
        swipe(TouchPhase::Moved, -211., cx);
        let bar = frame(&editor, cx).scrollbar.unwrap();
        heights.push(bar.size.height);
        tops.push(bar.top());
    }
    assert!(heights.iter().all(|height| *height == heights[0]));
    assert!(tops.is_sorted());
    // By its handle to the end, half way and the start.
    let bar = frame(&editor, cx).scrollbar.unwrap();
    let bounds = frame(&editor, cx).bounds;
    let x = bar.left() - px(3.);
    let caret = editor.read_with(cx, |e, _| e.selection);
    cx.simulate_mouse_down(
        point(x, bar.center().y),
        MouseButton::Left,
        Modifiers::none(),
    );
    let pull = |y: Pixels, cx: &mut VisualTestContext| {
        cx.simulate_mouse_move(point(x, y), MouseButton::Left, Modifiers::none());
        frame(&editor, cx)
    };
    assert!(pull(bounds.bottom() + px(50.), cx).ends);
    let middle = pull(bounds.center().y, cx);
    let bar = middle.scrollbar.unwrap();
    assert!(
        (bar.center().y - bounds.center().y).abs() < px(3.),
        "{bar:?}"
    );
    assert_eq!(pull(px(-50.), cx).lines[0].1.number, 0);
    cx.simulate_mouse_up(point(x, px(0.)), MouseButton::Left, Modifiers::none());
    assert_eq!(editor.read_with(cx, |e, _| e.selection), caret);
}

/// Marks still being typed don't move the words around them.
#[gpui::test]
fn starting_a_list_a_heading_or_a_block_of_code_moves_nothing_else(cx: &mut TestAppContext) {
    let (editor, cx) = note("words\n\n\nafter\n\n## Next\n\nmore words", cx);
    editor.update(cx, |editor, cx| editor.set_formatted(true, cx));
    cx.run_until_parked();
    let tops = |cx: &mut VisualTestContext| -> Vec<Pixels> {
        let frame = frame(&editor, cx);
        let mut tops: Vec<_> = frame.lines.iter().map(|(top, _)| *top).collect();
        // The blank line under the one being typed. Nobody sees it move.
        tops.remove(2);
        tops
    };
    let before = tops(cx);
    for marks in ["- ", "--", "* ", "##", "1. "] {
        put_caret(&editor, 6, cx);
        for ch in marks.chars() {
            editor.update_in(cx, |e, _, cx| e.insert(&ch.to_string(), Merge::Typing, cx));
            assert_eq!(tops(cx), before, "after {ch:?} of {marks:?}");
        }
        editor.update_in(cx, |e, _, cx| {
            e.replace(6..6 + marks.len(), "", Merge::Never, None, cx);
        });
    }
    put_caret(&editor, 7, cx);
    for ch in "```".chars() {
        editor.update_in(cx, |e, _, cx| e.insert(&ch.to_string(), Merge::Typing, cx));
        // It may take the words right under it, but nothing past a blank line.
        let frame = frame(&editor, cx);
        let heights: Vec<_> = frame.lines[4..].iter().map(|(_, l)| l.row_height).collect();
        assert_eq!(heights, [31., 39., 31., 31.].map(px), "after {ch:?}");
    }
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn what_is_killed_can_be_yanked(cx: &mut TestAppContext) {
    let (editor, cx) = note("one two\nthree\nfour", cx);
    cx.simulate_keystrokes("alt-right ctrl-k ctrl-k ctrl-k");
    assert_eq!(editor.shown(cx), "one|\nfour");
    cx.simulate_keystrokes("cmd-down ctrl-y");
    assert_eq!(editor.shown(cx), "one\nfour two\nthree|");
    cx.simulate_keystrokes("ctrl-t left left ctrl-t");
    assert_eq!(editor.shown(cx), "one\nfour two\nther|e");
    cx.simulate_keystrokes("cmd-up right ctrl-o");
    assert_eq!(editor.shown(cx), "o|\nne\nfour two\nthere");
}
