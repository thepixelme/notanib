use super::*;
use proptest::prelude::*;

fn names(notes: &[&str]) -> Names {
    Names::new(&["/n"], notes.iter().map(Path::new))
}

/// Every link as where it goes, and how that is written.
fn found(text: &str) -> Vec<(String, Option<&str>)> {
    let links = links(text).into_iter();
    links
        .map(|it| (it.to, it.written.map(|written| &text[written])))
        .collect()
}

#[test]
fn finds_links_to_files_only() {
    let text = "[a](a.md), [b](<my b.md>) and [c](my%20c.md#part \"A title\")\n\n\
        [web](https://pens.example) [mail](mailto:a@b.example) <https://a.example> [here](#part)\n\n\
        `[code](code.md)` \\[no](no.md)\n\n    [block](block.md)\n\n![pen](Pictures/pen.png)";
    let some = |to: &str, written| (to.to_owned(), Some(written));
    assert_eq!(
        found(text),
        [
            some("a.md", "a.md"),
            some("my b.md", "my b.md"),
            some("my c.md", "my%20c.md"),
            some("Pictures/pen.png", "Pictures/pen.png"),
        ]
    );
}

#[test]
fn finds_the_address_among_marks() {
    let some = |to: &str, written| vec![(to.to_owned(), Some(written))];
    assert_eq!(found("[**a**](a(1).md)"), some("a(1).md", "a(1).md"));
    assert_eq!(found("[a `](x)` b](b.md)"), some("b.md", "b.md"));
    assert_eq!(found("[](a\\_b.md)"), some("a_b.md", "a\\_b.md"));
    assert_eq!(
        found("Đường [đi](đường/đi.md)"),
        some("đường/đi.md", "đường/đi.md")
    );
    // An entity can't be told for sure, so it is only read.
    assert_eq!(found("[a](a&amp;b.md)"), [("a&b.md".to_owned(), None)]);
    let picture = "[![pen](pen.png)](pen.md)";
    let two: Vec<_> = found(picture).into_iter().map(|it| it.0).collect();
    assert_eq!(two, ["pen.md", "pen.png"]);
    let foot = "[a][x] and [x]\n\n[x]: some/a.md#b";
    assert_eq!(found(foot)[2], ("some/a.md".to_owned(), Some("some/a.md")));
    assert_eq!(
        found("---\nup: \"[a](a.md)\"\n---\n[b](b.md)"),
        some("b.md", "b.md")
    );
}

#[test]
fn finds_names_in_brackets() {
    let text = "[[Oslo]], [[Trips/Oslo|the trip]], [[Oslo#Food]] and ![[pen.png]] `[[no]]`";
    let some = |to: &str| (to.to_owned(), Some(to.to_owned()));
    let all: Vec<_> = found(text)
        .into_iter()
        .map(|(to, written)| (to, written.map(str::to_owned)))
        .collect();
    assert_eq!(
        all,
        [
            some("Oslo"),
            some("Trips/Oslo"),
            some("Oslo"),
            some("pen.png")
        ]
    );
}

#[test]
fn code_is_left_as_it_is() {
    let text = "```\n[[a]]\n```\n\n`[[a]]`\n\n    [[a]]\n";
    assert!(found(text).is_empty(), "{:?}", found(text));
}

#[test]
fn knows_which_note_is_meant() {
    let names = names(&[
        "/n/Oslo.md",
        "/n/Trips/Oslo.md",
        "/n/Trips/Plan B.md",
        "/n/a/b/Deep.md",
    ]);
    let goes = |from: &str, text: &str| {
        let link = links(text).remove(0);
        let note = names.note(Path::new(from), &link);
        note.map_or("nowhere", |it| it.to_str().unwrap()).to_owned()
    };
    assert_eq!(
        goes("/n/x.md", "[a](Trips/Plan%20B.md)"),
        "/n/Trips/Plan B.md"
    );
    assert_eq!(goes("/n/a/x.md", "[a](../oslo.md)"), "/n/Oslo.md");
    assert_eq!(goes("/n/a/x.md", "[a](Trips/Oslo)"), "/n/Trips/Oslo.md");
    assert_eq!(goes("/n/x.md", "[a](gone.md)"), "nowhere");
    assert_eq!(goes("/n/Trips/x.md", "[[Oslo]]"), "/n/Trips/Oslo.md");
    assert_eq!(goes("/n/a/x.md", "[[oslo.md]]"), "/n/Oslo.md");
    assert_eq!(goes("/n/x.md", "[[b/Deep]]"), "/n/a/b/Deep.md");
    assert_eq!(goes("/n/x.md", "[[Trips/Oslo]]"), "/n/Trips/Oslo.md");
}

