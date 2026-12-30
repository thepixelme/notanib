//! What a Quick Note starts from: the template in its top line, and the menu
//! that changes it for this note alone.

use super::*;
use crate::workspace::options::{EDGE, ROW, control, ground, rim, shade};
use crate::workspace::title_bar::tip_for;
use gpui::{KeyDownEvent, MouseButton, ScrollHandle, deferred};
use notanib_core::templates::Template;

/// How many rows the menu shows without scrolling.
const MOST: usize = 8;

/// A template, and what it put on the paper. Without one there is nothing.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub(super) struct Start {
    key: String,
    name: String,
    text: String,
}

impl Start {
    /// What was written, without what the template says after it or alone.
    fn own<'a>(&self, all: &'a str) -> &'a str {
        let own = all.strip_suffix(self.text.as_str()).unwrap_or(all);
        if own.trim().is_empty() && !self.text.is_empty() {
            ""
        } else {
            own
        }
    }

    /// Empty for Blank.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn is_all_of(&self, all: &str) -> bool {
        self.text == all
    }
}

/// The menu of templates that is open.
#[derive(Clone)]
pub(super) struct Menu {
    /// Blank, the templates, and the way to the settings.
    names: Rc<[SharedString]>,
    now: usize,
    /// The row that the keyboard is on.
    at: Option<usize>,
    list: ScrollHandle,
}

/// Where there are words already, a template follows them without its title.
fn after_words(own: &str, text: &str) -> String {
    let rest = match text.trim_start().split_once('\n') {
        Some((first, rest)) if first.starts_with("# ") => rest.trim_start_matches(['\r', '\n']),
        None if text.trim_start().starts_with("# ") => "",
        _ => text,
    };
    let gap = if own.ends_with("\n\n") {
        ""
    } else if own.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    if rest.is_empty() {
        String::new()
    } else {
        format!("{gap}{rest}")
    }
}

