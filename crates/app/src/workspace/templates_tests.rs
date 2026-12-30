use super::tests::Desk;
use super::*;
use crate::dates;
use crate::editor::InsertDate;
use gpui::{TestAppContext, VisualTestContext};
use std::fs;

fn press(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

fn listed(desk: &Desk, cx: &mut VisualTestContext) -> Vec<String> {
    desk.workspace.read_with(cx, |this, _| {
        let title = |ix: &usize| this.notes[*ix].title.clone();
        let mut all: Vec<_> = this.listed.iter().map(title).collect();
        all.sort();
        all
    })
}

fn open_path(desk: &Desk, cx: &mut VisualTestContext) -> PathBuf {
    let open = |this: &Workspace, _: &App| this.note.as_ref().unwrap().path.clone();
    desk.workspace.read_with(cx, open)
}

#[gpui::test]
async fn a_note_starts_from_a_template(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    press("cmd-shift-n", cx);
    cx.simulate_input("meet");
    press("enter", cx);
    assert_eq!(open_path(&desk, cx), desk.path("Meeting.md"));
    assert!(desk.read("Meeting.md").starts_with("# Meeting\n"));
    cx.simulate_input("An");
    desk.wait(cx);
    assert!(desk.read("Meeting.md").contains("## People\n\n- An\n"));
    press("cmd-shift-n", cx);
    cx.simulate_input("meet");
    press("enter", cx);
    assert_eq!(open_path(&desk, cx), desk.path("Meeting 2.md"));
    // Each starts a note of its own, as often as it is asked for.
    for name in ["Journal.md", "Journal 2.md"] {
        press("cmd-shift-n", cx);
        cx.simulate_input("jour");
        press("enter", cx);
        assert_eq!(open_path(&desk, cx), desk.path(name));
    }
}

fn sheets(desk: &Desk, cx: &mut VisualTestContext) -> Vec<String> {
    desk.workspace.read_with(cx, |this, _| {
        let names = this.sheets.iter().map(|it| it.template.name.clone());
        names.collect()
    })
}

/// Does what a template's own button in the settings does.
fn with(
    desk: &Desk,
    name: &str,
    cx: &mut VisualTestContext,
    act: impl FnOnce(&mut Workspace, &Template, &mut Window, &mut Context<Workspace>),
) {
    desk.workspace.update_in(cx, |this, window, cx| {
        let sheet = this.sheets.iter().find(|it| it.template.name == name);
        let template = sheet.expect("a template").template.clone();
        act(this, &template, window, cx);
    });
    cx.run_until_parked();
}

fn change(desk: &Desk, name: &str, cx: &mut VisualTestContext) {
    cx.dispatch_action(EditTemplate);
    cx.run_until_parked();
    with(desk, name, cx, Workspace::change_template);
}

fn says(desk: &Desk, cx: &mut VisualTestContext) -> String {
    let says = |this: &Workspace, _: &App| this.message.as_ref().map(|(_, says)| says.to_string());
    desk.workspace.read_with(cx, says).unwrap_or_default()
}

fn in_settings(desk: &Desk, cx: &mut VisualTestContext) -> bool {
    desk.workspace.read_with(cx, |this, _| {
        let kind = this.screen.as_ref().map(|screen| screen.kind);
        kind == Some(settings::Kind::Templates)
    })
}

#[gpui::test]
async fn templates_are_changed_as_notes_are(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    change(&desk, "Project", cx);
    assert_eq!(open_path(&desk, cx), desk.path("Templates/Project.md"));
    press("cmd-a", cx);
    cx.simulate_input("{{title}} of mine");
    // Before it is saved, and while it is open.
    press("cmd-shift-n", cx);
    cx.simulate_input("proj");
    press("enter", cx);
    assert_eq!(open_path(&desk, cx), desk.path("Project.md"));
    assert_eq!(desk.read("Project.md"), "Project of mine");
    assert_eq!(desk.read("Templates/Project.md"), "{{title}} of mine");
    desk.look(cx);
    // They are in the folders, and nowhere in the way.
    assert_eq!(listed(&desk, cx), ["Project", "a"]);
    let tags = |this: &Workspace, _: &App| this.library.unread() + this.notes.len();
    assert_eq!(desk.workspace.read_with(cx, tags), 5);
    press("cmd-p", cx);
    cx.simulate_input("of mine");
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    press("enter", cx);
    assert_eq!(open_path(&desk, cx), desk.path("Project.md"));
    press("cmd-3", cx);
    let folders = |this: &Workspace, _: &App| this.tree.len();
    assert_eq!(desk.workspace.read_with(cx, folders), 3);
}

#[gpui::test]
async fn any_note_can_be_a_template(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("Trip.md", "# {{title}}\n\n- ")], cx);
    desk.show("Trip.md", cx);
    cx.dispatch_action(SaveAsTemplate);
    cx.run_until_parked();
    assert_eq!(desk.read("Templates/Trip.md"), "# {{title}}\n\n- ");
    desk.look(cx);
    press("cmd-shift-n", cx);
    cx.simulate_input("trip");
    press("enter", cx);
    assert_eq!(desk.read("Trip 2.md"), "# Trip 2\n\n- ");
    // Ours are still there to choose.
    assert!(desk.path("Templates/Meeting.md").exists());
}