#[test]
fn writes_addresses_that_can_be_read_back() {
    let address = |from: &str, file: &str| super::address(Path::new(from), Path::new(file));
    assert_eq!(address("/n", "/n/Đường đi.md"), "Đường%20đi.md");
    assert_eq!(address("/n/a/b", "/n/c (1).md"), "../../c%20%281%29.md");
    assert_eq!(address("/n", "/n/Plan: B.md"), "./Plan:%20B.md");
    assert_eq!(address("/n", "/n/50% #1_a.md"), "50%25%20%231_a.md");
}

/// The text of a note after another, or it, has moved.
fn after(text: &str, from: &str, old: &str, new: &str, notes: &[&str]) -> String {
    let now: Vec<&str> = notes
        .iter()
        .map(|it| if *it == old { new } else { it })
        .collect();
    let moved = Move {
        from: Path::new(old),
        to: Path::new(new),
        before: &names(notes),
        after: &names(&now),
    };
    with_pieces(text, &moved.pieces(Path::new(from), text))
}

const NOTES: &[&str] = &["/n/a.md", "/n/b.md", "/n/T/b.md", "/n/T/c.md"];

#[test]
fn links_follow_a_note_that_gets_another_name() {
    let text = "[x](b.md#part \"b.md\") [y](T/b.md) [[b]] [[b|words]] [z](<b.md>) b.md";
    assert_eq!(
        after(text, "/n/a.md", "/n/b.md", "/n/new b.md", NOTES),
        "[x](new%20b.md#part \"b.md\") [y](T/b.md) [[new b]] [[new b|words]] [z](<new%20b.md>) b.md"
    );
    // Without an ending, it stays without.
    assert_eq!(
        after("[x](b)", "/n/a.md", "/n/b.md", "/n/d.md", NOTES),
        "[x](d)"
    );
    let foot = "[x]\n\n[x]: T/c.md";
    let wanted = "[x]\n\n[x]: T/d.md";
    assert_eq!(
        after(foot, "/n/a.md", "/n/T/c.md", "/n/T/d.md", NOTES),
        wanted
    );
}

#[test]
fn links_follow_a_note_to_another_folder() {
    let text = "[x](T/c.md) [[c]]";
    let wanted = "[x](c.md) [[c]]";
    assert_eq!(
        after(text, "/n/a.md", "/n/T/c.md", "/n/c.md", NOTES),
        wanted
    );
    // The note that moves takes its own links and pictures along.
    let own = "[x](b.md) [y](T/c.md) [me](a.md) ![p](Pictures/p%201.png) [gone](gone.md) [[c]]";
    assert_eq!(
        after(own, "/n/a.md", "/n/a.md", "/n/T/a.md", NOTES),
        "[x](../b.md) [y](c.md) [me](a.md) ![p](../Pictures/p%201.png) [gone](../gone.md) [[c]]"
    );
    // Another note has this name where it is now.
    assert_eq!(
        after("[[b]]", "/n/a.md", "/n/a.md", "/n/T/a.md", NOTES),
        "[[b]]"
    );
}

#[test]
fn a_note_that_takes_the_name_of_another_takes_no_links() {
    let text = "[[b]]";
    // Here it goes to the one at the top. When that moves deeper than its
    // namesake, the name alone would go to the other.
    let new = after(text, "/n/a.md", "/n/b.md", "/n/U/V/b.md", NOTES);
    assert_eq!(new, "[[U/V/b]]");
}

proptest! {
    #[test]
    fn every_link_goes_where_it_went(
        which in 0..4usize,
        name in "[a-c% #()&đ']{0,3}[a-cđ]",
        folder in "(T/|U/|U/V/)?",
        from in 0..4usize,
        links in proptest::collection::vec(0..4usize, 1..5),
    ) {
        let new = format!("/n/{folder}{name}.md");
        prop_assume!(!NOTES.contains(&new.as_str()));
        let (old, home) = (NOTES[which], Path::new(NOTES[from]));
        let place = home.parent().unwrap();
        let text: Vec<String> = links
            .iter()
            .map(|it| format!("[x]({})", address(place, Path::new(NOTES[*it]))))
            .collect();
        let new_text = after(&text.join(" "), NOTES[from], old, &new, NOTES);
        let moved = |at: usize| if at == which { new.as_str() } else { NOTES[at] };
        let now: Vec<&str> = (0..4).map(moved).collect();
        let names = names(&now);
        let got: Vec<_> = super::links(&new_text)
            .iter()
            .map(|link| names.note(Path::new(moved(from)), link).map(Path::to_owned))
            .collect();
        let wanted: Vec<_> = links.iter().map(|it| Some(PathBuf::from(moved(*it)))).collect();
        prop_assert_eq!(got, wanted);
    }

    #[test]
    fn nothing_makes_it_fall_over(text in "[\\[\\]()<>!a#%`\\\\ \n:.đ|-]{0,40}") {
        for link in links(&text) {
            prop_assert!(text.get(link.range).is_some());
            if let Some(written) = link.written {
                prop_assert!(text.get(written).is_some());
            }
        }
    }
}

