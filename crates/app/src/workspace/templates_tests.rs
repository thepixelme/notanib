use super::tests::Desk;
use super::*;
use crate::dates;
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
async fn one_shortcut_opens_today(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    let today = format!("Journal/{}.md", dates::file_name());
    press("cmd-j", cx);
    assert_eq!(open_path(&desk, cx), desk.path(&today));
    let made = desk.read(&today);
    assert!(made.starts_with("# "), "{made}");
    assert!(!made.contains("{{"), "{made}");
    // The caret is where the day's words go.
    cx.simulate_input("walked");
    desk.wait(cx);
    let with_it = made.replacen("## Today\n\n", "## Today\n\nwalked", 1);
    assert_eq!(desk.read(&today), with_it);
    // From somewhere else it comes back to the same one, as it was left.
    let written = desk.read(&today);
    desk.show("a.md", cx);
    press("cmd-j", cx);
    assert_eq!(open_path(&desk, cx), desk.path(&today));
    press("cmd-j", cx);
    assert_eq!(desk.text(cx), written);
    assert_eq!(desk.read(&today), written);
    // It is in the list with everything else, and no templates were made.
    assert_eq!(listed(&desk, cx).len(), 2);
    assert!(!desk.path("Templates").exists());
}

#[gpui::test]
async fn today_with_a_lost_file_keeps_its_words(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    press("cmd-j", cx);
    cx.simulate_input("walked");
    desk.wait(cx);
    let words = desk.text(cx);
    let path = desk.path(&format!("Journal/{}.md", dates::file_name()));
    fs::remove_file(&path).unwrap();
    desk.look(cx);
    press("cmd-j", cx);
    assert_eq!(desk.text(cx), words);
    assert!(!path.exists());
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
    // The one for the journal is today's entry.
    press("cmd-shift-n", cx);
    cx.simulate_input("jour");
    press("enter", cx);
    assert_eq!(store::title(&open_path(&desk, cx)), dates::file_name());
}

#[gpui::test]
async fn templates_are_changed_as_notes_are(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    cx.dispatch_action(EditTemplate);
    cx.run_until_parked();
    cx.simulate_input("proj");
    press("enter", cx);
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
