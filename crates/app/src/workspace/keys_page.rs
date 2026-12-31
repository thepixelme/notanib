//! Shortcuts in Settings: every command with its keys, found by typing, and
//! changed by pressing others. It is the reference and the editor in one.

use super::title_bar::press;
use super::*;
use crate::commands::{self, Command, GROUPS};
use crate::ease::{Mark, eased, marks};
use crate::icons::{self, icon};
use crate::shortcuts::{Clash, Keys, Own, Shortcuts, held, original, save};
use gpui::{KeystrokeEvent, Modifiers, ModifiersChangedEvent, MouseButton, relative};
use notanib_core::fold::{Accents, fold};

const ROW: f32 = 32.;
const HEAD: f32 = 44.;
/// Between two groups, and between two columns of them.
const APART: f32 = 14.;
const GUTTER: f32 = 44.;
/// The narrowest page with room for two columns.
const TWO: f32 = 620.;
/// What opens under a command: what to press, and with something to say, that.
const STRIP: f32 = 34.;
const STRIP_SAYING: f32 = 58.;

/// What a key does by itself everywhere, or in the text as in every program.
const ALWAYS: &[(&str, &str)] = if cfg!(target_os = "macos") {
    &[
        ("Go back, one step at a time", "Esc"),
        ("Next part of the window", "\u{2303}\u{21e5}"),
        ("Previous part of the window", "\u{2303}\u{21e7}\u{21e5}"),
        ("Press what is chosen", "\u{21a9}"),
        ("Menu for the words", "\u{2303}\u{21a9}"),
        ("Move a list item in, out", "\u{21e5}  \u{21e7}\u{21e5}"),
        (
            "Next, previous cell of a table",
            "\u{21e5}  \u{21e7}\u{21e5}",
        ),
        ("By word", "\u{2325}\u{2190}  \u{2325}\u{2192}"),
        ("Start, end of a line", "\u{2318}\u{2190}  \u{2318}\u{2192}"),
        (
            "Start, end of the note",
            "\u{2318}\u{2191}  \u{2318}\u{2193}",
        ),
        ("Close, open a folder in the list", "\u{2190}  \u{2192}"),
        (
            "Move a tab of the list",
            "\u{2325}\u{2190}  \u{2325}\u{2192}",
        ),
        ("Width of the list, on its edge", "\u{2190}  \u{2192}"),
    ]
} else {
    &[
        ("Go back, one step at a time", "Esc"),
        ("Out of the note, to the list", "Ctrl+1"),
        ("Next, previous part of the window", "Tab, Shift+Tab"),
        ("Press what is chosen", "Enter"),
        ("Menu for the words", "Shift+F10"),
        ("Move a list item in, out", "Tab, Shift+Tab"),
        ("Next, previous cell of a table", "Tab, Shift+Tab"),
        ("By word", "Ctrl+Left, Right"),
        ("Start, end of a line", "Home, End"),
        ("Start, end of the note", "Ctrl+Home, End"),
        ("Close, open a folder in the list", "Left, Right"),
        ("Move a tab of the list", "Alt+Left, Right"),
        ("Width of the list, on its edge", "Left, Right"),
    ]
};

/// The page, with what is typed in it and which command waits for new keys.
pub(super) struct KeysPage {
    pub field: Entity<Editor>,
    _edits: Subscription,
    /// The command the arrow keys are on.
    at: Option<&'static str>,
    asking: Option<Asking>,
    /// The one that waited last, which may still be closing up.
    asked: Option<&'static str>,
    /// Has the keyboard while one waits, so that no key is typed anywhere.
    focus: FocusHandle,
    /// Where each command was drawn.
    places: HashMap<&'static str, Mark>,
    /// What there was before going back to the original shortcuts.
    pub before: Option<Own>,
}

struct Asking {
    id: &'static str,
    held: Modifiers,
    clash: Option<(Keys, Clash)>,
    _hears: Subscription,
}