#[test]
fn tells_a_note_that_is_gone_from_what_never_was_one() {
    let names = names(&["/n/Oslo.md", "/n/Trips/Plan.md"]);
    let from = Path::new("/n/Trips/x.md");
    let goes = |to: &str, form| match names.goes(from, to, form) {
        Goes::Note(note) => note.to_string_lossy().into_owned(),
        Goes::Gone { name, path } => match path {
            Some(path) => format!("{name}, {}", with_slashes(&path)),
            None => format!("{name}, outside"),
        },
        Goes::Elsewhere => "elsewhere".to_owned(),
    };
    let markdown = |to: &str| goes(to, Form::Markdown);
    assert_eq!(markdown("../Oslo.md#Food"), "/n/Oslo.md");
    assert_eq!(markdown("Old%20plan.md"), "Old plan, /n/Trips/Old plan.md");
    assert_eq!(markdown("/a.md"), "a, /n/a.md");
    assert_eq!(markdown("../../../etc/a.md"), "a, outside");
    assert_eq!(markdown(".hidden/a.md"), "a, outside");
    for to in [
        "https://a.example/b.md",
        "mailto:a@b.md",
        "#part",
        "a.pdf",
        "a",
        "",
    ] {
        assert_eq!(markdown(to), "elsewhere", "{to}");
    }
    let brackets = |to: &str| goes(to, Form::Brackets);
    assert_eq!(brackets("oslo"), "/n/Oslo.md");
    assert_eq!(brackets("Rome#Food"), "Rome, /n/Trips/Rome.md");
    assert_eq!(brackets("A/Rome"), "Rome, /n/A/Rome.md");
    assert_eq!(brackets("Mr. Lee"), "Mr. Lee, /n/Trips/Mr. Lee.md");
    assert_eq!(brackets("v1.2"), "v1.2, /n/Trips/v1.2.md");
    assert_eq!(brackets("pen.png"), "elsewhere");
    let called = |note: &str| names.in_brackets(from, Path::new(note));
    assert_eq!(called("/n/Oslo.md").as_deref(), Some("Oslo"));
    assert_eq!(called("/n/a#b.md"), None);
}

#[test]
fn names_can_follow_a_note_without_reading_them_all_again() {
    let before = names(&["/n/a.md", "/n/T/b.md"]);
    let after = before.moved(Path::new("/n/T/b.md"), Path::new("/n/c.md"));
    let anew = names(&["/n/a.md", "/n/c.md"]);
    for to in ["a", "b", "c", "T/b"] {
        let goes = |names: &Names| names.goes(Path::new("/n/x.md"), to, Form::Brackets);
        assert_eq!(goes(&after), goes(&anew), "{to}");
    }
    assert_eq!(after.with(Path::new("/n/a.md")).titles, after.titles);
}

#[test]
fn a_link_that_is_written_says_and_goes_where_it_should() {
    for title in [
        "Plan",
        "a_b *c* [d]",
        "50% `x` \\ <b> & ~~e~~",
        "Đường #1 (2)",
        "a|b",
    ] {
        let note = format!("/n/T/{title}.md");
        let text = link_to(Path::new("/n/a/x.md"), Path::new(&note), title);
        let marks = crate::markdown::highlight(&text);
        let names = names(&[&note]);
        let found = links(&text);
        assert_eq!(found.len(), 1, "{text}");
        let goes = names.note(Path::new("/n/a/x.md"), &found[0]);
        assert_eq!(goes, Some(Path::new(&note)), "{text}");
        assert_eq!(marks.pairs.len(), 1, "{text}");
    }
}

