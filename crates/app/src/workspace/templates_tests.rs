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

/// As the menu bar's icon does it.
fn today_opens(cx: &mut VisualTestContext) {
    cx.dispatch_action(OpenToday);
    cx.run_until_parked();
}

#[gpui::test]
async fn today_opens_from_anywhere(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    let today = format!("Journal/{}.md", dates::file_name());
    today_opens(cx);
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
    today_opens(cx);
    assert_eq!(open_path(&desk, cx), desk.path(&today));
    today_opens(cx);
    assert_eq!(desk.text(cx), written);
    assert_eq!(desk.read(&today), written);
    // It is in the list with everything else, and no templates were made.
    assert_eq!(listed(&desk, cx).len(), 2);
    assert!(!desk.path("Templates").exists());
}

#[gpui::test]
async fn today_with_a_lost_file_keeps_its_words(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    today_opens(cx);
    cx.simulate_input("walked");
    desk.wait(cx);
    let words = desk.text(cx);
    let path = desk.path(&format!("Journal/{}.md", dates::file_name()));
    fs::remove_file(&path).unwrap();
    desk.look(cx);
    today_opens(cx);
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

fn sheets(desk: &Desk, cx: &mut VisualTestContext) -> (Vec<String>, Option<usize>) {
    desk.workspace.read_with(cx, |this, _| {
        let names = this.sheets.iter().map(|it| it.template.name.clone());
        (names.collect(), this.daily_sheet())
    })
}

fn daily(desk: &Desk, cx: &mut VisualTestContext) -> String {
    let (names, daily) = sheets(desk, cx);
    daily.map(|ix| names[ix].clone()).unwrap_or_default()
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
async fn the_daily_note_is_one_of_the_templates(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    assert_eq!(sheets(&desk, cx).0, ["Journal", "Meeting", "Project"]);
    assert_eq!(daily(&desk, cx), "Journal");
    desk.workspace.update_in(cx, |this, window, cx| {
        this.set_daily("Meeting", window, cx);
    });
    // Chosen like any other, it is the day's one note.
    for _ in 0..2 {
        press("cmd-shift-n", cx);
        cx.simulate_input("meet");
        press("enter", cx);
        assert_eq!(store::title(&open_path(&desk, cx)), dates::file_name());
    }
    assert!(desk.text(cx).contains("## People"));
    // And the one that was daily is like the others now.
    press("cmd-shift-n", cx);
    cx.simulate_input("jour");
    press("enter", cx);
    assert_eq!(open_path(&desk, cx), desk.path("Journal.md"));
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
async fn a_template_that_goes_hands_the_day_on(cx: &mut TestAppContext) {
    let (desk, cx) = Desk::open(&[("a.md", "a")], cx);
    desk.show("a.md", cx);
    fs::create_dir(desk.path("Templates")).unwrap();
    for name in ["Morning", "Evening", "Trip"] {
        fs::write(desk.path(&format!("Templates/{name}.md")), "x").unwrap();
    }
    desk.look(cx);
    assert_eq!(sheets(&desk, cx).0, ["Evening", "Morning", "Trip"]);
    // Ours is gone, so it is the first.
    assert_eq!(daily(&desk, cx), "Evening");
    let gone = |name: &str, cx: &mut VisualTestContext| {
        let path = desk.path(&format!("Templates/{name}.md"));
        fs::remove_file(&path).unwrap();
        let told = desk.workspace.update_in(cx, |this, window, cx| {
            this.template_thrown(&path, window, cx)
        });
        desk.look(cx);
        told
    };
    assert_eq!(gone("Trip", cx), ("Trip is in the Trash.".to_owned(), None));
    let (says, before) = gone("Evening", cx);
    assert_eq!(
        says,
        "Evening is in the Trash. Your daily note now starts with Morning."
    );
    assert_eq!(before.as_deref(), Some("Evening"));
    assert_eq!(daily(&desk, cx), "Morning");
    // It goes with the template's name, too.
    let path = desk.path("Templates/Morning.md");
    desk.workspace.update_in(cx, |this, window, cx| {
        this.change_place(path, Change::Title("Dawn".into()), window, cx);
    });
    cx.run_until_parked();
    desk.look(cx);
    assert_eq!(daily(&desk, cx), "Dawn");
    let kept = desk
        .workspace
        .read_with(cx, |this, _| this.settings.daily_template.clone());
    assert_eq!(kept, "Dawn");
    // Without any, a day begins with its date, and the next one made is it.
    assert_eq!(gone("Dawn", cx).0, "Dawn is in the Trash.");
    assert_eq!(daily(&desk, cx), "");
    today_opens(cx);
    assert!(desk.text(cx).starts_with("# "));
    desk.workspace
        .update_in(cx, |this, window, cx| this.new_template(window, cx));
    cx.run_until_parked();
    desk.look(cx);
    assert_eq!(daily(&desk, cx), "New template");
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
    let names = sheets(&desk, cx).0;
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

#[gpui::test]
async fn a_daily_note_is_shown_and_found_by_its_date(cx: &mut TestAppContext) {
    use crate::formats::DateFormat;
    let (desk, cx) = Desk::open(&[("a.md", "december"), ("b.md", "29")], cx);
    fs::create_dir(desk.path("Journal")).unwrap();
    for day in ["2025-12-29", "2025-12-30"] {
        fs::write(desk.path(&format!("Journal/{day}.md")), "walked").unwrap();
    }
    desk.look(cx);
    Desk::read_all(cx);
    let day = desk.path("Journal/2025-12-29.md");
    for typed in [
        "2025-12-29",
        "december 29",
        "29 december 2025",
        "monday, december 29, 2025",
        "dec 29",
        "mon 29",
    ] {
        desk.show("a.md", cx);
        press("cmd-p", cx);
        cx.simulate_input(typed);
        press("enter", cx);
        assert_eq!(open_path(&desk, cx), day, "{typed}");
    }
    let names = |cx: &mut VisualTestContext| {
        desk.workspace.read_with(cx, |this, _| {
            let mut entries = this.notes.iter();
            let entry = entries.find(|entry| entry.path == day).expect("the day");
            (this.name_of(entry, 2026), this.name_on_screen(&day))
        })
    };
    let first = "Monday, December 29, 2025".to_owned();
    assert_eq!(names(cx), (first.clone(), first));
    desk.workspace.update_in(cx, |this, window, cx| {
        this.change_settings(window, cx, |it| it.date_format = DateFormat::Day);
    });
    let other = "Monday, 29 December 2025".to_owned();
    assert_eq!(names(cx), (other.clone(), other));
    // Its file is as it was, and its name is that of the file.
    assert_eq!(desk.read("Journal/2025-12-29.md"), "walked");
    let field = desk.workspace.update_in(cx, |this, window, cx| {
        this.start_renaming(day.clone(), window, cx);
        let field = this.renaming.as_ref().expect("a field").editor.clone();
        field.read(cx).text().to_string()
    });
    assert_eq!(field, "2025-12-29");
    press("enter", cx);
    assert!(day.exists());
}
