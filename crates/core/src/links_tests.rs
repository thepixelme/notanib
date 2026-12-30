use super::*;
use proptest::prelude::*;

fn names(notes: &[&str]) -> Names {
    Names::new(Path::new("/n"), notes.iter().map(Path::new))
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