impl Slip {
    /// Finds out what there is to start from, and starts from the writer's own
    /// choice unless words are waiting.
    pub(super) fn read_templates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let roots = self.folders.clone();
        let order = self.wanted.order.clone();
        let read = cx.background_spawn(async move {
            let mut all = templates::list(&roots);
            order::arrange(&mut all, &order);
            all
        });
        self.reading = Some(cx.spawn_in(window, async move |this, cx| {
            let all = read.await;
            this.update_in(cx, |this, window, cx| {
                this.templates = all;
                let key = &this.wanted.template;
                let mut keys = this.templates.iter().map(Template::key);
                let ours = keys.position(|it| it == *key);
                let is_new = this.start == Start::default() && !this.touched;
                if let Some(ix) = ours.filter(|_| is_new && this.is_bare(cx)) {
                    this.start_from(ix + 1, false, window, cx);
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn is_bare(&self, cx: &App) -> bool {
        self.editor.read(cx).text().is_empty()
    }

    /// Puts another template in the place of the one there was. What the writer
    /// wrote stays. The first is Blank.
    fn start_from(&mut self, ix: usize, moves: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.choosing = None;
        let Some(template) = ix.checked_sub(1) else {
            return self.put(Start::default(), moves, cx);
        };
        let Some(template) = self.templates.get(template).cloned() else {
            return;
        };
        let now = dates::now(self.wanted.dates);
        let name = template.name.clone();
        let key = template.key();
        let read = cx.background_spawn(async move {
            let text = template.text()?;
            Ok::<_, store::LoadError>(templates::fill(&text, &template.name, &now))
        });
        self.choosing = Some(cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            this.update(cx, |this, cx| match read {
                Ok(text) if moves || this.is_bare(cx) => {
                    this.put(Start { key, name, text }, moves, cx);
                }
                Ok(_) => {}
                Err(error) => {
                    log::error!("the template {key:?}: {error}");
                    this.trouble = Some(format!("Can\u{2019}t read {name}: {error}.").into());
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    fn put(&mut self, mut start: Start, moves: bool, cx: &mut Context<Self>) {
        // What is being saved is as it is.
        if self.saving || self.leaving.is_some() {
            return;
        }
        let all = self.editor.read(cx).text().to_string();
        let own = self.start.own(&all).to_owned();
        if !own.is_empty() {
            start.text = after_words(&own, &start.text);
        }
        // What parts it from the words before is not a place to write.
        let lead = if own.is_empty() {
            0
        } else {
            start.text.len() - start.text.trim_start_matches('\n').len()
        };
        let gap = lead + templates::first_gap(&start.text[lead..]);
        // The words are ahead of what there was, or there were none.
        let from = own.len();
        self.choices.push((all, self.start.clone()));
        self.start = start;
        let text = self.start.text.clone();
        self.choices.push((own + &text, self.start.clone()));
        self.trouble = None;
        self.editor.update(cx, |editor, cx| {
            editor.put_after(from, &text, from + gap, cx);
        });
        if moves {
            self.glides = Some(self.editor.read(cx).version());
        }
        cx.notify();
    }

    /// Undo may have brought back what there was before a choice.
    pub(super) fn follow_words(&mut self, cx: &App) {
        self.touched = true;
        if self.choices.is_empty() && self.start == Start::default() {
            return;
        }
        let all = self.editor.read(cx).text().to_string();
        if all.is_empty() {
            self.start = Start::default();
        } else if let Some((_, start)) = self.choices.iter().rev().find(|(it, _)| *it == all) {
            self.start = start.clone();
        }
    }

    // The menu.

    pub(super) fn choose_template(
        &mut self,
        _: &NewFromTemplate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.saving || self.leaving.is_some() {
            return;
        }
        if self.menu.is_some() {
            return self.close_menu(window, cx);
        }
        let names = self.templates.iter().map(|it| it.name.clone().into());
        let names = std::iter::once("Blank".into()).chain(names);
        let names = names.chain(["Default template in Settings\u{2026}".into()]);
        let mut keys = self.templates.iter().map(Template::key);
        let now = keys.position(|key| key == self.start.key);
        let now = now.map_or(0, |ix| ix + 1);
        let list = ScrollHandle::new();
        list.scroll_to_item(now);
        self.menu = Some(Menu {
            names: names.collect(),
            now,
            at: Some(now),
            list,
        });
        window.focus(&self.menu_focus.clone(), cx);
        cx.notify();
    }

    pub(super) fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            window.focus(&self.editor.focus_handle(cx), cx);
            cx.notify();
        }
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.menu {
            let last = menu.names.len() as isize - 1;
            let at = menu.at.unwrap_or(menu.now) as isize + by;
            // One further than an end is the other end.
            let at = match by {
                1 if at > last => 0,
                -1 if at < 0 => last,
                _ => at.clamp(0, last),
            } as usize;
            menu.at = Some(at);
            menu.list.scroll_to_item(at);
            cx.notify();
        }
    }

    /// A letter goes to the next one that starts with it.
    fn type_in_menu(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keys = &event.keystroke;
        let typed = keys.key_char.as_deref().unwrap_or("").to_lowercase();
        if keys.modifiers.platform || keys.modifiers.control || typed.trim().is_empty() {
            return;
        }
        let Some(menu) = &mut self.menu else { return };
        let after = menu.at.map_or(0, |at| at + 1);
        // The last one isn't a template.
        let count = menu.names.len() - 1;
        let next = (after..after + count)
            .map(|at| at % count)
            .find(|at| menu.names[*at].to_lowercase().starts_with(&typed));
        if let Some(at) = next {
            menu.at = Some(at);
            menu.list.scroll_to_item(at);
            cx.notify();
        }
    }

    fn choose_row(&mut self, at: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.menu.as_ref().and_then(|menu| {
            let at = at.or(menu.at)?;
            Some((at, at + 1 == menu.names.len(), at == menu.now))
        });
        self.close_menu(window, cx);
        match chosen {
            Some((_, true, _)) => {
                self.put_away(window, cx);
                cx.defer(|cx| ready::have_it(Box::new(EditTemplate), cx));
            }
            Some((at, _, false)) => self.start_from(at, true, window, cx),
            _ => {}
        }
    }

    /// The name of the template, which opens the menu.
    pub(super) fn template_button(
        &self,
        seen: ease::Seen<Menu>,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.menu.is_some();
        let name: SharedString = match self.start.name() {
            "" => "Blank".into(),
            name => name.to_owned().into(),
        };
        let label = format!("Template: {name}");
        let word = swap("template-name", name, motion::SEARCH, |name| {
            div().truncate().child(name.clone()).into_any_element()
        });
        let button = div()
            .id("template")
            .role(Role::ComboBox)
            .aria_label(label)
            .aria_expanded(open)
            .tab_index(0)
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(28.))
            .px(px(6.))
            .max_w(px(300.))
            .rounded(px(6.))
            .whitespace_nowrap()
            .cursor_pointer()
            .child(glow(theme.hover, 6., RING).held(open))
            .child(div().min_w_0().child(word))
            .child(
                div()
                    .flex_none()
                    .pt(px(1.))
                    .child(icon(&icons::DOWN, theme.soft)),
            )
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .when(!open, |el| {
                el.tooltip(tip_for("Choose a template", NewFromTemplate, theme))
            })
            .on_click(cx.listener(|this, _, window, cx| {
                this.choose_template(&NewFromTemplate, window, cx);
            }));
        div()
            .relative()
            .flex()
            .min_w_0()
            .child(focus_ring(button, theme))
            .children(seen.map(|seen| self.template_menu(seen, theme, cx)))
    }

    fn template_menu(
        &self,
        (menu, part, live): (Menu, f32, bool),
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let dark = if theme.paper.l > 0.5 { 0. } else { 1. };
        let count = menu.names.len();
        let rows = (0..count).map(|ix| self.menu_row(&menu, ix, theme, cx));
        let mut ours: Vec<_> = rows.collect();
        let settings = ours.pop();
        let high = ROW * ours.len().min(MOST) as f32;
        let list = div()
            .id("templates")
            .flex()
            .flex_col()
            .max_h(px(high))
            .overflow_y_scroll()
            .track_scroll(&menu.list)
            .children(ours);
        let strength = if live {
            ease::comes(part)
        } else {
            ease::goes(1. - part)
        };
        let el = control(div())
            .id("template-menu")
            .when(live, |el| {
                el.key_context("Options").track_focus(&self.menu_focus)
            })
            .role(Role::ListBox)
            .aria_label("Template for this note")
            .aria_size_of_set(count)
            .occlude()
            .when(part < 1., |el| el.opacity(strength))
            .min_w(px(210.))
            .p(px(EDGE))
            .rounded(px(10.))
            .bg(ground(theme, dark))
            .text_color(theme.ink)
            .shadow(vec![
                rim(theme, 0.),
                shade(hsla(0., 0., 0., 0.13), 8., 28., 0.),
            ])
            .on_action(cx.listener(|this, _: &NextOption, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &PreviousOption, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &NextOptions, _, cx| this.step(MOST as isize, cx)))
            .on_action(
                cx.listener(|this, _: &PreviousOptions, _, cx| this.step(-(MOST as isize), cx)),
            )
            .on_action(cx.listener(|this, _: &ChooseOption, window, cx| {
                this.choose_row(None, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseOptions, window, cx| {
                this.close_menu(window, cx);
            }))
            .on_key_down(
                cx.listener(|this, event: &KeyDownEvent, _, cx| this.type_in_menu(event, cx)),
            )
            .child(list)
            .child(div().h(px(1.)).mx(px(10.)).my(px(EDGE)).bg(theme.line))
            .children(settings);
        div()
            .absolute()
            .left_0()
            // From its button, a little way.
            .top(px(32. - 4. * (1. - part)))
            .child(deferred(unless(live, el)).with_priority(2))
            .into_any_element()
    }

    fn menu_row(&self, menu: &Menu, ix: usize, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let name = menu.names[ix].clone();
        let now = menu.now == ix;
        let on = menu.at == Some(ix);
        let tick = div().flex_none().w(px(14.));
        let tick = tick.when(now, |el| el.child(icon(&icons::CHECK, theme.accent)));
        div()
            .id(("template", ix))
            .role(Role::ListBoxOption)
            .aria_label(name.clone())
            .aria_selected(now)
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(menu.names.len())
            .when(on, |el| el.aria_active_descendant())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(22.))
            .h(px(ROW))
            .pl(px(10.))
            .pr(px(9.))
            .max_w(px(300.))
            .rounded(px(6.))
            .whitespace_nowrap()
            .cursor_pointer()
            .child(glow(theme.ink.opacity(0.07), 6., 0.).held(on))
            .child(div().flex_1().min_w_0().truncate().child(name))
            .child(tick)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.choose_row(Some(ix), window, cx);
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_template_follows_words_without_its_title() {
        let text = "# Meeting\n\nToday\n\n- \n";
        assert_eq!(after_words("a", text), "\n\nToday\n\n- \n");
        assert_eq!(after_words("a\n", text), "\nToday\n\n- \n");
        assert_eq!(after_words("a", "- \n"), "\n\n- \n");
        assert_eq!(after_words("a", "# Title"), "");
        assert_eq!(after_words("a", ""), "");
    }
}
