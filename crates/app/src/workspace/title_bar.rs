//! The bar across the top of the window, the ribbon that hangs from it, and
//! Focus, which leaves only the page.

use super::*;
use crate::editor::Page;
use crate::icons::{self, RIBBON_HEIGHT, RIBBON_WIDTH, icon};
use crate::motion::{Moving, between};
use gpui::{
    AnyView, CursorStyle, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    WindowControlArea, canvas,
};

pub(super) const HEIGHT: f32 = if cfg!(windows) { 48. } else { 50. };
/// How high a sign is to press.
pub(super) const PRESS: f32 = 30.;
/// The same in this row, which Windows has a little higher.
const PRESS_HERE: f32 = if cfg!(windows) { 32. } else { PRESS };
/// Clear of the window's own buttons.
const LEFT: f32 = if cfg!(target_os = "macos") {
    93.
} else if cfg!(windows) {
    17.
} else {
    23.
};
/// Where the first sign is pressed.
pub(super) const START: f32 = LEFT - 8.;
/// On Windows the row has the window's buttons at its end, and they are ours to
/// draw.
const BUTTON: f32 = 46.;
pub(super) const BUTTONS: f32 = if cfg!(windows) { 3. * BUTTON } else { 0. };
/// From the last sign to them, or to the edge.
const END: f32 = if cfg!(windows) { 10. } else { 18.5 - 8. };
/// From the top of the row to a sign.
const DOWN: f32 = (HEIGHT - 1. - PRESS_HERE) / 2.;
/// How far an arrow key moves the edge of the list.
const EDGE_STEP: f32 = 20.;
/// From the edge of the list to the ribbon: as far as the dates in the list
/// are from it on the other side.
const RIBBON_LEFT: f32 = 23.;
/// How much of the ribbon shows on a note without a bookmark.
const TAIL: f32 = 16.;
/// Between it and the words, at least. In a narrow margin it gets smaller, and
/// its place stays, or the two gaps beside the line would differ.
const CLEAR_OF_WORDS: f32 = 8.;
/// Around the ribbon, where a press still reaches it.
const REACH: f32 = 4.;
const REACH_UNDER_TAIL: f32 = 12.;

