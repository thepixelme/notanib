//! Version History in Settings: whether versions are kept and how long, and
//! deleting them for good. docs/HISTORY.md, *How long* and *Deleting for good*.

use super::options::{Seen, line, small, switch};
use super::question::Question;
use super::settings::{Kind, quiet_button};
use super::*;
use crate::commands::{COMPUTER, TRASH};
use crate::ease::swap;
use notanib_core::history::History;

const TIMES: [(&str, Keep); 4] = [
    ("1 month", Keep::Month),
    ("6 months", Keep::HalfYear),
    ("1 year", Keep::Year),
    ("Forever", Keep::Forever),
];

impl Workspace {
    pub(super) fn show_version_settings(
        &mut self,
        _: &ShowVersionSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_screen(Kind::Versions, window, cx);
        self.show_kind(Kind::Versions, window, cx);
    }

    /// Counts them again, while Settings are there to say it.
    pub(super) fn count_versions(&mut self, cx: &mut Context<Self>) {
        if self.screen.is_none() {
            return;
        }
        let asked = self.keeper.ask(History::totals);
        let work = cx.background_spawn(async move { asked.recv().unwrap_or_default() });
        cx.spawn(async move |this, cx| {
            let totals = work.await;
            this.update(cx, |this, cx| {
                this.totals = Some(totals);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// On or off, and for how long. Asks first if this deletes any.
    pub(super) fn keep_versions(
        &mut self,
        on: bool,
        keep: Keep,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let set = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.change_settings(window, cx, |settings| {
                settings.version_history = on;
                settings.keep_versions = keep;
            });
            // Once those that are too old have gone.
            this.count_versions(cx);
        };
        let before = keep.before(SystemTime::now()).filter(|_| on);
        let Some(before) = before else {
            return set(self, window, cx);
        };
        let asked = self.keeper.ask(move |history| history.older_than(before));
        let work = cx.background_spawn(async move { asked.recv().unwrap_or_default() });
        cx.spawn_in(window, async move |this, cx| {
            let older = work.await;
            this.update_in(cx, |this, window, cx| {
                if older == 0 {
                    return set(this, window, cx);
                }
                let time = TIMES.iter().find(|(_, one)| *one == keep);
                let time = time.map_or("", |(name, _)| *name);
                let many = this.many(older, "older version");
                let question = Question {
                    title: format!("Keep versions for {time}?").into(),
                    says: format!(
                        "{many} will be deleted for good. Your current notes stay as they are. A backup of your {COMPUTER} may still have them."
                    )
                    .into(),
                    yes: "Delete Older Versions",
                    act: Rc::new(set),
                };
                this.ask_first(question, window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// "1 note", "12 notes".
    fn many(&self, count: usize, what: &str) -> String {
        let number = self.settings.number_format.write(count);
        let end = if count == 1 { "" } else { "s" };
        format!("{number} {what}{end}")
    }

    pub(super) fn delete_gone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(totals) = self.totals.filter(|it| it.gone_notes > 0) else {
            return;
        };
        let (notes, these) = match totals.gone_notes {
            1 => ("1 note".to_owned(), "this note"),
            many => (self.many(many, "note"), "these notes"),
        };
        let versions = self.many(totals.gone_versions, "version");
        let question = Question {
            title: "Delete versions of deleted notes?".into(),
            says: format!(
                "{versions} of {notes} will be deleted for good. You won\u{2019}t be able to find or restore {these} in notanib. A backup of your {COMPUTER} may still have them."
            )
            .into(),
            yes: "Delete Versions",
            act: Rc::new(|this, window, cx| {
                const SAYS: &str = "Versions of deleted notes deleted.";
                this.delete_for_good(SAYS, window, cx, History::forget_gone);
            }),
        };
        self.ask_first(question, window, cx);
    }

    pub(super) fn delete_all_versions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(totals) = self.totals.filter(|it| it.versions > 0) else {
            return;
        };
        let versions = self.many(totals.versions, "version");
        let notes = self.many(totals.notes, "note");
        let question = Question {
            title: "Delete all previous versions?".into(),
            says: format!(
                "{versions} of {notes} will be deleted for good. Your current notes stay as they are. A backup of your {COMPUTER} may still have them."
            )
            .into(),
            yes: "Delete All",
            act: Rc::new(|this, window, cx| {
                const SAYS: &str = "All previous versions deleted.";
                this.delete_for_good(SAYS, window, cx, History::forget_all);
            }),
        };
        self.ask_first(question, window, cx);
    }

    // Drawing.

    pub(super) fn versions_page(
        &self,
        width: f32,
        seen: &Seen,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        div()
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(self.card(
                width,
                theme,
                vec![self.keep_row(theme, cx), self.time_row(seen, theme, cx)],
            ))
            .child(self.card(
                width,
                theme,
                vec![self.gone_row(theme, cx), self.all_row(theme, cx)],
            ))
    }

    fn keep_row(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        const NAME: &str = "Keep previous versions";
        let on = self.settings.version_history;
        let says = swap("keep-says", on, motion::SEARCH, |on| {
            let says = if *on {
                format!("Saved on this {COMPUTER} while you write, outside your notes folder.")
            } else {
                "No new versions will be saved. The ones you have stay.".to_owned()
            };
            div().child(says).into_any_element()
        });
        let set = switch("version-history", NAME, on, theme).on_click(cx.listener(
            |this, _, window, cx| {
                let settings = &this.settings;
                let (on, keep) = (!settings.version_history, settings.keep_versions);
                this.keep_versions(on, keep, window, cx);
            },
        ));
        line(NAME, Some(small(says, theme)), Some(set.into_any_element())).into_any_element()
    }

    fn time_row(&self, seen: &Seen, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        const NAME: &str = "Keep them for";
        let on = self.settings.version_history;
        let now = self.settings.keep_versions;
        let pick = |this: &mut Self,
                    (ix, _): (usize, SharedString),
                    window: &mut Window,
                    cx: &mut Context<Self>| {
            this.keep_versions(true, TIMES[ix].1, window, cx);
        };
        let menu = self.menu("keep-versions", NAME, TIMES, now, seen, theme, cx, pick);
        let menu = dimmed("time", !on, menu);
        let says = "Counted from the day the words were replaced or deleted.";
        line(NAME, Some(small(says, theme)), Some(menu)).into_any_element()
    }

    fn gone_row(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let says = self.totals.map(|totals| match totals.gone_notes {
            0 => "None saved".to_owned(),
            notes => format!(
                "{}, {}. They stay after you empty {TRASH}.",
                self.many(notes, "note"),
                self.many(totals.gone_versions, "version"),
            ),
        });
        let any = self.totals.is_some_and(|it| it.gone_notes > 0);
        let delete = quiet_button("delete-gone", "Delete versions of deleted notes", theme)
            .child("Delete\u{2026}")
            .on_click(cx.listener(|this, _, window, cx| this.delete_gone(window, cx)));
        counted("Versions of deleted notes", says, any, delete, theme)
    }

    fn all_row(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let says = self.totals.map(|totals| match totals.versions {
            0 => "None saved".to_owned(),
            versions => format!(
                "{} of {}, {}",
                self.many(versions, "version"),
                self.many(totals.notes, "note"),
                self.settings.number_format.size(totals.size),
            ),
        });
        let any = self.totals.is_some_and(|it| it.versions > 0);
        let delete = quiet_button("delete-all-versions", "Delete all previous versions", theme)
            .child("Delete All\u{2026}")
            .on_click(cx.listener(|this, _, window, cx| this.delete_all_versions(window, cx)));
        counted("All previous versions", says, any, delete, theme)
    }
}

/// What can't be used now.
fn dimmed(id: &'static str, off: bool, el: impl IntoElement) -> AnyElement {
    let el = div().child(ease::unless(!off, el));
    turned(id, off, motion::SWITCH, el, |el, part| {
        el.opacity(1. - 0.6 * part)
    })
}

/// How many there are, once that is known, and deleting them.
fn counted(
    name: &'static str,
    says: Option<String>,
    any: bool,
    delete: impl IntoElement,
    theme: Theme,
) -> AnyElement {
    let says = swap(name, says, motion::SEARCH, |says| {
        // It has its height before it is known.
        let says = says.clone().unwrap_or_else(|| "\u{a0}".to_owned());
        div().child(says).into_any_element()
    });
    let delete = dimmed("delete", !any, delete);
    let el = line(name, Some(small(says, theme)), Some(delete));
    div().id(name).child(el).into_any_element()
}
