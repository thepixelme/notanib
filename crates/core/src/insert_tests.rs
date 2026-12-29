use super::*;
use crate::format::tests::Desk;

fn done(from: &str, change: impl Fn(&Page, Selection) -> Change) -> String {
    let mut desk = Desk::new(from);
    let change = change(&desk.page(), desk.selection);
    desk.make(change);
    desk.shown()
}

#[test]
fn a_line_gets_a_line_of_its_own() {
    let rule = |from| done(from, |page, at| page.insert_rule(at));
    assert_eq!(rule("¦"), "---\n¦");
    assert_eq!(rule("a¦"), "a\n\n---\n¦");
    assert_eq!(rule("a\n¦\nb"), "a\n\n---\n¦\nb");
    assert_eq!(rule("a¦b\n\nc"), "ab\n\n---\n¦\nc");
    // Not into the middle of something.
    assert_eq!(rule("```\na¦\nb\n```\n"), "```\na\nb\n```\n\n---\n¦");
    assert_eq!(rule("O¦ne\n===\n"), "One\n===\n\n---\n¦");
}

#[test]
fn a_table_is_ready_to_write_in() {
    let table = |from| done(from, |page, at| page.insert_table(at, 2, 2));
    assert_eq!(table("a¦"), "a\n\n| ¦ |  |\n| --- | --- |\n|  |  |\n");
    let desk = Desk::new("¦");
    let change = desk.page().insert_table(desk.selection, 3, 4);
    let marks = crate::markdown::highlight(&change.text);
    assert_eq!(marks.tables[0].rows.len(), 4);
    assert_eq!(marks.tables[0].aligns.len(), 3);
}

#[test]
fn a_picture_with_any_name_is_found_again() {
    for name in ["a.png", "a b.png", "ảnh (1).png", "a|b.png", "100%.png"] {
        let desk = Desk::new("¦");
        let change = desk.page().insert_picture(desk.selection, "a [b]", name);
        let marks = crate::markdown::highlight(&change.text);
        assert_eq!(marks.pictures.len(), 1, "{name}");
        assert!(!change.text.contains("[b]"));
    }
}

#[test]
fn footnotes_go_to_the_foot() {
    let note = |from| done(from, |page, at| page.insert_footnote(at).unwrap());
    assert_eq!(note("a¦ b"), "a[^1] b\n\n[^1]: ¦");
    assert_eq!(note("a¦ b\n"), "a[^1] b\n\n[^1]: ¦");
    assert_eq!(note("a[^1]¦\n\n[^1]: b\n"), "a[^1][^2]\n\n[^1]: b\n[^2]: ¦");
}

#[test]
fn what_starts_under_a_table_stands_apart_from_it() {
    use crate::format::Block;
    let table = "| a |\n|---|\n| b |\n";
    for (block, line) in [
        (Block::Bullets, "- ¦"),
        (Block::Heading(1), "# ¦"),
        (Block::Quote, "> ¦"),
    ] {
        let after = done(&format!("{table}¦"), |page, at| page.set_block(at, block));
        assert_eq!(after, format!("{table}\n{line}"));
    }
}
