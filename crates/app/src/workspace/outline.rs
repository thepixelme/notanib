//! The panel on the right of the page: the note's headings, and under them the
//! notes with a link to it.

use super::sidebar::{menu_shadow, pressed};
use super::title_bar::{press, tip};
use super::*;
use crate::ease::Few;
use crate::icons::{self, icon};
use gpui::{ListAlignment, ListState, MouseButton, StyledText, list};
use notanib_core::formatted::Page;
use notanib_core::markdown::highlight;
use notanib_core::outline::{Heading, heading_at, headings};
use notanib_core::{Buffer, Rope, glimpse};

pub(super) const WIDE: f32 = 290.;
/// A page beside it is at least this wide. With less it lies over the page.
const LEAST: f32 = 440.;
const LEFT: f32 = 22.;
/// A heading under another starts this much further in, up to so many times.
const STEP: f32 = 18.;
const STEPS: usize = 3;
/// How long nothing is typed before the headings are read again.
const PAUSE: Duration = Duration::from_millis(180);

/// A note with a link to this one, and the words around that.
#[derive(Clone)]
struct Back {
    path: PathBuf,
    title: SharedString,
    says: SharedString,
    /// The link's own words in it.
    link: Range<usize>,
}

#[derive(Clone, Copy)]
enum Item {
    Outline,
    Heading(usize),
    NoHeadings,
    Backlinks,
    Back(usize),
    NoBacks,
    End,
}

/// The headings, which is current, and each backlink with its link.
#[cfg(test)]
pub(super) type Listed = (Vec<String>, Option<usize>, Vec<(String, String, String)>);

pub(super) struct Outline {
    pub focus: FocusHandle,
    headings: Rc<[Heading]>,
    /// None until they were looked for.
    backs: Option<Rc<[Back]>>,
    items: Rc<[Item]>,
    list: ListState,
    /// What the headings are of.
    read: Option<(gpui::EntityId, u64)>,
    reading: Option<Task<()>>,
    /// What the backlinks are to, and whether anything changed since.
    to: Option<PathBuf>,
    pub stale: bool,
    looking: Option<Task<()>>,
    /// The heading the writer is under.
    under: Option<usize>,
    marks: Few<usize>,
    /// The one the pointer is on.
    warm: Option<usize>,
    warms: Few<usize>,
    /// Where the arrow keys are, among the headings and then the backlinks.
    on: usize,
}

impl Outline {
    pub fn new(cx: &mut App) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            headings: Rc::new([]),
            backs: None,
            items: Rc::new([]),
            list: ListState::new(0, ListAlignment::Top, px(200.)),
            read: None,
            reading: None,
            to: None,
            stale: false,
            looking: None,
            under: None,
            marks: Few::default(),
            warm: None,
            warms: Few::default(),
            on: 0,
        }
    }

    fn backs(&self) -> &[Back] {
        self.backs.as_deref().unwrap_or_default()
    }

    fn count(&self) -> usize {
        self.headings.len() + self.backs().len()
    }

    /// Which of the list's items the arrow keys are on.
    fn item_of(&self, on: usize) -> Option<usize> {
        self.items.iter().position(|item| match item {
            Item::Heading(ix) => *ix == on,
            Item::Back(ix) => *ix + self.headings.len() == on,
            _ => false,
        })
    }

    fn arrange(&mut self) {
        let mut items = vec![Item::Outline];
        items.extend((0..self.headings.len()).map(Item::Heading));
        if self.headings.is_empty() && self.read.is_some() {
            items.push(Item::NoHeadings);
        }
        items.push(Item::Backlinks);
        items.extend((0..self.backs().len()).map(Item::Back));
        if self.backs.as_ref().is_some_and(|backs| backs.is_empty()) {
            items.push(Item::NoBacks);
        }
        items.push(Item::End);
        let top = self.list.logical_scroll_top();
        self.list.reset(items.len());
        self.list.scroll_to(top);
        self.items = items.into();
        self.on = self.on.min(self.count().saturating_sub(1));
    }

    #[cfg(test)]
    pub fn listed(&self) -> Listed {
        let headings = self.headings.iter();
        let headings = headings.map(|it| format!("{}{}", " ".repeat(it.depth), it.text));
        let backs = self.backs().iter().map(|it| {
            let link = it.says[it.link.clone()].to_owned();
            (it.title.to_string(), it.says.to_string(), link)
        });
        (headings.collect(), self.under, backs.collect())
    }
}