#[test]
fn a_link_goes_to_the_note_in_its_own_folder_first() {
    let all = [
        "/a/Letters/Bread.md",
        "/a/Oslo.md",
        "/b/Bread.md",
        "/b/Trips/Rome.md",
        "/c/b/Rome.md",
    ];
    let names = Names::new(&["/a", "/b", "/c/b"], all.iter().map(Path::new));
    let goes = |from: &str, to: &str| match names.goes(Path::new(from), to, Form::Brackets) {
        Goes::Note(note) => note.to_string_lossy().into_owned(),
        Goes::Gone { path, .. } => format!("gone, {}", with_slashes(&path.unwrap_or_default())),
        Goes::Elsewhere => "elsewhere".to_owned(),
    };
    // The nearest to the top of any is in /b.
    assert_eq!(goes("/a/x.md", "Bread"), "/a/Letters/Bread.md");
    assert_eq!(goes("/b/x.md", "Bread"), "/b/Bread.md");
    assert_eq!(goes("/b/x.md", "Oslo"), "/a/Oslo.md");
    assert_eq!(goes("/b/x.md", "Letters/Bread"), "/a/Letters/Bread.md");
    assert_eq!(goes("/b/x.md", "Paris"), "gone, /b/Paris.md");
    assert_eq!(goes("/b/x.md", "In/Paris"), "gone, /b/In/Paris.md");
    // Every note can be written so that the link goes there and nowhere else.
    for from in ["/a/x.md", "/a/Letters/x.md", "/b/x.md", "/c/b/x.md"] {
        for note in all {
            let to = names.in_brackets(Path::new(from), Path::new(note));
            let to = to.unwrap_or_else(|| panic!("{note} from {from}"));
            assert_eq!(goes(from, &to), note, "[[{to}]] from {from}");
        }
    }
}

#[test]
fn links_follow_a_note_to_another_folder_of_notes() {
    let names = |notes: &[&str]| Names::new(&["/a", "/b"], notes.iter().map(Path::new));
    let before = names(&["/a/Oslo.md", "/a/x.md", "/b/T/Oslo.md"]);
    let after = names(&["/b/Oslo.md", "/a/x.md", "/b/T/Oslo.md"]);
    let moved = Move {
        from: Path::new("/a/Oslo.md"),
        to: Path::new("/b/Oslo.md"),
        before: &before,
        after: &after,
    };
    let text = "[[Oslo]] [o](Oslo.md)";
    let anew = with_pieces(text, &moved.pieces(Path::new("/a/x.md"), text));
    assert_eq!(anew, "[[Oslo]] [o](../b/Oslo.md)");
    let goes = after.goes(Path::new("/a/x.md"), "Oslo", Form::Brackets);
    assert_eq!(goes, Goes::Note("/b/Oslo.md".into()));
}

#[test]
fn notes_that_differ_only_in_capitals_are_two() {
    let root = PathBuf::from("/n");
    let all = ["/n/a.md", "/n/Note.md", "/n/note.md"].map(PathBuf::from);
    let names = Names::new(&[&root], all.iter().map(PathBuf::as_path));
    let goes = |names: &Names, to: &str| names.goes(&all[0], to, Form::Markdown);
    assert_eq!(goes(&names, "Note.md"), Goes::Note(all[1].clone()));
    assert_eq!(goes(&names, "note.md"), Goes::Note(all[2].clone()));
    // Any one will do for a name that neither has.
    assert!(matches!(goes(&names, "NOTE.md"), Goes::Note(_)));
    for (from, stays) in [(&all[2], &all[1]), (&all[1], &all[2])] {
        let other = Path::new("/n/other.md");
        let after = names.moved(from, other);
        let stays_as = stays.file_name().unwrap().to_str().unwrap();
        assert_eq!(goes(&after, stays_as), Goes::Note(stays.clone()));
        let moved = Move {
            from,
            to: other,
            before: &names,
            after: &after,
        };
        // Only the link to the one that moved is written again.
        let pieces = moved.pieces(&all[0], "[x](Note.md) and [y](note.md)");
        assert_eq!(format!("{pieces:?}").matches("other").count(), 1);
    }
}

#[cfg(windows)]
#[test]
fn from_one_disk_to_another_goes_the_whole_address() {
    let to = |file: &str| address(Path::new(r"C:\Notes\Work"), Path::new(file));
    assert_eq!(to(r"C:\Notes\Plan.md"), "../Plan.md");
    assert_eq!(
        to(r"D:\Old notes\Plan.md"),
        "file:///D:/Old%20notes/Plan.md"
    );
    assert_eq!(to(r"\\server\notes\Plan.md"), "file://server/notes/Plan.md");
}