#[gpui::test]
async fn a_template_can_be_renamed(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    fs::create_dir(desk.path("Templates")).unwrap();
    fs::write(desk.path("Templates/Trip.md"), "x").unwrap();
    desk.look(cx);
    desk.show("Templates/Trip.md", cx);
    press("f2", cx);
    press("cmd-a", cx);
    cx.simulate_input("Travel");
    press("enter", cx);
    assert!(desk.path("Templates/Travel.md").exists());
}

#[gpui::test]
async fn the_arrows_go_every_way_among_the_templates(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    let open = |keys: &str, cx: &mut VisualTestContext| {
        press("cmd-shift-n", cx);
        press(keys, cx);
        press("enter", cx);
        store::title(&open_path(&desk, cx))
    };
    assert_eq!(open("right", cx), "Meeting");
    assert_eq!(open("left", cx), "Project");
    assert_eq!(open("tab tab left", cx), "Meeting 2");
    // There is one line of them.
    assert_eq!(open("down right up", cx), "Meeting 3");
    press("cmd-shift-n", cx);
    press("escape", cx);
    assert!(
        desk.workspace
            .read_with(cx, |this, _| this.finder.is_none())
    );
    press("cmd-shift-n", cx);
    press("cmd-shift-n", cx);
    assert!(
        desk.workspace
            .read_with(cx, |this, _| this.finder.is_none())
    );
}

#[gpui::test]
async fn a_template_that_goes_or_is_renamed_is_followed(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    desk.show("a.md", cx);
    fs::create_dir(desk.path("Templates")).unwrap();
    for name in ["Morning", "Trip"] {
        fs::write(desk.path(&format!("Templates/{name}.md")), "x").unwrap();
    }
    desk.look(cx);
    assert_eq!(sheets(&desk, cx), ["Morning", "Trip"]);
    let trip = desk.path("Templates/Trip.md");
    fs::remove_file(&trip).unwrap();
    // Even while they are being read.
    let told = desk.workspace.update(cx, |this, cx| {
        this.read_sheets(cx);
        this.template_thrown(&trip)
    });
    cx.run_until_parked();
    assert_eq!(told, "Trip is in the Trash.");
    assert_eq!(sheets(&desk, cx), ["Morning"]);
    let path = desk.path("Templates/Morning.md");
    desk.workspace.update_in(cx, |this, window, cx| {
        this.change_place(path, Change::Title("Dawn".into()), window, cx);
    });
    cx.run_until_parked();
    desk.look(cx);
    assert_eq!(sheets(&desk, cx), ["Dawn"]);
}

#[gpui::test]
async fn a_new_template_has_its_name_typed_first(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    desk.show("a.md", cx);
    cx.dispatch_action(EditTemplate);
    cx.run_until_parked();
    assert!(in_settings(&desk, cx));
    desk.workspace
        .update_in(cx, |this, window, cx| this.new_template(window, cx));
    cx.run_until_parked();
    assert!(!in_settings(&desk, cx));
    cx.simulate_input("Recipe");
    press("enter", cx);
    assert_eq!(open_path(&desk, cx), desk.path("Templates/Recipe.md"));
    // Return went on to the words. The date is one that is filled in later.
    cx.dispatch_action(InsertDate);
    cx.simulate_input("!");
    desk.wait(cx);
    assert_eq!(desk.read("Templates/Recipe.md"), "{{date}}!");
    // Back to the settings, and the note from before is behind them.
    press("escape", cx);
    assert!(in_settings(&desk, cx));
    press("escape", cx);
    assert_eq!(open_path(&desk, cx), desk.path("a.md"));
    // In a note it is the date itself.
    press("cmd-up", cx);
    cx.dispatch_action(InsertDate);
    let today = dates::now(crate::formats::DateFormat::Month).date;
    assert_eq!(desk.text(cx), format!("{today}a"));
}

#[gpui::test]
async fn a_copy_of_a_template_is_beside_it(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    with(&desk, "Meeting", cx, |this, template, window, cx| {
        this.copy_template(template, false, window, cx);
    });
    desk.look(cx);
    let names = sheets(&desk, cx);
    assert_eq!(names, ["Journal", "Meeting", "Meeting copy", "Project"]);
    let read = |name: &str| desk.read(&format!("Templates/{name}.md"));
    assert_eq!(read("Meeting"), read("Meeting copy"));
    // From the page it opens, to be named.
    change(&desk, "Project", cx);
    with(&desk, "Project", cx, |this, template, window, cx| {
        this.copy_template(template, true, window, cx);
    });
    cx.simulate_input("Plan");
    press("enter", cx);
    assert_eq!(open_path(&desk, cx), desk.path("Templates/Plan.md"));
}