impl Workspace {
    pub(super) fn title_bar(
        &mut self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let settings = self.screen.is_some();
        let open = self.has_folders();
        let bar_shown = self.state.format_bar;
        // How much there is of what Focus takes away, and of the way out of it.
        // One is gone before the other comes, as they share a place.
        let not_quiet = (1. - self.now.quiet * 2.).clamp(0., 1.);
        let way_out = (self.now.quiet * 2. - 1.).clamp(0., 1.);
        // The settings take the same place, and leave it the same way.
        let under = (1. - self.now.screen * 2.).clamp(0., 1.);
        let done = (self.now.screen * 2. - 1.).clamp(0., 1.);
        let (loud, way_out) = (not_quiet.min(under), way_out.min(under));
        let quiet = self.quiet;
        // Without the list, the way to the settings that is under it is up here.
        let gear = (!open || !self.list_is_out()).then_some(());
        let gear = self.gears.follow(gear, motion::SEARCH, window, cx);
        // On Windows the names of the menus take the place of the signs. In Focus
        // there are neither.
        let named = self.window_menus.is_open();
        let tight = self.words_are_tight(window);
        // Settings is in the menus there too.
        let small = cfg!(windows) && window.viewport_size().width < px(SMALL);
        let words = (menu_bar::HERE && not_quiet > 0.).then(|| {
            let words = self.words(theme, window, cx);
            let words = div().occlude().opacity(not_quiet).child(words);
            // The gap to the next sign.
            words.mr(px(if named { 0. } else { 3. }))
        });
        let (line, soft) = if cfg!(windows) {
            let line = theme.line.opacity(1. - self.now.quiet);
            (line, blend(theme.ink, theme.soft, self.now.quiet))
        } else {
            (theme.line, theme.ink)
        };
        // Another window is in front.
        let behind = cfg!(windows) && !window.is_window_active();
        div()
            .id("title-bar")
            .when(behind, |el| el.opacity(BEHIND))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(HEIGHT))
            .pl(px(START))
            .when(!cfg!(windows), |el| el.pr(px(END)))
            .border_b_1()
            .border_color(line)
            .font(Typography::get(cx).text)
            .text_size(px(16.))
            .line_height(px(24.))
            .on_mouse_down(MouseButton::Left, |event: &MouseDownEvent, window, _| {
                // The page keeps the keyboard.
                window.prevent_default();
                if cfg!(windows) {
                    // Windows does it all itself, where it is told to. See `ground`.
                } else if event.click_count == 2 {
                    window.titlebar_double_click();
                } else {
                    window.start_window_move();
                }
            })
            .when(cfg!(windows), |el| el.child(ground()))
            .children(words)
            .child(unless(
                !settings,
                div()
                    .id("places")
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .opacity(loud)
                    .when(cfg!(windows) && loud > 0., |el| el.occlude())
                    .when(open && loud > 0. && !named, |el| {
                        let says = if self.list_shown() {
                            "Hide the notes"
                        } else {
                            "Show the notes"
                        };
                        el.child(
                            in_row(press("sidebar-button", says, theme))
                                .tooltip(tip_for(says, ToggleSidebar, theme))
                                .child(icon(&icons::SIDEBAR, theme.ink))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_sidebar(&ToggleSidebar, window, cx);
                                })),
                        )
                    })
                    .when(self.note.is_some() && loud > 0. && !named, |el| {
                        el.child(self.pages_button(theme, cx))
                    })
                    .when(loud > 0. && !named && !small, |el| {
                        el.children(gear.map(|((), part, live)| {
                            let gear = in_row(press("settings-button", "Settings", theme))
                                .tooltip(tip_for("Settings", OpenSettings, theme))
                                .child(icon(&icons::SETTINGS, theme.ink))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_settings(&OpenSettings, window, cx);
                                }));
                            let gear = div()
                                .relative()
                                .top(px(5. * (1. - part)))
                                .when(part < 1., |el| el.opacity(solid(part, live)))
                                .child(gear);
                            unless(live, gear)
                        }))
                    }),
            ))
            .child(unless(
                !settings,
                div()
                    .id("tools")
                    .when(cfg!(windows), |el| el.ml_auto().pr(px(END)))
                    .when(cfg!(windows) && loud > 0. && !tight, |el| el.occlude())
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .opacity(loud)
                    .when(self.note.is_some() && loud > 0. && !tight, |el| {
                        el.child(self.outline_button(theme, cx))
                    })
                    .when(open && loud > 0. && !tight, |el| {
                        el.child(
                            in_row(press("format-button", "Formatting", theme))
                                .tooltip(tip_for("Formatting", ToggleFormatBar, theme))
                                .aria_toggled(bar_shown.into())
                                .child("Aa")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_format_bar(&ToggleFormatBar, window, cx);
                                })),
                        )
                        .child(
                            in_row(press("focus-button", "Focus", theme))
                                .tooltip(tip_for("Focus", ToggleFocus, theme))
                                .child("Focus")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_focus(&ToggleFocus, window, cx);
                                })),
                        )
                    }),
            ))
            .when(cfg!(windows), |el| {
                el.child(buttons(theme, soft, window, cx))
            })
            .when(done > 0. || settings, |el| {
                let screen = self.screen.as_ref().or(self.screen_left.as_ref());
                let export = screen.is_some_and(|screen| screen.export.is_some());
                // Where the way in was, when that was up here.
                let was_here = !export && !(open && self.list_is_out()) && !named;
                let el = el.when(was_here, |el| {
                    // After the signs that were before it, and a gap after each.
                    let sign = |shown: bool, width: f32| match shown {
                        true => width + 12. + 3.,
                        false => 0.,
                    };
                    let before = if cfg!(windows) {
                        // The menus stay there, and all of them are as wide.
                        if small { 37. } else { 3. * 37. }
                    } else {
                        sign(open, icons::SIDEBAR.width)
                            + sign(self.note.is_some(), icons::BOOK.width)
                    };
                    el.child(
                        div()
                            .id("way-back-to-notes")
                            .absolute()
                            .top(px(DOWN))
                            .left(px(START + before))
                            .opacity(done)
                            .child(unless(settings, Self::to_notes(theme, cx))),
                    )
                });
                let says = if export { "Cancel" } else { "Done" };
                let button = in_row(press("done", says, theme))
                    .tooltip(tip(says, "Esc".into(), theme))
                    // Readable whatever font the writer tries.
                    .font_family(crate::fonts::here(crate::fonts::WRITING))
                    .child(says)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_settings(&CloseSettings, window, cx);
                    }));
                el.child(
                    div()
                        .id("way-back")
                        .absolute()
                        .top(px(DOWN))
                        .right(px(BUTTONS + END))
                        .when(cfg!(windows), |el| el.occlude())
                        .opacity(done)
                        .child(unless(settings, button)),
                )
            })
            .when(open && (way_out > 0. || quiet && !settings), |el| {
                // Over the others while they go, so that nothing shifts.
                el.child(
                    div()
                        .id("way-out")
                        .absolute()
                        .top(px(DOWN))
                        .right(px(BUTTONS + END))
                        .when(cfg!(windows), |el| el.occlude())
                        .opacity(way_out)
                        .child(unless(
                            !settings,
                            in_row(press("focus-button", "Exit Focus", theme))
                                .tooltip(tip("Exit Focus", "Esc".into(), theme))
                                .child(icon(&icons::LEAVE, theme.ink))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_focus(&ToggleFocus, window, cx);
                                })),
                        )),
                )
            })
    }

    /// A book lies open with two pages.
    fn pages_button(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let two = self.state.open.is_two() || self.is_picking();
        in_row(press("pages-button", "Two pages", theme))
            .tooltip(tip_for("Two pages", TwoPages, theme))
            .aria_toggled(two.into())
            .child(icon(&icons::BOOK, theme.ink))
            .on_click(cx.listener(|this, _, window, cx| this.two_pages(&TwoPages, window, cx)))
    }

    /// Hangs beside the page while a note is on it, close to the list. Without a
    /// bookmark only its tail shows, so there is always something to press.
    pub(super) fn ribbon(
        &self,
        side: usize,
        width: Pixels,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let now = self.now;
        let note = self.note_on(side).filter(|_| now.quiet < 1.)?;
        let (down, warm) = (now.ribbon[side], now.warm[side]);
        let marked = self.state.bookmarks.contains(&note.path);
        let page = Page::new(
            &Typography::get(cx),
            gpui::size(width, window.viewport_size().height),
            false,
            window,
        );
        let margin = (width - page.width) / 2.;
        let room = margin / px(1.) - RIBBON_LEFT - CLEAR_OF_WORDS;
        let scale = (room / RIBBON_WIDTH).min(1.);
        let (wide, high) = (RIBBON_WIDTH * scale, RIBBON_HEIGHT * scale);
        let left = px(RIBBON_LEFT);
        // Focus draws all of it back into the binding.
        let shown = between(TAIL * scale, high, down) * (1. - now.quiet);
        // Without a bookmark it is only half there, unless the pointer is on it.
        // Any longer than its tail, it soon has its whole colour.
        let color = (down * 3.).clamp(0., 1.).max(warm);
        let strength = between(0.5, 1., color);
        // Past its length for a moment, it gives where it comes out.
        let whole = high.max(shown);
        let el = div()
            .id("ribbon")
            .role(Role::Button)
            .aria_label("Bookmark")
            .aria_toggled(marked.into())
            .tab_index(0)
            .occlude()
            .tooltip(tip_for("Bookmark", ToggleBookmark, theme))
            .absolute()
            // The ring's width is always there.
            .top(px(-RING))
            .left(left - px(REACH + RING))
            .px(px(REACH))
            .pb(px(if marked { REACH } else { REACH_UNDER_TAIL }))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.turn(side, window, cx);
                this.toggle_bookmark(&ToggleBookmark, window, cx);
            }))
            .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                this.warm_ribbon(side, *on, cx);
            }))
            .child(
                div()
                    .relative()
                    .w(px(wide))
                    .h(px(shown))
                    .overflow_hidden()
                    .opacity(strength)
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .w_full()
                            .h(px(whole - high))
                            .bg(theme.ribbon),
                    )
                    .child(
                        icon(&icons::RIBBON, theme.ribbon)
                            .absolute()
                            .bottom_0()
                            .w(px(wide))
                            .h(px(high)),
                    ),
            );
        Some(focus_ring(el, theme).into_any_element())
    }

    /// Marks the open note, in what notanib remembers and never in its file.
    pub(super) fn toggle_bookmark(
        &mut self,
        _: &ToggleBookmark,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(note) = &self.note {
            self.mark(note.path.clone(), cx);
        }
    }

    /// Any note, or takes its bookmark away.
    pub(super) fn mark(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.unmark(&path).is_none() {
            self.state.bookmarks.insert(0, path);
        }
        self.relist();
        self.remember();
        cx.notify();
    }

    /// Takes a note's bookmark away. Where among the others it was.
    pub(super) fn unmark(&mut self, path: &Path) -> Option<usize> {
        let marks = &mut self.state.bookmarks;
        let at = marks.iter().position(|marked| marked == path)?;
        marks.remove(at);
        Some(at)
    }

    pub(super) fn toggle_focus(
        &mut self,
        _: &ToggleFocus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_quiet(!self.quiet, cx);
        if self.finder.is_none() {
            self.focus_note(window, cx);
        }
    }

    /// Nothing else of the layout changes, so leaving Focus brings it back.
    pub(super) fn set_quiet(&mut self, quiet: bool, cx: &mut Context<Self>) {
        if self.quiet == quiet {
            return;
        }
        self.quiet = quiet;
        for editor in self.editors_shown() {
            editor.update(cx, |editor, cx| editor.set_quiet(quiet, cx));
        }
        cx.notify();
    }

    pub(super) fn toggle_sidebar(
        &mut self,
        _: &ToggleSidebar,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.search_field.focus_handle(cx).is_focused(window) {
            self.focus_note(window, cx);
        }
        if self.drop_search(cx).is_some() {
            self.relist();
        }
        if self.quiet || self.list_gives_way() {
            self.bring_list(cx);
        } else if self.narrow {
            if self.list_over {
                self.list_over = false;
            } else {
                self.bring_list(cx);
            }
        } else {
            self.state.sidebar_hidden = !self.state.sidebar_hidden;
        }
        self.remember();
        cx.notify();
    }

    // The width of the list.

    fn own_width(&self) -> f32 {
        let width = self.state.sidebar_width.unwrap_or(SIDEBAR_WIDTH);
        width.clamp(*SIDEBAR_WIDTHS.start(), *SIDEBAR_WIDTHS.end())
    }

    /// A list wider than ours gets smaller with the window first, down to ours,
    /// and only then has no room beside the page.
    pub(super) fn is_narrow(&self, window: &Window) -> bool {
        let list = self.own_width().min(SIDEBAR_WIDTH);
        self.note.is_some() && window.viewport_size().width < px(list + self.least_for_pages())
    }

    /// Beside the list a second page may be folded, but not the first.
    fn least_for_pages(&self) -> f32 {
        let folded = if self.state.open.is_two() || self.is_picking() {
            columns::FOLDED
        } else {
            0.
        };
        ROOM_FOR_PAGE + folded
    }

    /// As wide as it can be in this window.
    fn widest(&self, window: &Window) -> f32 {
        let whole = f32::from(window.viewport_size().width);
        let over = whole - PAST_LIST;
        let beside = whole - self.least_for_pages();
        let most = if self.narrow {
            over
        } else if self.note.is_some() {
            beside
        } else {
            beside.max(SIDEBAR_WIDTH).min(over)
        };
        most.max(*SIDEBAR_WIDTHS.start())
    }

    pub(super) fn list_width(&self, window: &Window) -> f32 {
        self.own_width().min(self.widest(window))
    }

    /// The line beside the list, to take hold of. While it is held nothing else
    /// answers to the pointer.
    pub(super) fn edge(&self, at: Pixels, cx: &mut Context<Self>) -> AnyElement {
        const REACH: f32 = 5.;
        let this = cx.weak_entity();
        let held = self.edge_held.is_some();
        let follow = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                if !held {
                    return;
                }
                window.set_window_cursor_style(CursorStyle::ResizeColumn);
                let moved = this.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase.capture() {
                        moved
                            .update(cx, |this, cx| {
                                if event.pressed_button == Some(MouseButton::Left) {
                                    this.drag_edge(event.position.x, window, cx);
                                } else {
                                    this.let_go_of_edge(cx);
                                }
                            })
                            .ok();
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        this.update(cx, |this, cx| this.let_go_of_edge(cx)).ok();
                    }
                });
            },
        );
        div()
            .id("sidebar-edge")
            .key_context("Edge")
            .role(Role::Splitter)
            .aria_label("Width of the sidebar")
            .tab_index(0)
            .focus_visible(|el| el.bg(Theme::get(cx).accent.opacity(0.3)))
            .on_action(cx.listener(|this, _: &NarrowList, window, cx| {
                this.step_edge(-EDGE_STEP, window, cx);
            }))
            .on_action(cx.listener(|this, _: &WidenList, window, cx| {
                this.step_edge(EDGE_STEP, window, cx);
            }))
            .absolute()
            .top_0()
            .h_full()
            .map(|el| {
                if held {
                    el.left_0().w_full()
                } else {
                    el.left(at - px(REACH + 0.5)).w(px(2. * REACH))
                }
            })
            .occlude()
            .cursor(CursorStyle::ResizeColumn)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    if event.click_count == 2 {
                        this.reset_sidebar(&ResetSidebar, window, cx);
                    } else {
                        this.edge_held = Some(f32::from(event.position.x) - this.now.width);
                        cx.notify();
                    }
                }),
            )
            .child(follow.size_full())
            .into_any_element()
    }

    fn drag_edge(&mut self, to: Pixels, window: &Window, cx: &mut Context<Self>) {
        let Some(from) = self.edge_held else { return };
        let width = (f32::from(to) - from).round();
        let most = self.widest(window).min(*SIDEBAR_WIDTHS.end());
        let width = width.clamp(*SIDEBAR_WIDTHS.start(), most);
        if self.state.sidebar_width.unwrap_or(SIDEBAR_WIDTH) != width {
            self.state.sidebar_width = Some(width);
            cx.notify();
        }
    }

    /// The same from the keyboard.
    fn step_edge(&mut self, by: f32, window: &Window, cx: &mut Context<Self>) {
        let most = self.widest(window).min(*SIDEBAR_WIDTHS.end());
        let width = (self.list_width(window) + by).clamp(*SIDEBAR_WIDTHS.start(), most);
        self.state.sidebar_width = Some(width);
        self.width_glides = true;
        self.remember();
        cx.notify();
    }

    fn let_go_of_edge(&mut self, cx: &mut Context<Self>) {
        self.edge_held = None;
        self.remember();
        cx.notify();
    }

    /// Back to our width.
    pub(super) fn reset_sidebar(
        &mut self,
        _: &ResetSidebar,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shown = self.list_shown();
        self.edge_held = None;
        self.state.sidebar_width = None;
        self.width_glides = true;
        // It may have fitted beside the page only because it was narrow.
        self.list_over |= shown && self.is_narrow(window);
        self.remember();
        cx.notify();
    }
}