impl Workspace {
    /// Focus and Version History have the window without it.
    pub(super) fn outline_shown(&self) -> bool {
        self.state.outline && !self.quiet && self.note.is_some() && self.versions.is_none()
    }

    /// With two notes open the list of notes makes room for it.
    pub(super) fn list_gives_way(&self) -> bool {
        self.outline_shown() && !self.narrow && (self.state.open.is_two() || self.is_picking())
    }

    /// It lies over the page, which has no room beside it.
    pub(super) fn outline_over(&self, window: &Window) -> bool {
        let beside = !self.narrow && self.has_folders() && self.list_shown();
        let whole = f32::from(window.viewport_size().width);
        let room = whole - WIDE - if beside { self.list_width(window) } else { 0. };
        let two = self.state.open.is_two() || self.is_picking();
        room / if two { 2. } else { 1. } < LEAST
    }

    /// The room for the pages, between the list and this.
    pub(super) fn room_for_pages(&self, window: &Window) -> f32 {
        let whole = f32::from(window.viewport_size().width);
        // What lies over the page takes nothing from it.
        let list = !self.narrow && self.has_folders() && self.list_shown();
        let list = if list { self.width } else { 0. };
        let outline = self.outline_shown() && !self.outline_over(window);
        whole - list - if outline { WIDE } else { 0. }
    }

    /// From the menus and the keyboard. If it is there, the keyboard goes to it
    /// first.
    pub(super) fn toggle_outline(
        &mut self,
        _: &ToggleOutline,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.outline_shown() && self.outline.focus.is_focused(window) {
            return self.close_outline(window, cx);
        }
        if !self.outline_shown() {
            self.open_outline(window, cx);
        }
        if self.outline_shown() {
            self.outline.on = self.outline.under.unwrap_or(0);
            window.focus(&self.outline.focus.clone(), cx);
        }
    }

