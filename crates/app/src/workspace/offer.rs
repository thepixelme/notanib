//! The quiet line on an empty note that offers the templates. Choosing one
//! fills the note that is there. It is no part of the note, and goes as soon as
//! something is written.

use super::*;
use crate::ease::unless;
use crate::editor::Page;
use crate::finder::Kind;
use gpui::{EntityId, KeyDownEvent, MouseButton, Pixels};
use notanib_core::templates;

const SIZE: Pixels = px(17.);
const HIGH: Pixels = px(32.);
/// Between two of them, and around each for the pointer.
const GAP: Pixels = px(8.);
const AROUND: Pixels = px(6.);
/// The longest name that is shown whole.
const LONGEST: Pixels = px(180.);
const SAYS: &str = "Start with";
const ALL: &str = "Templates\u{2026}";

/// The line on one of the pages.
#[derive(Default)]
pub(super) struct Offer {
    there: There<EntityId>,
    /// What can have the keyboard on it.
    stops: Vec<FocusHandle>,
    warm: Option<usize>,
    live: bool,
}

impl Offer {
    pub(super) fn is_live(&self) -> bool {
        self.live
    }
}

impl Workspace {
    /// The note on this page is empty, and a template could fill it.
    pub(super) fn is_offering(&self, side: usize, cx: &App) -> bool {
        !self.quiet && self.is_empty_note(side, cx)
    }

    fn is_empty_note(&self, side: usize, cx: &App) -> bool {
        self.note_on(side).is_some_and(|note| {
            note.trouble.is_none()
                && !self.is_template(&note.path)
                && note.editor.read(cx).text().byte_len() == 0
        })
    }

