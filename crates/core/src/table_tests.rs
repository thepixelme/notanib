use super::*;
use crate::format::tests::Desk;
use proptest::prelude::*;

const TABLE: &str = "| a | b |\n| --- | --- |\n| c | d |";

fn typed(from: &str, text: &str) -> String {
    Desk::new(from).typed(text).shown()
}

fn tab(from: &str, back: bool) -> String {
    let mut desk = Desk::new(from);
    let change = desk.page().indent(desk.selection, back).unwrap();
    desk.make(change);
    desk.shown()
}

fn edited(from: &str, edit: TableEdit) -> String {
    let mut desk = Desk::new(from);
    let change = desk.page().edit_table(desk.selection, edit).unwrap();
    desk.make(change);
    desk.shown()
}

#[test]
fn typing_stays_in_a_cell() {
    let under = "\n|---|---|\n";
    assert_eq!(
        typed(&format!("| a¦ | b |{under}"), " c"),
        format!("| a c¦ | b |{under}")
    );
    assert_eq!(
        typed(&format!("| ¦ | b |{under}"), "x"),
        format!("| x¦ | b |{under}")
    );
    assert_eq!(
        typed(&format!("|¦| b |{under}"), "x"),
        format!("| x¦ | b |{under}")
    );
    assert_eq!(
        typed(&format!("|a¦|b|{under}"), "|"),
        format!("|a\\|¦ |b|{under}")
    );
    // Bold in a cell stays in it.
    assert_eq!(
        typed(&format!("| **a¦** | b |{under}"), "c"),
        format!("| **ac¦** | b |{under}")
    );
    assert_eq!(
        Desk::new(&format!("| a¦ | b |{under}")).backspace().shown(),
        format!("| ¦ | b |{under}")
    );
}

#[test]
fn tab_and_return_go_from_cell_to_cell() {
    assert_eq!(
        tab("| a¦ | b |\n|---|---|\n| c | d |", false),
        "| a | b¦ |\n|---|---|\n| c | d |"
    );
    assert_eq!(
        tab("| a | b¦ |\n|---|---|\n| c | d |", false),
        "| a | b |\n|---|---|\n| c¦ | d |"
    );
    assert_eq!(
        tab("| a | b |\n|---|---|\n| c¦ | d |", true),
        "| a | b¦ |\n|---|---|\n| c | d |"
    );
    assert_eq!(
        tab("| a | b |\n|---|---|\n| c | d¦ |\n\ne", false),
        "| a | b |\n|---|---|\n| c | d |\n| ¦ |  |\n\ne"
    );
    assert_eq!(
        typed("| a | b¦ |\n|---|---|\n| c | d |", "\n"),
        "| a | b |\n|---|---|\n| c | d¦ |"
    );
    let out = typed("| a | b |\n|---|---|\n| c | d¦ |", "\nx");
    assert_eq!(out, "| a | b |\n|---|---|\n| c | d |\n\nx¦");
    assert_eq!(
        typed("| a |\n|---|\n| b |\n|  ¦|", "\n"),
        "| a |\n|---|\n| b |\n¦"
    );
}

#[test]
fn what_is_around_a_table_stays_out_of_it() {
    assert_eq!(typed(&format!("{TABLE}\n¦"), "x"), format!("{TABLE}\n\nx¦"));
    // But a bar goes on with it.
    assert_eq!(typed(&format!("{TABLE}\n¦"), "|"), format!("{TABLE}\n|¦"));
    let desk = Desk::new(&format!("{TABLE}\n\n¦x")).backspace();
    assert_eq!(desk.buffer.rope().to_string(), format!("{TABLE}\n\nx"));
    let desk = Desk::new(&format!("{TABLE}\n¦")).backspace();
    assert_eq!(desk.shown(), "| a | b |\n| --- | --- |\n| c | d¦ |");
}

