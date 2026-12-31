//! The folders in the settings: which one new notes go in, and what each is.
//! The way to add one is beside the page's name, which never scrolls.

use super::folders::why_away;
use super::options::{Options, Seen, line, quiet_card, small};
use super::*;
use crate::icons::{self, icon};
use notanib_core::folders as folder;

/// Before there is any folder.
impl Workspace {
    /// Asked once, where a note would be.
    pub(super) fn first_question(
        &self,
        small_window: bool,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let home = dirs::home_dir();
        let new = folder::way(&self.paths.suggested, home.as_deref());
        let row = |id: &'static str, name: &'static str, says: String| {
            let el = div()
                .id(id)
                .role(Role::Button)
                .aria_label(name)
                .aria_description(says.clone())
                .tab_index(0)
                .relative()
                .flex()
                .items_center()
                .gap(px(14.))
                .min_h(px(64.))
                .py(px(8.))
                .px(px(18. - RING))
                .rounded(px(12.))
                .cursor_pointer()
                .child(glow(theme.hover, 12., RING))
                .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                    window.prevent_default();
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(name)
                        .child(small(says, theme)),
                )
                .child(icon(&icons::RIGHT, theme.soft).flex_none());
            focus_ring(el, theme)
        };
        let make = row("new-folder", "In a new folder", new)
            .on_click(cx.listener(|this, _, window, cx| this.make_first_folder(window, cx)));
        let choose = row(
            "own-folders",
            "In folders I already have",
            "Choose one or more".into(),
        )
        .on_click(cx.listener(|this, _, window, cx| this.ask_for_folders(false, window, cx)));
        let card = quiet_card(
            0.,
            self.now.dark,
            theme,
            vec![make.into_any_element(), choose.into_any_element()],
        );
        div()
            .id("first-question")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_h_full()
                    .justify_center()
                    .w_full()
                    .max_w(px(500.))
                    .mx_auto()
                    .px(px(24.))
                    .py(px(20.))
                    .font(Typography::get(cx).text)
                    .text_size(px(17.))
                    .line_height(px(25.))
                    .text_color(theme.ink)
                    .child(
                        div()
                            .text_center()
                            .text_size(px(if small_window { 23. } else { 28. }))
                            .line_height(px(36.))
                            .text_color(theme.heading)
                            .child("Where should your notes live?"),
                    )
                    .child(card.px(px(0.)))
                    .child(div().mt(px(18.)).text_center().child(small(
                        "They\u{2019}re ordinary files, and they stay on your computer.",
                        theme,
                    ))),
            )
            .into_any_element()
    }
}

/// The least that a folder's words and its buttons need beside each other.
const WIDE: f32 = 460.;

impl Workspace {
    pub(super) fn add_folder_button(
        &self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        self.say_button(
            "add-folder",
            "Add Folder\u{2026}",
            Some(&icons::PLUS),
            theme,
        )
        .track_focus(&self.add_focus)
        .on_click(cx.listener(|this, _, window, cx| this.ask_for_folders(false, window, cx)))
    }

    pub(super) fn folders_page(
        &self,
        width: f32,
        options: &Seen,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let el = div().flex().flex_col();
        if !self.has_folders() {
            return el.child(
                div()
                    .mt(px(22.))
                    .child(small("You have no folders yet.", theme)),
            );
        }
        let first = vec![self.default_row(options, theme, cx)];
        let rows = self.state.folders.iter().enumerate();
        let rows = rows.map(|(ix, one)| self.folder_line(ix, one, width, theme, cx));
        let rows = rows.collect();
        el.child(quiet_card(width, self.now.dark, theme, first))
            .child(quiet_card(width, self.now.dark, theme, rows))
    }