    fn press_outline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.outline_shown() {
            self.close_outline(window, cx);
        } else {
            self.open_outline(window, cx);
        }
    }

    fn open_outline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.note.is_none() {
            return;
        }
        self.finish_renaming(window, cx);
        if self.versions.is_some() {
            self.leave_versions(window, cx);
        }
        self.set_quiet(false, cx);
        self.state.outline = true;
        // Only one of them lies over a narrow page.
        self.list_over = false;
        self.remember();
        cx.notify();
    }

    pub(super) fn close_outline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.outline = false;
        if self.outline.focus.contains_focused(window, cx) {
            self.focus_note(window, cx);
        }
        self.remember();
        cx.notify();
    }

    /// Escape there: back to the writing.
    fn leave_outline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.narrow {
            return self.close_outline(window, cx);
        }
        self.focus_note(window, cx);
        cx.notify();
    }

    /// Before a frame: reads what is no longer what the note says.
    pub(super) fn keep_outline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.moves.not_begun() && self.outline_over(window) {
            // The app opens on the writing, not on something over it.
            self.state.outline = false;
        }
        if !self.outline_shown() {
            if self.outline.focus.contains_focused(window, cx) {
                self.focus_note(window, cx);
            }
            if self.outline.read.is_some() && self.moves.outline_gone() {
                // Another time it starts anew.
                let outline = Outline {
                    focus: self.outline.focus.clone(),
                    ..Outline::new(cx)
                };
                self.outline = outline;
            }
            return;
        }
        let Some(note) = &self.note else { return };
        let (path, editor) = (note.path.clone(), note.editor.clone());
        let now = (editor.entity_id(), editor.read(cx).version());
        let outline = &mut self.outline;
        if outline.read != Some(now) {
            let same = outline.read.is_some_and(|read| read.0 == now.0);
            outline.read = Some(now);
            self.read_headings(
                editor.clone(),
                if same { PAUSE } else { Duration::ZERO },
                cx,
            );
        }
        if self.outline.to.as_ref() != Some(&path) || self.outline.stale {
            self.look_for_backlinks(path, cx);
        }
        let outline = &mut self.outline;
        let under = heading_at(&outline.headings, editor.read(cx).reading_at());
        if outline.under != under {
            outline.under = under;
            let item = under.and_then(|under| outline.item_of(under));
            if let Some(item) = item
                && outline.warm.is_none()
                && !outline.focus.is_focused(window)
            {
                outline.list.scroll_to_reveal_item(item);
            }
        }
        outline.marks.follow(under, motion::MARK, window, cx);
        outline
            .warms
            .follow(outline.warm, motion::HOVER, window, cx);
    }

    fn read_headings(&mut self, editor: Entity<Editor>, wait: Duration, cx: &mut Context<Self>) {
        self.outline.reading = Some(cx.spawn(async move |this, cx| {
            if !wait.is_zero() {
                cx.background_executor().timer(wait).await;
            }
            let Ok(text) = this.update(cx, |_, cx| editor.read(cx).text().clone()) else {
                return;
            };
            let read = cx
                .background_spawn(async move { read_headings(text) })
                .await;
            this.update(cx, |this, cx| {
                // An edit since then would have started another.
                this.outline.headings = read.into();
                this.outline.under = None;
                this.outline.arrange();
                cx.notify();
            })
            .ok();
        }));
    }

    fn look_for_backlinks(&mut self, note: PathBuf, cx: &mut Context<Self>) {
        let same = self.outline.to.as_ref() == Some(&note);
        self.outline.to = Some(note.clone());
        self.outline.stale = false;
        if !same {
            self.outline.backs = None;
            self.outline.arrange();
        }
        let names = self.links.names().filter(|_| self.library_read).cloned();
        // It looks again when they are known.
        let Some(names) = names else { return };
        let library = self.library.clone();
        let look = cx.background_spawn(async move {
            let found = library.linking_to(&note, &names).into_iter();
            let backs = found.filter_map(|(entry, links)| {
                let text = store::load(&entry.path).ok()?.text.to_string();
                // The file may have changed since it was read for this.
                let first = links.first().filter(|it| text.get((*it).clone()).is_some());
                let (says, link) =
                    first.map_or_else(Default::default, |link| glimpse::around(&text, link));
                Some(Back {
                    path: entry.path,
                    title: entry.title.into(),
                    says: says.into(),
                    link,
                })
            });
            backs.collect::<Vec<_>>()
        });
        self.outline.looking = Some(cx.spawn(async move |this, cx| {
            let backs = look.await;
            this.update(cx, |this, cx| {
                this.outline.backs = Some(backs.into());
                this.outline.arrange();
                cx.notify();
            })
            .ok();
        }));
    }

    fn step_outline(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(last) = self.outline.count().checked_sub(1) else {
            return;
        };
        self.outline.on = self.outline.on.saturating_add_signed(by).min(last);
        if let Some(item) = self.outline.item_of(self.outline.on) {
            self.outline.list.scroll_to_reveal_item(item);
        }
        cx.notify();
    }

    /// Goes to a heading, or to a note that has a link here.
    fn choose_in_outline(
        &mut self,
        on: usize,
        beside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.note.as_ref().map(|note| note.editor.clone()) else {
            return;
        };
        self.outline.on = on;
        if let Some(heading) = self.outline.headings.get(on) {
            let at = heading.at;
            editor.update(cx, |editor, cx| editor.go_to_heading(at, window, cx));
            if self.narrow {
                self.close_outline(window, cx);
            }
            self.focus_note(window, cx);
        } else {
            let at = on - self.outline.headings.len();
            let Some(path) = self.outline.backs().get(at).map(|it| it.path.clone()) else {
                return;
            };
            if self.narrow {
                self.close_outline(window, cx);
            }
            self.go_from(&editor, &path, beside, window, cx);
        }
        cx.notify();
    }

    pub(super) fn outline_button(
        &self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        title_bar::in_row(press("outline-button", "Outline and backlinks", theme))
            .tooltip(title_bar::tip_for(
                "Outline and backlinks",
                ToggleOutline,
                theme,
            ))
            .aria_toggled(self.outline_shown().into())
            .bg(theme.hover.opacity(self.now.outline))
            .child(icon(&icons::OUTLINE, theme.ink))
            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                if pressed(event).is_some() {
                    this.press_outline(window, cx);
                } else {
                    this.toggle_outline(&ToggleOutline, window, cx);
                }
            }))
    }

    /// The panel, as far as it is in the window by now.
    pub(super) fn draw_outline(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let part = self.now.outline;
        let shown = self.outline_shown();
        if part <= 0. && !shown {
            return None;
        }
        let over = self.now.outline_room < 1. && self.outline_over(window);
        let keyboard = self.outline.focus.is_focused(window) && window.last_input_was_keyboard();
        let rows =
            cx.processor(move |this, ix: usize, _, cx| this.outline_item(ix, keyboard, theme, cx));
        let cross = press("close-outline", "Close the outline and backlinks", theme)
            .absolute()
            .top(px(15.))
            .right(px(10.))
            .w(px(28.))
            .h(px(28.))
            .justify_center()
            .tooltip(tip("Close", String::new(), theme))
            .child(icon(&icons::CROSS, theme.soft))
            .on_click(cx.listener(|this, _, window, cx| this.close_outline(window, cx)));
        let list = div()
            .id("outline")
            .key_context("Outline")
            .track_focus(&self.outline.focus)
            .role(Role::ListBox)
            .aria_label("Outline and backlinks")
            .on_action(cx.listener(|this, _: &PreviousNote, _, cx| this.step_outline(-1, cx)))
            .on_action(cx.listener(|this, _: &NextNote, _, cx| this.step_outline(1, cx)))
            .on_action(cx.listener(|this, _: &PreviousNotes, _, cx| this.step_outline(-10, cx)))
            .on_action(cx.listener(|this, _: &NextNotes, _, cx| this.step_outline(10, cx)))
            .on_action(cx.listener(|this, _: &FirstNote, _, cx| {
                this.step_outline(isize::MIN, cx);
            }))
            .on_action(cx.listener(|this, _: &LastNote, _, cx| {
                this.step_outline(isize::MAX, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenRow, window, cx| {
                this.choose_in_outline(this.outline.on, false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenRowBeside, window, cx| {
                this.choose_in_outline(this.outline.on, true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &GoToPage, window, cx| {
                this.leave_outline(window, cx);
            }))
            .size_full()
            .child(list(self.outline.list.clone(), rows).size_full());
        let el = div()
            .id("outline-panel")
            .occlude()
            .absolute()
            .top_0()
            .right(window.pixel_snap(px(WIDE * (part - 1.))))
            .w(px(WIDE))
            .h_full()
            .bg(theme.list)
            .border_l_1()
            .border_color(theme.line)
            .font(Typography::get(cx).text)
            .text_color(theme.ink)
            .text_size(px(16.))
            .line_height(px(24.))
            .when(over, |el| el.shadow(vec![menu_shadow()]))
            // The page keeps the keyboard.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .child(list)
            .child(cross);
        Some(unless(shown, el))
    }

    fn outline_item(
        &self,
        ix: usize,
        keyboard: bool,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let outline = &self.outline;
        let name = |says: SharedString| {
            div()
                .font_family(crate::fonts::INTERFACE)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(12.5))
                .line_height(px(20.))
                .text_color(theme.soft)
                .child(says)
        };
        let nothing = |says: &'static str| {
            div()
                .px(px(LEFT))
                .py(px(3.))
                .text_size(px(15.))
                .italic()
                .text_color(theme.soft)
                .child(says)
                .into_any_element()
        };
        let Some(item) = outline.items.get(ix) else {
            return div().into_any_element();
        };
        match *item {
            Item::Outline => div()
                .pt(px(20.))
                .pb(px(7.))
                .px(px(LEFT))
                .child(name("Outline".into()))
                .into_any_element(),
            Item::NoHeadings => nothing("No headings in this note."),
            Item::NoBacks => nothing("No notes link here."),
            Item::End => div().h(px(20.)).into_any_element(),
            Item::Backlinks => {
                let count = outline.backs().len();
                let count = (count > 0).then(|| self.settings.number_format.write(count));
                div()
                    .pt(px(22.))
                    .px(px(LEFT))
                    .child(div().h(px(1.)).bg(theme.line))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .pt(px(19.))
                            .pb(px(7.))
                            .child(name("Backlinks".into()))
                            .children(count.map(|count| name(count.into()))),
                    )
                    .into_any_element()
            }
            Item::Heading(at) => {
                let heading = &outline.headings[at];
                let part = outline.marks.part(|it| *it == at);
                let warm = outline.warms.part(|it| *it == at);
                let inside = heading.depth.min(STEPS) as f32 * STEP;
                let stroke = (part > 0.).then(|| {
                    // It grows out of its middle.
                    div()
                        .absolute()
                        .left(px(10.))
                        .top(px(6.))
                        .bottom(px(6.))
                        .w(px(3.))
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .w_full()
                                .h(gpui::relative(0.4 + 0.6 * part))
                                .bg(theme.accent.opacity(part)),
                        )
                });
                self.outline_row(at, heading.text.clone().into(), keyboard, theme, cx)
                    .aria_selected(outline.under == Some(at))
                    .py(px(6.))
                    .pl(px(LEFT + inside))
                    .pr(px(18.))
                    .when(heading.depth > 0, |el| el.text_size(px(15.)))
                    .text_color(blend(theme.soft, theme.ink, part.max(warm)))
                    .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                        let warm = &mut this.outline.warm;
                        if *on {
                            *warm = Some(at);
                        } else if *warm == Some(at) {
                            *warm = None;
                        }
                        cx.notify();
                    }))
                    .children(stroke)
                    .child(heading.text.clone())
                    .into_any_element()
            }
            Item::Back(at) => {
                let back = &outline.backs()[at];
                let ink = gpui::HighlightStyle {
                    color: Some(theme.ink),
                    ..Default::default()
                };
                let says = StyledText::new(back.says.clone());
                let says = says.with_highlights([(back.link.clone(), ink)]);
                let on = outline.headings.len() + at;
                self.outline_row(on, back.title.clone(), keyboard, theme, cx)
                    .aria_description(back.says.clone())
                    .pt(px(7.))
                    .pb(px(8.))
                    .px(px(LEFT))
                    .child(glow(theme.hover, 0., 0.))
                    .child(div().truncate().child(back.title.clone()))
                    .when(!back.says.is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(px(14.5))
                                .line_height(px(20.))
                                .text_color(theme.soft)
                                .line_clamp(2)
                                .text_ellipsis()
                                .child(says),
                        )
                    })
                    .into_any_element()
            }
        }
    }

    fn outline_row(
        &self,
        on: usize,
        label: SharedString,
        keyboard: bool,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let here = keyboard && self.outline.on == on;
        let ring = here.then(|| {
            div()
                .absolute()
                .inset_0()
                .border_2()
                .border_color(theme.accent)
        });
        div()
            .id(("outline-row", on))
            .role(Role::ListBoxOption)
            .aria_label(label)
            .when(here, |el| el.aria_active_descendant())
            .relative()
            .w_full()
            .cursor_pointer()
            .children(ring)
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                let beside = event.modifiers().secondary(cx);
                this.choose_in_outline(on, beside, window, cx);
            }))
    }
}

fn read_headings(text: Rope) -> Vec<Heading> {
    let marks = highlight(&text.to_string());
    let buffer = Buffer::new(text);
    headings(&Page {
        buffer: &buffer,
        marks: &marks,
        fields: false,
    })
}
