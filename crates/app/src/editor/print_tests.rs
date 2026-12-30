//! Notes set into pages with the Mac's real letters, and read back from the
//! finished file.

use super::*;
use crate::print::tests::{Found, read_back};
use crate::themes;
use gpui::{TestAppContext, TestDispatcher, VisualTestContext};
use std::path::Path;

fn with_letters(check: impl FnOnce(&mut VisualTestContext)) {
    let letters = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let dispatcher = TestDispatcher::new(0);
    let mut cx = TestAppContext::build_with_text_system(dispatcher, None, letters);
    cx.update(|cx| {
        fonts::load(cx);
        super::super::tests::set_up(cx);
    });
    let window = cx.add_empty_window();
    check(window);
    cx.quit();
}

fn set(text: &str, folder: Option<&Path>, cx: &mut VisualTestContext) -> Setter {
    let text = Rope::from(text);
    let found = read(&text);
    let folder = folder.map(Path::to_owned);
    let editor = cx.update(|window, cx| still(text, found, folder.clone(), folder, window, cx));
    let pictures = cx.update(|_, cx| editor.update(cx, |editor, cx| pictures(editor, cx)));
    cx.run_until_parked();
    let pictures = futures::executor::block_on(pictures);
    cx.update(|window, cx| {
        let mut setter = Setter::new(editor, pictures, themes::ours(), window, cx);
        while !setter.go_on(Instant::now(), window, cx) {}
        setter
    })
}

fn save(book: &Book, cx: &mut VisualTestContext) -> (Vec<u8>, Found) {
    let faces = cx.update(|_, cx| print::faces(book, cx.text_system()));
    let faces = faces();
    let file = print::write(book, &faces).expect("it can be written");
    let found = read_back(&file);
    (file, found)
}

#[test]
#[ignore = "for looking at: NOTE is a file, PDF is where to"]
fn look() {
    let (Ok(note), Ok(to)) = (std::env::var("NOTE"), std::env::var("PDF")) else {
        return;
    };
    let text = std::fs::read_to_string(&note).unwrap();
    with_letters(|cx| {
        let started = Instant::now();
        let setter = set(&text, Path::new(&note).parent(), cx);
        let was_set = started.elapsed();
        let paper = if std::env::var("A4").is_ok() {
            Paper::A4
        } else {
            Paper::Letter
        };
        let book = setter.book("A note", paper, true);
        let paged = started.elapsed();
        let (file, found) = save(&book, cx);
        println!(
            "{was_set:?} {paged:?} {:?} {} bytes\n{found:#?}",
            started.elapsed(),
            file.len()
        );
        std::fs::write(to, file).unwrap();
    });
}

const LINE: &str = "The pleasure of writing is a quiet one, and a page should stay out of its way \
                    until the evening light has left every window along the harbour. ";

/// A note with everything that is cut or kept together between pages.
fn long() -> String {
    let many = |count: usize, line: &dyn Fn(usize) -> String| -> String {
        (1..=count).map(line).collect()
    };
    let mut note = format!(
        "---\ntitle: Hidden\n---\n# The harbour\n\n{}\n\n",
        LINE.repeat(12)
    );
    note += &format!(
        "> {}\n>\n> > {LINE}\n>\n> Outside again.\n\n",
        LINE.repeat(9)
    );
    note += &many(7, &|n| format!("Sentence {n} has a note.[^{n}]\n"));
    note += &format!("\n```\n{}```\n\n", many(70, &|n| format!("code {n}\n")));
    let row = |n| {
        format!(
            "| Row {n} | {} |\n",
            if n % 9 == 0 { LINE } else { "short" }
        )
    };
    note += &format!("| Name | What |\n|---|---|\n{}\n", many(60, &row));
    for n in 1..=30 {
        note += &format!("## Part {n}\n\n{}\n\n", LINE.repeat(n % 5 + 1));
    }
    note += &many(7, &|n| {
        format!(
            "[^{n}]: Said {n}. {}\n",
            LINE.repeat(if n == 3 { 40 } else { 1 })
        )
    });
    note
}

/// Where the lowest words on a page end, without its number.
fn lowest(book: &Book, sheet: &Sheet) -> Pixels {
    let foot = book.paper.height - NUMBER_ABOVE;
    let letters = sheet.inks.iter().filter_map(|ink| match &ink.drawing {
        Drawing::Letters(letters) => letters
            .letters
            .iter()
            .map(|letter| letter.at.y)
            .reduce(Pixels::max),
        _ => None,
    });
    letters.filter(|y| *y < foot).fold(px(0.), Pixels::max)
}

#[test]
fn every_word_can_be_copied_from_the_file() {
    let text = "# Đà Lạt, 1961\n\nCon đường ven biển rất **đẹp**, và *buổi sáng* yên tĩnh. \
                `mã` 我喜歡寫信。 مرحبا\n\n- [x] một\n- hai\n\t- ba\n\n| Tên | Giá |\n|---|--:|\n\
                | Mực tím | 80 |\n\n> [!TIP]\n> Nhớ mang ô.[^1]\n\n[^1]: Ô màu đỏ.\n";
    with_letters(|cx| {
        let book = set(text, None, cx).book("Thư", Paper::A4, true);
        let (file, found) = save(&book, cx);
        assert_eq!(found.pages.len(), 1);
        for words in [
            "Đà Lạt, 1961",
            "Con đường ven biển rất đẹp, và buổi sáng yên tĩnh. mã",
            "我喜歡寫信",
            "مرحبا",
            "một",
            "ba",
            "Mực tím 80",
            "Nhớ mang ô.1",
            "1 Ô màu đỏ.",
        ] {
            assert!(found.pages[0].contains(words), "{words}: {found:#?}");
        }
        // Marks aren't words.
        for mark in ["**", "[x]", "- ", "|", "[^", "!TIP"] {
            assert!(!found.pages[0].contains(mark), "{mark}: {found:#?}");
        }
        assert_eq!(found.title.as_deref(), Some("Thư"));
        assert_eq!(found.outline, [(0, "Đà Lạt, 1961".to_owned())]);
        // Everybody sees the same letters, whatever is on their computer.
        let count = |what: &[u8]| file.windows(what.len()).filter(|it| *it == what).count();
        let fonts = count(b"/FontDescriptor ") + count(b"/FontDescriptor\n");
        let inside = count(b"/FontFile2 ") + count(b"/FontFile3 ");
        assert!(inside >= 6, "{fonts} {inside}");
    });
}