#[test]
fn a_selection_takes_words_or_whole_rows() {
    let gone = |from: &str| {
        let mut desk = Desk::new(from);
        let change = desk.page().write(desk.selection.range(), "", None);
        desk.make(change);
        desk.buffer.rope().to_string()
    };
    assert_eq!(
        gone("| ‹a | b› |\n|---|---|\n| c | d |"),
        "|  |  |\n|---|---|\n| c | d |"
    );
    assert_eq!(gone("x\n\n‹| a |\n|---|\n| c |\n›\ny"), "x\n\n\ny");
    assert_eq!(gone("| a |\n|---|\n‹| c |\n›| d |"), "| a |\n|---|\n| d |");
    assert_eq!(gone("x‹y\n\n| a› b |\n|---|"), "x\n\n|  b |\n|---|");
}

#[test]
fn rows_and_columns_come_and_go() {
    use TableEdit::*;
    let text = "| a | b¦ |\n| --- | --- |\n| c | d |";
    assert_eq!(
        edited(text, RowBelow),
        "| a | b |\n| --- | --- |\n| ¦ |  |\n| c | d |"
    );
    assert_eq!(
        edited(text, ColumnAfter),
        "| a | b | ¦ |\n| --- | --- | --- |\n| c | d |  |"
    );
    assert_eq!(
        edited(text, ColumnBefore),
        "| a | ¦ | b |\n| --- | --- | --- |\n| c |  | d |"
    );
    assert_eq!(edited(text, DeleteColumn), "| a¦ |\n| --- |\n| c |");
    assert_eq!(edited(text, DeleteRow), "| c | d¦ |\n| --- | --- |");
    assert_eq!(
        edited(text, Align(crate::markdown::Align::Right)),
        "| a | b¦ |\n| --- | --: |\n| c | d |"
    );
    let first = "| a¦ | b |\n| --- | --- |\n| c | d |";
    assert_eq!(
        edited(first, ColumnBefore),
        "| ¦ | a | b |\n| --- | --- | --- |\n|  | c | d |"
    );
    assert_eq!(
        edited(first, ColumnAfter),
        "| a | ¦ | b |\n| --- | --- | --- |\n| c |  | d |"
    );
    assert_eq!(edited(first, DeleteColumn), "| b¦ |\n| --- |\n| d |");
    let last = "| a |\n|---|\n| b |\n| c¦ |";
    assert_eq!(edited(last, DeleteRow), "| a |\n|---|\n| b¦ |");
    assert_eq!(edited(last, RowAbove), "| a |\n|---|\n| b |\n| ¦ |\n| c |");
    assert_eq!(
        edited("x\n\n| a¦ |\n|---|\n\ny", DeleteTable),
        "x\n\n¦\n\ny"
    );
}

proptest! {
    /// Whatever is typed, chosen or taken out in a table, it stays a table with
    /// as many columns.
    #[test]
    fn a_table_stays_a_table(
        cells in proptest::collection::vec("[ab*` ]{0,4}", 6),
        a in 0usize..70, b in 0usize..70, text in "([a |*`-]|\n){0,4}",
    ) {
        let row = |ix: usize| format!("| {} | {} |", cells[ix], cells[ix + 1]);
        let note = format!("x\n\n{}\n| --- | --- |\n{}\n{}\n\ny", row(0), row(2), row(4));
        let mut desk = Desk::new(&format!("¦{note}"));
        prop_assume!(desk.marks.tables.len() == 1 && desk.marks.tables[0].rows.len() == 3);
        let table = desk.marks.tables[0].range.clone();
        let place = |at: usize| desk.page().settle((table.start + at).min(table.end));
        let (a, b) = (place(a.min(b)), place(a.max(b)));
        let whole = desk.page().write(a..b, "", None);
        prop_assume!(whole.range.len() < table.len());
        let change = desk.page().write(a..b, &text, None);
        desk.make(change);
        let now = desk.buffer.rope().to_string();
        prop_assert_eq!(desk.marks.tables.len(), 1, "{:?}", now);
        prop_assert_eq!(desk.marks.tables[0].aligns.len(), 2);
        for row in &desk.marks.tables[0].rows {
            prop_assert_eq!(row.cells.len(), 2, "{:?}", now);
        }
        prop_assert!(now.starts_with("x\n\n|") && now.ends_with("|\n\ny"), "{:?}", now);
    }
}