#[derive(Clone, Copy)]
enum Line {
    Command(&'static Command),
    Always(&'static str, &'static str),
}

impl KeysPage {
    pub fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let field = cx.new(|cx| {
            let mut field = Editor::field("", window, cx);
            field.set_placeholder("Search shortcuts");
            field.set_label("Search shortcuts");
            field
        });
        let edits = cx.subscribe(&field, |this, field, event, cx| {
            if matches!(event, EditorEvent::Edited) {
                let typed = !field.read(cx).text().to_string().trim().is_empty();
                let first = this.shown_commands(cx).first().map(|it| it.id);
                if let Some(page) = this.keys_page() {
                    page.at = first.filter(|_| typed);
                }
                if let Some(screen) = &this.screen {
                    screen.scroll.set_offset(gpui::Point::default());
                }
                cx.notify();
            }
        });
        Self {
            field,
            _edits: edits,
            at: None,
            asking: None,
            asked: None,
            focus: cx.focus_handle(),
            places: commands::all()
                .map(|command| (command.id, Mark::default()))
                .collect(),
            before: None,
        }
    }
}

impl Workspace {
    fn keys_page(&mut self) -> Option<&mut KeysPage> {
        Some(&mut self.screen.as_mut()?.keys)
    }

    pub(super) fn show_shortcuts(
        &mut self,
        _: &ShowShortcuts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_screen(settings::Kind::Shortcuts, window, cx);
        self.show_kind(settings::Kind::Shortcuts, window, cx);
        self.go_to_keys(window, cx);
    }