#[test]
fn links_to_the_web_can_be_followed_and_others_are_words() {
    let text = "[One](https://example.com/a?b=c), https://example.org, [[Meeting]], \
                [two](notes/two.md) and [no](javascript:x)\n\n[](https://example.com)\n\n\
                ![Far away](https://example.com/a.png)";
    with_letters(|cx| {
        let book = set(text, None, cx).book("", Paper::Letter, false);
        let (_, found) = save(&book, cx);
        assert_eq!(
            found.links[0],
            [
                "https://example.com/a?b=c",
                "https://example.org",
                "https://example.com/a.png"
            ]
            .map(|link| link.trim_end_matches('/').to_owned())
        );
        assert!(found.pages[0].contains("Meeting, two and no"), "{found:?}");
    });
}

#[test]
fn nothing_is_lost_or_stands_alone_between_pages() {
    let text = long();
    with_letters(|cx| {
        let setter = set(&text, None, cx);
        for paper in Paper::ALL {
            let book = setter.book("", paper, true);
            let (_, found) = save(&book, cx);
            let all = found.pages.join("\n");
            assert!(!all.contains("Hidden"));
            for n in 1..=70 {
                assert_eq!(all.matches(&format!("code {n}\n")).count(), 1, "code {n}");
            }
            for n in 1..=60 {
                assert_eq!(all.matches(&format!("Row {n} ")).count(), 1, "row {n}");
            }
            for n in 1..=7 {
                assert_eq!(all.matches(&format!("Said {n}.")).count(), 1, "note {n}");
            }
            let said = all.replace('\n', " ").matches("along the harbour").count();
            assert_eq!(said, text.matches("along the harbour").count());
            // The table's first row is on each of its pages.
            for page in found.pages.iter().filter(|page| page.contains("Row ")) {
                assert!(page.contains("Name What"), "{page}");
            }
            for (ix, (sheet, page)) in book.sheets.iter().zip(&found.pages).enumerate() {
                let low = lowest(&book, sheet);
                assert!(low <= book.paper.height - BELOW, "page {ix} {low:?}");
                // No heading is the last on a page, but for its notes and number.
                let last = page.lines().rev().nth(1).unwrap_or_default();
                assert!(!last.starts_with("Part "), "page {ix}: {last}");
            }
            assert_eq!(book.headings.len(), 31);
        }
    });
}

#[test]
fn a_note_is_on_the_page_it_belongs_to() {
    let text = format!(
        "One.[^a]\n\n{}\n\nTwo.[^b]\n\n[^a]: First.\n[^b]: Second.\n[^c]: Never.",
        format!("{LINE}\n\n").repeat(24)
    );
    with_letters(|cx| {
        let book = set(&text, None, cx).book("", Paper::Letter, false);
        let (_, found) = save(&book, cx);
        for (words, note) in [("One.", "First."), ("Two.", "Second.")] {
            let page = found
                .pages
                .iter()
                .find(|page| page.contains(words))
                .unwrap();
            assert!(page.contains(note), "{page}");
        }
        // Nothing leads there, so it stays where it was written.
        assert!(found.pages.last().unwrap().contains("Never."));
    });
}

#[test]
fn odd_notes_can_be_printed() {
    with_letters(|cx| {
        for text in [
            "",
            "\n\n",
            "---",
            "> ",
            "- ",
            "- [ ] ",
            "```",
            "```\n\n```",
            "#",
            "[^a]: b",
            "[^a]",
            "a[^a]\n\n[^a]: b[^a]",
            "| a |\n|-|",
            "![](x.png)",
            "<!-- a -->",
            "---\na: b\n---",
            "> - > - a\n>   > b",
            "a\\\nb  \nc",
            "\u{200d}\u{fe0f}",
            "\u{10ffff}",
            "a\r\n\r\nb",
        ] {
            let book = set(text, None, cx).book("", Paper::Letter, true);
            let (_, found) = save(&book, cx);
            assert_eq!(found.pages.len(), 1, "{text:?}");
        }
    });
}

#[test]
fn a_picture_is_in_the_file_with_its_words() {
    let folder = tempfile::tempdir().unwrap();
    let nib = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dot.png");
    std::fs::copy(nib, folder.path().join("nib.png")).unwrap();
    with_letters(|cx| {
        let setter = set(
            "![A nib](nib.png)\n\n![nib](nib.png)",
            Some(folder.path()),
            cx,
        );
        let book = setter.book("", Paper::Letter, false);
        let pictures = book.sheets.iter().flat_map(|sheet| &sheet.inks);
        let pictures = pictures.filter(|ink| matches!(ink.drawing, Drawing::Picture { .. }));
        assert_eq!(pictures.count(), 2);
        let (_, found) = save(&book, cx);
        let all = found.pages.concat();
        // The name of the file isn't said under it.
        assert!(all.contains("A nib"), "{found:?}");
        assert_eq!(all.matches("nib").count(), 1, "{found:?}");
    });
}