    fn default_row(&self, seen: &Seen, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        const NAME: &str = "New notes go in";
        let folders = &self.state.folders;
        let names = folders.iter().map(|it| self.name_of(it).into()).collect();
        let pick = |this: &mut Self,
                    (ix, name): (usize, SharedString),
                    _: &mut Window,
                    cx: &mut Context<Self>| {
            // They may have changed under the menu.
            let one = this.state.folders.get(ix).cloned();
            if let Some(one) = one.filter(|one| *this.name_of(one) == *name) {
                this.use_for_new(one, cx);
            }
        };
        let mut options = Options::new("default-folder", NAME, names, pick);
        options.now = folders
            .iter()
            .position(|it| Some(it) == self.state.folder.as_ref());
        options.more = folders
            .iter()
            .map(|it| match self.is_away(it) {
                true => folders::away_word(it),
                false => "",
            })
            .collect();
        let away = self.state.folder.as_deref().filter(|it| self.is_away(it));
        let says = match (away, self.usable_folder()) {
            (Some(away), Some(now)) => {
                let now = self.in_words(&now);
                format!("{}. Until it is, they go in {now}.", why_away(away))
            }
            (Some(away), None) => format!("{}.", why_away(away)),
            _ => "Quick Notes go there too.".to_owned(),
        };
        let says = swap("default-says", says, motion::SEARCH, |says| {
            div().child(says.clone()).into_any_element()
        });
        let menu = self.options_button(options, seen, theme, cx);
        line(NAME, Some(small(says, theme)), Some(menu)).into_any_element()
    }

    /// A folder, where it is, and the way to take it out.
    fn folder_line(
        &self,
        ix: usize,
        one: &Path,
        width: f32,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let away = self.is_away(one);
        let name = folder::name(one);
        let act = |id: &'static str, says: &'static str, what| {
            let folder = one.to_owned();
            self.say_button(id, says, None, theme)
                .aria_label(format!("{says} {name}"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    let folder = folder.clone();
                    this.do_for_folder(&ForFolder { folder, what }, window, cx);
                }))
        };
        let find = away.then(|| act("find", "Find Folder\u{2026}", Asked::Find));
        let acts = div()
            .flex()
            .flex_none()
            .ml_auto()
            .gap(px(9.))
            .children(find)
            .child({
                let focus = self.folders.remove_focus.get(ix);
                act("remove", "Remove", Asked::Remove)
                    .when_some(focus, |el, focus| el.track_focus(focus))
            });
        let place = if away {
            small(format!("{}.", why_away(one)), theme)
        } else {
            let shown = one.to_owned();
            let home = dirs::home_dir();
            let way = folder::way(one, home.as_deref());
            let el = div()
                .id("place")
                .role(Role::Button)
                .aria_label(crate::commands::REVEAL.replacen("Show", &format!("Show {name}"), 1))
                .tab_index(0)
                .max_w_full()
                .truncate()
                .cursor_pointer()
                .hover(|el| el.underline())
                .tooltip(title_bar::tip(
                    crate::commands::REVEAL,
                    String::new(),
                    theme,
                ))
                .child(way)
                .on_click(cx.listener(move |_, _, _, cx| cx.reveal_path(&shown)));
            small(
                div().flex().ml(px(-RING)).child(focus_ring(el, theme)),
                theme,
            )
        };
        let words = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(div().truncate().child(name.clone()))
            .child(place);
        let words = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(14.))
            .when(away, |el| el.opacity(0.62))
            .child(icon(&icons::FOLDER, theme.soft).flex_none())
            .child(words);
        let light = self.light_on(one);
        let tint = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(-10.))
            .right(px(-10.))
            .rounded(px(8.))
            .bg(theme.accent.opacity(0.14 * light));
        let seek = (self.folders.seek.as_deref() == Some(one)).then(|| self.seek_ear(cx));
        div()
            .id(("folder", ix))
            .role(Role::Group)
            .aria_label(name.clone())
            .relative()
            .flex()
            .items_center()
            .min_h(px(64.))
            .py(px(9.))
            .when(width < WIDE && away, |el| el.flex_col().items_start())
            .when(light > 0., |el| el.child(tint))
            .children(seek)
            .child(words.when(width < WIDE && away, |el| el.flex_none().w_full()))
            .child(acts)
            .into_any_element()
    }

    /// Brings the row it is on into view once it has a place.
    fn seek_ear(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        gpui::canvas(
            move |mut bounds, _, cx| {
                // What is said about it comes in under the page and takes room.
                bounds.size.height += px(BAR);
                cx.defer(move |cx| {
                    this.update(cx, |this, cx| {
                        this.folders.seek = None;
                        this.reveal(bounds);
                        cx.notify();
                    })
                    .ok();
                });
            },
            |_, (), _, _| (),
        )
        .absolute()
        .inset_0()
    }
}