    /// On a page this wide, under where the first line will be.
    pub(super) fn offer(
        &mut self,
        side: usize,
        width: Pixels,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let editor = self.editor_on(side)?.entity_id();
        let offering = self.is_offering(side, cx).then_some(editor);
        let offer = &mut self.offers[side];
        offer.live = offering.is_some();
        let (of, part, live) = offer.there.follow(offering, motion::MENU, window, cx)?;
        if of != editor {
            // Another note is there. This was no part of it.
            offer.there = There::default();
            return None;
        }
        let typography = Typography::get(cx);
        let view = gpui::size(width, window.viewport_size().height);
        let page = Page::new(&typography, view, false, window);
        // As many as there is room for in one line. The last shows them all.
        let font = window.text_system().resolve_font(&typography.text);
        let wide = |text: &str| {
            let system = window.text_system();
            let letters = text.chars().map(|c| system.layout_width(font, SIZE, c));
            letters.fold(px(0.), |all, one| all + one)
        };
        let around = GAP + AROUND * 2.;
        let mut room = page.width - wide(SAYS) - wide(ALL) - around * 2.;
        let mut shown = Vec::new();
        for sheet in &self.sheets {
            room -= wide(&sheet.template.name).min(LONGEST) + around;
            if room < px(0.) {
                break;
            }
            shown.push(sheet.template.clone());
        }
        let count = shown.len() + 1;
        let offer = &mut self.offers[side];
        while offer.stops.len() < count {
            offer.stops.push(cx.focus_handle().tab_stop(true));
        }
        let stops = offer.stops[..count].to_vec();
        let warm = offer.warm;
        let choices = (0..count).map(|ix| {
            let template = shown.get(ix).cloned();
            let name: SharedString = match &template {
                Some(template) => template.name.clone().into(),
                None => ALL.into(),
            };
            let (color, says) = match &template {
                Some(_) => (theme.accent, format!("Start with {name}")),
                None => (theme.soft, "Choose a Template".into()),
            };
            let line = div().absolute().left_0().bottom(px(4.)).h(px(1.)).bg(color);
            let line = turned("line", warm == Some(ix), motion::MARK, line, |el, part| {
                el.w(gpui::relative(part))
            });
            let stops = stops.clone();
            let el = div()
                .id(("offer", ix))
                .role(Role::Button)
                .aria_label(says)
                .track_focus(&stops[ix])
                .flex_none()
                .px(AROUND)
                .rounded(px(6.))
                .text_color(color)
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    let warm = &mut this.offers[side].warm;
                    if *over {
                        *warm = Some(ix);
                    } else if *warm == Some(ix) {
                        *warm = None;
                    }
                    cx.notify();
                }))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    let keys = &event.keystroke;
                    if keys.modifiers.modified() {
                        return;
                    }
                    match keys.key.as_str() {
                        "left" => window.focus(&stops[ix.saturating_sub(1)], cx),
                        "right" => window.focus(&stops[(ix + 1).min(count - 1)], cx),
                        "up" | "escape" => {
                            this.turn(side, window, cx);
                            this.focus_note(window, cx);
                        }
                        _ => return,
                    }
                    cx.stop_propagation();
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.turn(side, window, cx);
                    match &template {
                        Some(template) => this.fill_from(template, window, cx),
                        None => this.choose_to_fill(window, cx),
                    }
                }))
                .child(
                    div()
                        .relative()
                        .max_w(LONGEST)
                        .child(div().truncate().child(name))
                        .child(line),
                );
            focus_ring(el, theme)
        });
        let el = div()
            .id("offer")
            .role(Role::Group)
            .aria_label("Start with a template")
            .absolute()
            .top(page.top_margin + typography.line_height + px(8.) - px(5.) * (1. - part))
            .left((width - page.width) / 2.)
            .flex()
            .gap(GAP)
            .whitespace_nowrap()
            .font(typography.text)
            .text_size(SIZE)
            .line_height(HIGH)
            .opacity(part.clamp(0., 1.))
            .child(
                div()
                    .flex_none()
                    .italic()
                    // As far down as the names are, in their rings.
                    .mt(px(2.))
                    .text_color(theme.soft)
                    .child(SAYS),
            )
            .children(choices);
        Some(unless(live, el))
    }

    /// From the empty note down to the line under it.
    pub(super) fn go_to_offer(&mut self, side: usize, window: &mut Window, cx: &mut App) -> bool {
        let first = self.offers[side].stops.first().cloned();
        match first.filter(|_| self.is_offering(side, cx)) {
            Some(first) => {
                window.focus(&first, cx);
                true
            }
            None => false,
        }
    }

    /// All the templates, to fill the note with one of them.
    fn choose_to_fill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_sheets(cx);
        self.open_finder(Kind::Templates(self.sheets.clone()), window, cx);
        if let Some(open) = &mut self.finder {
            open.fills = true;
        }
    }

    /// Puts what a template says in the empty note that is open. One that has
    /// anything in it is never touched.
    pub(super) fn fill_from(
        &mut self,
        template: &Template,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_note(window, cx);
        let on_screen = self.text_on_screen(template.path.as_deref(), cx);
        let Some(note) = &self.note else { return };
        let (editor, template) = (note.editor.clone(), template.clone());
        let read = cx.background_spawn(async move {
            let text = on_screen.map_or_else(|| template.text(), Ok);
            (template.name, text)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (name, text) = read.await;
            this.update_in(cx, |this, window, cx| {
                let side = this.state.open.at();
                let same = this.note.as_ref().is_some_and(|note| note.editor == editor);
                if !same || !this.is_empty_note(side, cx) {
                    return;
                }
                match text {
                    Ok(text) => this.fill(&name, &text, window, cx),
                    Err(error) => this.say(format!("Can't start from this template: {error}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn fill(&mut self, name: &str, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = &self.note else { return };
        let (path, editor) = (note.path.clone(), note.editor.clone());
        // Without a name of its own it gets the one it would have had.
        let title = store::title(&path);
        let named = store::is_unnamed(&title).then(|| self.free_title(&path, name));
        let title = named.as_ref().unwrap_or(&title);
        let text = templates::fill(text, title, &self.moment());
        editor.update(cx, |editor, cx| {
            editor.begin_with(&text, templates::first_gap(&text), cx);
        });
        if let Some(title) = named {
            self.change_place(path, Change::Title(title), window, cx);
        }
    }

    /// This title, or the next one that no other note in the folder has.
    fn free_title(&self, path: &Path, name: &str) -> String {
        let folder = path.parent();
        let taken = |title: &str| {
            let beside = self.notes.iter().filter(|it| it.path.parent() == folder);
            let mut titles = beside.map(|it| it.title.to_lowercase());
            titles.any(|it| it == title.to_lowercase())
        };
        let more = (2..).map(|number| format!("{name} {number}"));
        let mut all = std::iter::once(name.to_owned()).chain(more);
        all.find(|title| !taken(title)).unwrap_or_default()
    }
}