#[gpui::test]
async fn a_new_template_can_be_opened_at_once(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("Trip.md", "to {{title}}"), ("b.md", "b")], cx);
    desk.show("b.md", cx);
    let path = desk.path("Trip.md");
    desk.workspace
        .update(cx, |this, cx| this.save_note_as_template(path, cx));
    cx.run_until_parked();
    assert_eq!(says(&desk, cx), "\u{201c}Trip\u{201d} is now a template.");
    desk.workspace
        .update_in(cx, |this, window, cx| this.open_made(window, cx));
    cx.run_until_parked();
    assert_eq!(open_path(&desk, cx), desk.path("Templates/Trip.md"));
    assert_eq!(says(&desk, cx), "");
}

#[gpui::test]
async fn the_plus_has_everything_there_is_to_start(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    let open = |cx: &mut VisualTestContext| {
        desk.workspace
            .update_in(cx, |this, window, cx| this.show_new_menu(window, cx));
        cx.run_until_parked();
    };
    open(cx);
    let names = desk.workspace.read_with(cx, |this, _| {
        this.context.now.as_ref().expect("a menu").names()
    });
    let all = [
        "Blank Note",
        "Choose a Template\u{2026}",
        "-",
        "Journal",
        "Meeting",
        "Project",
        "-",
        "Manage Templates\u{2026}",
    ];
    assert_eq!(names, all);
    press("m enter", cx);
    assert_eq!(open_path(&desk, cx), desk.path("Meeting.md"));
    open(cx);
    press("up enter", cx);
    assert!(in_settings(&desk, cx));
}

/// Down and up again, as a button needs it.
fn push(key: &'static str, cx: &mut VisualTestContext) {
    let keystroke = gpui::Keystroke::parse(key).unwrap();
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui::KeyUpEvent { keystroke });
    cx.run_until_parked();
}

fn offering(desk: &Desk, cx: &mut VisualTestContext) -> bool {
    desk.workspace.read_with(cx, |this, cx| {
        let side = this.state.open.at();
        this.is_offering(side, cx)
    })
}

#[gpui::test]
async fn an_empty_note_takes_a_template(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a"), ("Meeting.md", "mine")], cx);
    desk.show("a.md", cx);
    assert!(!offering(&desk, cx));
    press("down", cx);
    press("cmd-n", cx);
    desk.look(cx);
    assert_eq!(open_path(&desk, cx), desk.path("Untitled.md"));
    assert!(offering(&desk, cx));
    // From the keyboard, past the first to the second.
    press("down right", cx);
    push("enter", cx);
    desk.wait(cx);
    desk.look(cx);
    // The same note, with the name it would have had.
    assert_eq!(open_path(&desk, cx), desk.path("Meeting 2.md"));
    assert!(!desk.path("Untitled.md").exists());
    assert_eq!(desk.read("Meeting.md"), "mine");
    assert_eq!(listed(&desk, cx), ["Meeting", "Meeting 2", "a"]);
    assert!(!offering(&desk, cx));
    // The keyboard is where the first words belong.
    cx.simulate_input("An");
    desk.wait(cx);
    let text = desk.read("Meeting 2.md");
    assert!(text.starts_with("# Meeting 2\n"), "{text}");
    assert!(text.contains("## People\n\n- An\n"), "{text}");
}

#[gpui::test]
async fn an_empty_note_with_a_name_keeps_it(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("Tuesday.md", "")], cx);
    desk.show("Tuesday.md", cx);
    with(&desk, "Meeting", cx, Workspace::fill_from);
    desk.wait(cx);
    assert_eq!(open_path(&desk, cx), desk.path("Tuesday.md"));
    assert!(desk.read("Tuesday.md").starts_with("# Tuesday\n"));
    // One undo, and it is empty again.
    press("cmd-z", cx);
    desk.wait(cx);
    assert_eq!(desk.read("Tuesday.md"), "");
    assert!(offering(&desk, cx));
}

#[gpui::test]
async fn a_note_with_words_is_never_filled(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "")], cx);
    desk.show("a.md", cx);
    press("down up", cx);
    cx.simulate_input("x");
    assert!(!offering(&desk, cx));
    with(&desk, "Meeting", cx, Workspace::fill_from);
    desk.wait(cx);
    assert_eq!(desk.read("a.md"), "x");
}

#[gpui::test]
async fn all_the_templates_can_fill_an_empty_note(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    press("cmd-n", cx);
    desk.look(cx);
    press("down right right right right", cx);
    push("enter", cx);
    cx.simulate_input("proj");
    press("enter", cx);
    desk.wait(cx);
    assert_eq!(open_path(&desk, cx), desk.path("Project.md"));
    assert!(!desk.path("Untitled.md").exists());
}