/// What a sign means, for a pointer that rests on it.
struct Tip {
    says: SharedString,
    keys: SharedString,
    theme: Theme,
    part: Moving,
}

impl Render for Tip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.part.go(1., motion::MENU, cx);
        let part = self.part.now(window, cx);
        let theme = self.theme;
        let says = div()
            .flex()
            .gap(px(8.))
            .px(px(8.))
            .py(px(3.))
            .bg(theme.paper)
            .border_1()
            .border_color(theme.edge.unwrap_or(theme.line))
            .rounded(px(6.))
            .font_family(crate::fonts::INTERFACE)
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(theme.ink)
            .child(self.says.clone())
            .when(!self.keys.is_empty(), |el| {
                el.child(div().text_color(theme.soft).child(self.keys.clone()))
            });
        // Under the pointer, clear of the sign it is about and those beside it.
        div()
            .pt(px(18.))
            .when(part < 1., |el| el.opacity(part))
            .child(says)
    }
}

pub(super) fn tip(
    says: impl Into<SharedString>,
    keys: String,
    theme: Theme,
) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let says = says.into();
    let keys = SharedString::from(keys);
    move |_, cx| {
        let (says, keys) = (says.clone(), keys.clone());
        cx.new(|_| Tip {
            says,
            keys,
            theme,
            part: Moving::at(0.),
        })
        .into()
    }
}