    pub(super) fn go_to_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(page) = self.keys_page() {
            let field = page.field.clone();
            window.focus(&field.focus_handle(cx), cx);
        }
    }

    // Keeping them.

    /// Puts shortcuts in use, in the keyboard and in the menus.
    fn take_shortcuts(&mut self, shortcuts: Shortcuts, cx: &mut Context<Self>) {
        self.over(About::Shortcuts);
        if let Some(remark) = shortcuts.remark() {
            self.message = Some((About::Shortcuts, remark.to_owned().into()));
        }
        cx.set_global(shortcuts);
        keys::bind(cx);
        self.set_menus(cx);
        cx.notify();
    }

    /// The system wouldn't give us the keys for Quick Note.
    #[cfg_attr(
        not(any(target_os = "macos", windows)),
        expect(dead_code, reason = "Linux doesn't ask for them yet")
    )]
    pub fn keys_taken(&mut self, keys: &str, cx: &mut Context<Self>) {
        let text = format!(
            "Another program uses {keys}, so it can\u{2019}t bring you a Quick Note. \
             You can give Quick Note another shortcut in Settings."
        );
        self.message = Some((About::Shortcuts, text.into()));
        cx.notify();
    }

    /// The file may have been changed while another program was in front.
    pub(super) fn reload_shortcuts(&mut self, cx: &mut Context<Self>) {
        let there = Shortcuts::load(&self.paths.shortcuts);
        let now = Shortcuts::get(cx);
        if there.own() != now.own() || there.remark() != now.remark() {
            self.take_shortcuts(there, cx);
        }
    }

    fn keep_shortcuts(&mut self, own: Own, cx: &mut Context<Self>) {
        let kept = save(&self.paths.shortcuts, &own);
        self.take_shortcuts(Shortcuts::new(own), cx);
        if let Err(error) = kept {
            let text = format!(
                "Your shortcuts are in use now, but couldn't be kept for next time: {}.",
                store::why(&error)
            );
            self.message = Some((About::Shortcuts, text.into()));
        }
    }

    pub(super) fn change_shortcut(
        &mut self,
        id: &'static str,
        keys: Option<Keys>,
        cx: &mut Context<Self>,
    ) {
        // Someone may have changed the file since the window came to the front.
        let now = Shortcuts::load(&self.paths.shortcuts);
        if let Some(page) = self.keys_page() {
            page.before = None;
        }
        self.keep_shortcuts(now.with(id, keys), cx);
    }

    /// All as they came, or, straight after that, as they were before.
    pub(super) fn turn_shortcuts_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_asking(window, cx);
        let now = Shortcuts::get(cx).own().clone();
        let Some(page) = self.keys_page() else { return };
        let (to, before) = match page.before.take() {
            Some(before) => (before, None),
            None => (Own::new(), Some(now)),
        };
        page.before = before;
        self.keep_shortcuts(to, cx);
    }

    /// Shows the file where it is, making it first if there is none.
    fn show_keys_file(&mut self, cx: &mut Context<Self>) {
        let path = self.paths.shortcuts.clone();
        let there = path.exists() || {
            let own = Shortcuts::get(cx).own().clone();
            save(&path, &own).is_ok()
        };
        if there {
            cx.reveal_path(&path);
        }
    }

    // Asking for new keys.

    pub(super) fn ask_for_keys(
        &mut self,
        id: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let this = cx.weak_entity();
        let hears = cx.intercept_keystrokes(move |event, window, cx| {
            let heard = this.update(cx, |this, cx| this.hear_keys(event, window, cx));
            if heard.unwrap_or(false) {
                cx.stop_propagation();
            }
        });
        let Some(page) = self.keys_page() else { return };
        page.at = Some(id);
        page.asked = Some(id);
        page.asking = Some(Asking {
            id,
            held: Modifiers::default(),
            clash: None,
            _hears: hears,
        });
        let focus = page.focus.clone();
        window.focus(&focus, cx);
        cx.notify();
    }

    pub(super) fn stop_asking(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was = self.keys_page().and_then(|page| page.asking.take());
        if was.is_some() {
            self.go_to_keys(window, cx);
            cx.notify();
        }
    }

    /// Whether the keys were for this and nothing else.
    fn hear_keys(
        &mut self,
        event: &KeystrokeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(asking) = self.keys_page().and_then(|page| page.asking.as_ref()) else {
            return false;
        };
        let id = asking.id;
        let keys = Keys::pressed(&event.keystroke);
        let clash = asking.clash.clone();
        let fixed = commands::named(id).is_none_or(|command| command.fixed);
        if fixed || keys.is_only("escape") {
            self.stop_asking(window, cx);
        } else if keys.is_only("enter") {
            match clash {
                Some((keys, Clash::With(_))) => self.answer(id, Some(keys), window, cx),
                _ => self.answer_original(id, window, cx),
            }
        } else if keys.is_only("backspace") || keys.is_only("delete") {
            self.answer(id, None, window, cx);
        } else {
            match Shortcuts::get(cx).clash(id, &keys) {
                None => self.answer(id, Some(keys), window, cx),
                clash => {
                    if let Some(asking) = self.keys_page().and_then(|it| it.asking.as_mut()) {
                        asking.clash = clash.map(|clash| (keys, clash));
                    }
                    cx.notify();
                }
            }
        }
        true
    }

    fn hold_keys(&mut self, event: &ModifiersChangedEvent, cx: &mut Context<Self>) {
        if let Some(asking) = self.keys_page().and_then(|page| page.asking.as_mut()) {
            asking.held = event.modifiers;
            cx.notify();
        }
    }

    fn answer(
        &mut self,
        id: &'static str,
        keys: Option<Keys>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_shortcut(id, keys, cx);
        self.stop_asking(window, cx);
    }

    /// The keys it came with, unless another command has them now.
    fn answer_original(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let first = commands::named(id).and_then(|command| original(command).next());
        let taken = first.as_ref().and_then(|keys| {
            let clash = Shortcuts::get(cx).clash(id, keys)?;
            Some((keys.clone(), clash))
        });
        if let Some(taken) = taken {
            if let Some(asking) = self.keys_page().and_then(|page| page.asking.as_mut()) {
                asking.clash = Some(taken);
            }
            cx.notify();
        } else {
            self.answer(id, first, window, cx);
        }
    }

    // Getting about.

    fn shown_lines(&self, cx: &App) -> Vec<(&'static str, Vec<Line>)> {
        let Some(screen) = self.screen.as_ref().or(self.screen_left.as_ref()) else {
            return Vec::new();
        };
        let typed = screen.keys.field.read(cx).text().to_string();
        let typed = fold(typed.trim(), Accents::Ignored);
        let shortcuts = Shortcuts::get(cx);
        let has = |text: String| {
            let text = fold(&text, Accents::Ignored);
            typed.split_whitespace().all(|word| text.contains(word))
        };
        let groups = GROUPS.iter().map(|(group, all)| {
            let fits = |command: &&Command| {
                let keys = shortcuts.keys(command.id).iter();
                let keys: Vec<_> = keys.flat_map(|it| [it.shown(), it.said()]).collect();
                let name = command.name(self.settings.paste);
                has([group, name, command.also, &keys.join(" ")].join(" "))
            };
            let lines = all.iter().filter(fits).map(Line::Command);
            (*group, lines.collect::<Vec<_>>())
        });
        const LAST: &str = "Always the same";
        let always = ALWAYS
            .iter()
            .filter(|(name, keys)| has([LAST, name, keys].join(" ")));
        let always = always
            .map(|(name, keys)| Line::Always(name, keys))
            .collect();
        let groups = groups.chain([(LAST, always)]);
        groups.filter(|(_, lines)| !lines.is_empty()).collect()
    }

    fn shown_commands(&self, cx: &App) -> Vec<&'static Command> {
        let lines = self
            .shown_lines(cx)
            .into_iter()
            .flat_map(|(_, lines)| lines);
        let commands = lines.filter_map(|line| match line {
            Line::Command(command) => Some(command),
            Line::Always(..) => None,
        });
        commands.collect()
    }

    pub(super) fn step_keys(&mut self, by: isize, cx: &mut Context<Self>) {
        let shown = self.shown_commands(cx);
        let Some(last) = shown.len().checked_sub(1) else {
            return;
        };
        let Some(page) = self.keys_page() else { return };
        let now = page
            .at
            .and_then(|at| shown.iter().position(|it| it.id == at));
        let next = match now {
            None if by > 0 => 0,
            None => last,
            Some(now) => now.saturating_add_signed(by).min(last),
        };
        let command = shown[next];
        page.at = Some(command.id);
        let place = page.places[command.id].get();
        // The keyboard stays in the field, so that is where a screen reader is.
        let keys = Shortcuts::get(cx).keys(command.id).first().map(Keys::said);
        let keys = keys.unwrap_or_else(|| "no shortcut".into());
        let name = command.name(self.settings.paste);
        let says = format!("{name}, {keys}, {} of {}", next + 1, last + 1);
        let page = self.keys_page().map(|page| page.field.clone());
        if let Some(field) = page {
            field.update(cx, |field, _| field.set_label(says));
        }
        if let Some(place) = place {
            self.reveal(place);
        }
        cx.notify();
    }

    pub(super) fn change_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = self.keys_page() else { return };
        match page.at {
            Some(id) => self.ask_for_keys(id, window, cx),
            None => self.step_keys(1, cx),
        }
    }

    /// Escape takes away what was typed first, and then goes back.
    pub(super) fn leave_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = self.keys_page() else { return };
        let field = page.field.clone();
        if field.read(cx).text().byte_len() > 0 {
            field.update(cx, |field, cx| field.reload(&Rope::new(), cx));
            page.at = None;
            cx.notify();
        } else {
            self.close_settings(&CloseSettings, window, cx);
        }
    }

    // Drawing.

    pub(super) fn keys_of(
        &self,
        width: f32,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let groups = self.shown_lines(cx);
        let nothing = groups.is_empty();
        let tall = |lines: &[Line]| HEAD + APART + ROW * lines.len() as f32;
        let whole: f32 = groups.iter().map(|(_, lines)| tall(lines)).sum();
        let columns = if width >= TWO { 2 } else { 1 };
        let wide = (width - GUTTER * (columns - 1) as f32) / columns as f32;
        let shortcuts = Rc::new(Shortcuts::get(cx));
        let mut sides = [Vec::new(), Vec::new()];
        let mut above = 0.;
        for (name, lines) in groups {
            let high = tall(&lines);
            // Down the left as far as half of it, and then down the right.
            let side = usize::from(columns == 2 && above + high / 2. > whole / 2. && above > 0.);
            above += high;
            let lines = lines.into_iter().map(|line| match line {
                Line::Command(command) => self.keys_row(command, &shortcuts, wide, theme, cx),
                Line::Always(name, keys) => always_row(name, keys, theme),
            });
            let lines = lines.collect::<Vec<_>>();
            let group = div()
                .id(name)
                .role(Role::Group)
                .aria_label(name)
                .flex()
                .flex_col()
                .mb(px(APART))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .h(px(HEAD))
                        .pb(px(7.))
                        .mb(px(4.))
                        .border_b_1()
                        .border_color(theme.line)
                        .text_size(px(19.))
                        .line_height(px(28.))
                        .text_color(theme.heading)
                        .child(name),
                )
                .children(lines);
            sides[side].push(group);
        }
        let sides = sides.into_iter().take(columns);
        let sides = sides.map(|groups| div().flex().flex_col().w(px(wide)).children(groups));
        let found = div().flex().gap(px(GUTTER)).mt(px(6.)).children(sides);
        div()
            .flex()
            .flex_col()
            .child(self.keys_head(theme, window, cx))
            .child(found)
            .when(nothing, |el| {
                let says = div().mt(px(8.)).text_color(theme.soft);
                el.child(says.child("Nothing found."))
            })
    }

    fn keys_head(&self, theme: Theme, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let head = div().flex().items_center().gap(px(20.)).mt(px(16.));
        let Some(screen) = self.screen.as_ref().or(self.screen_left.as_ref()) else {
            return head;
        };
        let field = screen.keys.field.clone();
        let on = field.focus_handle(cx).is_focused(window);
        let sign = icon(&icons::SEARCH, theme.soft);
        let sign = turned("sign", on, motion::SEARCH, sign, move |el, part| {
            el.text_color(blend(theme.soft, theme.ink, part))
        });
        // The line that is always there, and the one that is drawn over it.
        let under = || div().absolute().bottom_0().left_0().h(px(1.));
        let line = turned("line", on, motion::SEARCH, under(), move |el, part| {
            el.w(relative(part))
                .bg(theme.accent)
                .when(part <= 0., |el| el.invisible())
        });
        let field = div()
            .id("search-shortcuts")
            .key_context("Shortcuts")
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .h(px(36.))
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.stop_asking(window, cx);
                    this.go_to_keys(window, cx);
                    window.prevent_default();
                }),
            )
            .child(div().flex_none().ml(px(1.)).child(sign))
            .child(div().flex_1().min_w_0().ml(px(8.)).h(px(24.)).child(field))
            .child(under().w_full().bg(theme.line))
            .child(line);
        let file = press("shortcuts-file", "Show the file", theme)
            .mr(px(-8.))
            .text_size(px(15.))
            .text_color(theme.accent)
            .child("Show the file")
            .on_click(cx.listener(|this, _, _, cx| this.show_keys_file(cx)));
        head.child(field).child(file)
    }

    fn keys_row(
        &self,
        command: &'static Command,
        shortcuts: &Shortcuts,
        wide: f32,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = command.id;
        let name = command.name(self.settings.paste);
        let page = self.screen.as_ref().map(|screen| &screen.keys);
        let asking = page.and_then(|page| page.asking.as_ref());
        let asking = asking.filter(|asking| asking.id == id);
        let held_now = page.is_some_and(|page| page.at == Some(id));
        let own = shortcuts.own().contains_key(id);
        let now = shortcuts.shown(id);
        let said = shortcuts.keys(id).first().map(Keys::said);
        let shown: SharedString = match asking {
            Some(_) if command.fixed => now.clone().into(),
            Some(Asking {
                clash: Some((keys, _)),
                ..
            }) => keys.shown().into(),
            Some(asking) if asking.held.modified() => {
                format!("{}\u{2026}", held(asking.held)).into()
            }
            Some(_) => "Press the new keys".into(),
            None => now.clone().into(),
        };
        let color = match asking {
            Some(_) if !command.fixed => theme.accent,
            _ if own => theme.accent,
            _ => theme.soft,
        };
        let keys = swap("keys", (shown, color), motion::MENU, |(shown, color)| {
            let el = div().whitespace_nowrap().text_color(*color);
            el.child(shown.clone()).into_any_element()
        });
        let place = page.and_then(|page| page.places.get(id));
        let button = div()
            .id(id)
            .role(Role::Button)
            .aria_label(match &said {
                Some(said) => format!("{name}, {said}"),
                None => format!("{name}, no shortcut"),
            })
            .when(held_now, |el| el.aria_active_descendant())
            .relative()
            .flex()
            .items_center()
            .gap(px(12.))
            .h(px(ROW))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, _, window, cx| {
                let open = this.keys_page().and_then(|page| page.asking.as_ref());
                if open.is_some_and(|asking| asking.id == id) {
                    this.stop_asking(window, cx);
                } else {
                    this.ask_for_keys(id, window, cx);
                }
            }))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(-10.))
                    .right(px(-10.))
                    .child(glow(theme.hover, 6., 0.).held(held_now)),
            )
            .child(div().flex_1().min_w_0().truncate().child(name))
            .child(div().flex_none().text_size(px(14.)).child(keys));
        // Only one is open, and one may be closing: the others have no strip.
        let strip = page.is_some_and(|page| page.asked == Some(id)).then(|| {
            let says = asking.and_then(|asking| self.keys_say(command, asking));
            let high = match (asking, &says) {
                (None, _) => 0.,
                (_, None) => STRIP,
                _ if command.fixed => STRIP,
                _ => STRIP_SAYING,
            };
            let strip = match asking {
                Some(asking) => self
                    .keys_strip(command, asking, says, &now, own, theme, cx)
                    .into_any_element(),
                None => div().into_any_element(),
            };
            let el = div().overflow_hidden().w(px(wide)).child(strip);
            eased("strip", high, motion::MENU, el, |el, high| {
                el.h(px(high)).opacity((high / STRIP).clamp(0., 1.))
            })
        });
        div()
            .flex()
            .flex_col()
            .relative()
            .children(place.map(marks))
            .child(button)
            .children(strip)
            .into_any_element()
    }

    /// Why the keys that were pressed can't be used as they are.
    fn keys_say(&self, command: &Command, asking: &Asking) -> Option<String> {
        if command.fixed {
            return Some("This one is the same in every program, so it stays.".into());
        }
        let (keys, clash) = asking.clash.as_ref()?;
        Some(match clash {
            Clash::Never(why) => why.clone(),
            Clash::With(id) => {
                let other = commands::named(id).map_or("", |it| it.name(self.settings.paste));
                let other = other.trim_end_matches('\u{2026}');
                format!("{} is for {other} now.", keys.shown())
            }
        })
    }

    #[expect(clippy::too_many_arguments)]
    fn keys_strip(
        &self,
        command: &'static Command,
        asking: &Asking,
        says: Option<String>,
        now: &str,
        own: bool,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let id = command.id;
        let mac = cfg!(target_os = "macos");
        let (enter, delete) = if mac {
            ("\u{21a9}", "\u{232b}")
        } else {
            ("Enter", "Backspace")
        };
        let choice = |name: &'static str, says: String, key: &'static str| {
            press(name, name, theme)
                .h(px(26.))
                .gap(px(6.))
                .text_size(px(14.))
                .text_color(theme.accent)
                .child(SharedString::from(says))
                .child(div().text_size(px(12.)).text_color(theme.soft).child(key))
        };
        let keep = if now.is_empty() {
            "Cancel".to_owned()
        } else {
            format!("Keep {now}")
        };
        let keep = choice("keep", keep, "Esc")
            .on_click(cx.listener(|this, _, window, cx| this.stop_asking(window, cx)));
        let mut choices = Vec::new();
        match &asking.clash {
            _ if command.fixed => {}
            Some((keys, Clash::With(_))) => {
                let keys = keys.clone();
                let take = choice("take", "Use it here".into(), enter);
                choices.push(take.on_click(cx.listener(move |this, _, window, cx| {
                    this.answer(id, Some(keys.clone()), window, cx);
                })));
                choices.push(keep);
            }
            _ => {
                choices.push(keep);
                if !now.is_empty() {
                    let none = choice("none", "No shortcut".into(), delete);
                    choices.push(none.on_click(cx.listener(move |this, _, window, cx| {
                        this.answer(id, None, window, cx);
                    })));
                }
                if own {
                    let first = original(command).next().map(|keys| keys.shown());
                    let first =
                        first.map_or("Original".to_owned(), |keys| format!("Back to {keys}"));
                    let back = choice("back", first, enter);
                    choices.push(back.on_click(cx.listener(move |this, _, window, cx| {
                        this.answer_original(id, window, cx);
                    })));
                }
            }
        }
        div()
            .flex()
            .flex_col()
            .children(says.map(|says| {
                div()
                    .h(px(24.))
                    .truncate()
                    .text_size(px(14.))
                    .text_color(theme.soft)
                    .child(says)
            }))
            .child(div().flex().ml(px(-8.)).gap(px(4.)).children(choices))
    }

    /// Has the keyboard while keys are waited for, and shows those that are held.
    pub(super) fn keys_ear(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let page = &self.screen.as_ref()?.keys;
        page.asking.as_ref()?;
        let ear = div()
            .id("new-keys")
            .track_focus(&page.focus)
            .role(Role::Group)
            .aria_label("Press the new keys. Escape keeps the old ones.")
            .absolute()
            .size_0()
            .on_modifiers_changed(cx.listener(|this, event, _, cx| this.hold_keys(event, cx)));
        Some(ear.into_any_element())
    }
}

fn always_row(name: &'static str, keys: &'static str, theme: Theme) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .h(px(ROW))
        .child(div().flex_1().min_w_0().truncate().child(name))
        .child(
            div()
                .flex_none()
                .text_size(px(14.))
                .text_color(theme.soft)
                .child(keys),
        )
        .into_any_element()
}