/// The same with the shortcut there is for it then.
pub(super) fn tip_for(
    says: &'static str,
    action: impl Action,
    theme: Theme,
) -> impl Fn(&mut Window, &mut App) -> AnyView {
    move |window, cx| {
        let keys = shortcuts::hint(&action, cx);
        tip(says, keys, theme)(window, cx)
    }
}

/// How strong the row is while another window is in front, as in every program
/// on Windows.
const BEHIND: f32 = 0.65;
/// Below this there is no room for the gear on Windows.
const SMALL: f32 = 470.;
/// What Windows has under the pointer on the button that closes.
const CLOSES: u32 = 0xc42b1c;

/// The room a sign takes in the row at the top.
pub(super) fn in_row(el: gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div> {
    if !cfg!(windows) {
        return el;
    }
    el.h(px(PRESS_HERE))
        .min_w(px(34.))
        .px(px(7.))
        .justify_center()
}

/// Where nothing else is, the row is the window's title bar to Windows. It then
/// moves the window, fills the screen, and has the window's own menu.
fn ground() -> impl IntoElement {
    let el = div().absolute().top_0().left_0().size_full();
    el.window_control_area(WindowControlArea::Drag)
}

/// The three buttons of the window. Windows presses them itself, and shows the
/// ways to arrange windows over the middle one. Over the full screen it does
/// neither, so there they are ours.
fn buttons(
    theme: Theme,
    color: Hsla,
    window: &Window,
    cx: &mut Context<Workspace>,
) -> impl IntoElement + use<> {
    let full = window.is_fullscreen();
    let large = full || window.is_maximized();
    let (size, says) = if large {
        (&icons::RESTORE, "Restore")
    } else {
        (&icons::MAXIMIZE, "Maximize")
    };
    let button = |id: &'static str, says: &'static str, area, sign: &icons::Icon| {
        let closes = area == WindowControlArea::Close;
        let (under, over) = if closes {
            (gpui::rgb(CLOSES).into(), gpui::white())
        } else {
            (theme.hover, color)
        };
        div()
            .id(id)
            .group(id)
            .role(Role::Button)
            .aria_label(says)
            .occlude()
            .window_control_area(area)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(BUTTON))
            .h_full()
            .hover(move |el| el.bg(under))
            .child(icon(sign, color).group_hover(id, move |el| el.text_color(over)))
    };
    let pressed = |el: gpui::Stateful<gpui::Div>, action: fn() -> Box<dyn Action>| {
        el.when(full, |el| {
            el.on_click(cx.listener(move |_, _, window, cx| {
                window.dispatch_action(action(), cx);
            }))
        })
    };
    let minimize = button(
        "minimize",
        "Minimize",
        WindowControlArea::Min,
        &icons::MINIMIZE,
    );
    let maximize = button("maximize", says, WindowControlArea::Max, size);
    let close = button("close", "Close", WindowControlArea::Close, &icons::CLOSE);
    div()
        .flex()
        .flex_none()
        .h_full()
        .child(pressed(minimize, || Box::new(keys::Minimize)))
        .child(pressed(maximize, || Box::new(keys::EnterFullScreen)))
        .child(pressed(close, || Box::new(keys::CloseWindow)))
}

/// A sign or a word that can be pressed, with room around it for a finger. It
/// doesn't take the keyboard, and doesn't move the window.
pub(super) fn press(
    id: &'static str,
    label: &'static str,
    theme: Theme,
) -> gpui::Stateful<gpui::Div> {
    let el = div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .flex()
        .flex_none()
        .items_center()
        .h(px(PRESS))
        .px(px(6.))
        .rounded(px(6.))
        .cursor_pointer()
        .child(glow(theme.hover, 6., RING))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        });
    focus_ring(el, theme)
}
