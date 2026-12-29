//! The bar across the top of the window, the ribbon that hangs from it, and
//! Focus, which leaves only the page.

use super::*;
use crate::editor::{Page, tighten};
use crate::icons::{self, RIBBON_HEIGHT, RIBBON_WIDTH, icon};
use gpui::{
    AnyView, Bounds, Font, Hsla, MouseButton, MouseDownEvent, Pixels, TextAlign, TextRun, canvas,
    point,
};

pub(super) const HEIGHT: f32 = 50.;
/// Clear of the window's own buttons.
const LEFT: f32 = if cfg!(target_os = "macos") { 93. } else { 23. };
const RIGHT: f32 = 18.5;
/// From the edge of the list to the ribbon.
const RIBBON_LEFT: f32 = 12.;
/// How much of the ribbon shows on a note without a bookmark.
const TAIL: f32 = 16.;
/// The most of the margin it takes, so that it never crowds the title.
const MOST_OF_MARGIN: f32 = 0.4;
/// Around the ribbon, where a press still reaches it.
const REACH: f32 = 4.;
const REACH_UNDER_TAIL: f32 = 12.;
/// How long the ribbon takes to drop or to go back up.
const DROP: Duration = Duration::from_millis(120);

impl Workspace {
    pub(super) fn title_bar(
        &self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let text = Typography::get(cx).text;
        let settings = self.screen.is_some();
        let open = self.folder.is_some() && !settings;
        let bar_shown = self.state.format_bar;
        div()
            .id("title-bar")
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(HEIGHT))
            .pl(px(LEFT - 8.))
            .pr(px(RIGHT - 8.))
            .border_b_1()
            .border_color(theme.line)
            .font(text.clone())
            .text_size(px(16.))
            .line_height(px(24.))
            .on_mouse_down(MouseButton::Left, |event: &MouseDownEvent, window, _| {
                // The page keeps the keyboard.
                window.prevent_default();
                if event.click_count == 2 {
                    window.titlebar_double_click();
                } else {
                    window.start_window_move();
                }
            })
            .when(!self.quiet || settings, |el| {
                el.child(wordmark(text, theme.heading))
            })
            .child(div().when(open && !self.quiet, |el| {
                let says = if self.list_shown() {
                    "Hide the notes"
                } else {
                    "Show the notes"
                };
                el.child(
                    press("sidebar-button", says, theme)
                        .tooltip(tip(says, keys::shown("\\"), theme))
                        .child(icon(&icons::SIDEBAR, theme.ink))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_sidebar(&ToggleSidebar, window, cx);
                        })),
                )
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .when(settings, |el| {
                        el.child(
                            press("done", "Done", theme)
                                // Readable whatever font the writer tries.
                                .font_family(Settings::default().font_family)
                                .child("Done")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_settings(&CloseSettings, window, cx);
                                })),
                        )
                    })
                    .when(!self.quiet && !settings, |el| {
                        el.child(
                            press("settings-button", "Settings", theme)
                                .tooltip(tip("Settings", keys::shown(","), theme))
                                .child(icon(&icons::SETTINGS, theme.ink))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_settings(&OpenSettings, window, cx);
                                })),
                        )
                    })
                    .when(open && !self.quiet, |el| {
                        el.child(
                            press("format-button", "Formatting", theme)
                                .tooltip(tip("Formatting", String::new(), theme))
                                .aria_toggled(bar_shown.into())
                                .child("Aa")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_format_bar(&ToggleFormatBar, window, cx);
                                })),
                        )
                    })
                    .when(open, |el| {
                        let button = if self.quiet {
                            press("focus-button", "Exit Focus", theme)
                                .tooltip(tip("Exit Focus", "Esc".into(), theme))
                                .child(icon(&icons::LEAVE, theme.ink))
                        } else {
                            press("focus-button", "Focus", theme).child("Focus")
                        };
                        el.child(button.on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_focus(&ToggleFocus, window, cx);
                        })))
                    }),
            )
    }

    /// Hangs beside the page while a note is on it, close to the list. Without a
    /// bookmark only its tail shows, so there is always something to press.
    pub(super) fn ribbon(
        &self,
        width: Pixels,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let note = self.note.as_ref().filter(|_| !self.quiet)?;
        let marked = self.state.bookmarks.contains(&note.path);
        let page = Page::new(
            &Typography::get(cx),
            gpui::size(width, window.viewport_size().height),
            false,
            window,
        );
        let margin = (width - page.width) / 2.;
        let scale = (margin / px(RIBBON_WIDTH) * MOST_OF_MARGIN).min(1.);
        let (wide, high) = (RIBBON_WIDTH * scale, RIBBON_HEIGHT * scale);
        let left = px(RIBBON_LEFT * scale);
        let (from, to) = if marked {
            (TAIL * scale, high)
        } else {
            (high, TAIL * scale)
        };
        // How far a drop has come, while there is one.
        let drop = self
            .ribbon_moved
            .map(|start| cx.background_executor().now().duration_since(start))
            .filter(|gone| *gone < DROP)
            .map(|gone| gone.as_secs_f32() / DROP.as_secs_f32());
        if drop.is_some() {
            window.request_animation_frame();
        }
        let shown = drop.map_or(to, |t| from + (to - from) * (1. - (1. - t) * (1. - t)));
        let faint = !marked && drop.is_none();
        let el = div()
            .id("ribbon")
            .group("ribbon")
            .role(Role::Button)
            .aria_label("Bookmark")
            .aria_toggled(marked.into())
            .tab_index(0)
            .occlude()
            .tooltip(tip("Bookmark", keys::shown("D"), theme))
            .absolute()
            // The ring's width is always there.
            .top(px(-RING))
            .left(left - px(REACH + RING))
            .px(px(REACH))
            .pb(px(if marked { REACH } else { REACH_UNDER_TAIL }))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(|this, _, window, cx| {
                this.toggle_bookmark(&ToggleBookmark, window, cx);
            }))
            .child(
                div().h(px(shown)).overflow_hidden().child(
                    icon(&icons::RIBBON, theme.ribbon)
                        .w(px(wide))
                        .h(px(high))
                        .mt(px(shown - high))
                        .when(faint, |el| {
                            el.opacity(0.5).group_hover("ribbon", |el| el.opacity(1.))
                        }),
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
        let Some(note) = &self.note else { return };
        let path = note.path.clone();
        if !self.unmark(&path) {
            self.state.bookmarks.push(path);
        }
        self.ribbon_moved =
            (!crate::contrast::is_motion_reduced()).then(|| cx.background_executor().now());
        self.relist();
        self.remember();
        cx.notify();
    }

    /// Takes a note's bookmark away. Whether it had one.
    pub(super) fn unmark(&mut self, path: &Path) -> bool {
        let before = self.state.bookmarks.len();
        self.state.bookmarks.retain(|marked| marked != path);
        self.state.bookmarks.len() < before
    }

    pub(super) fn toggle_focus(
        &mut self,
        _: &ToggleFocus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_quiet(!self.quiet, cx);
        self.menu = None;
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
        if let Some(note) = &self.note {
            note.editor
                .update(cx, |editor, cx| editor.set_quiet(quiet, cx));
        }
        cx.notify();
    }

    pub(super) fn toggle_sidebar(
        &mut self,
        _: &ToggleSidebar,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.search.take().is_some() {
            self.relist();
        }
        if self.quiet {
            self.bring_list(cx);
        } else if self.narrow {
            self.list_over = !self.list_over;
        } else {
            self.state.sidebar_hidden = !self.state.sidebar_hidden;
        }
        self.menu = None;
        self.remember();
        cx.notify();
    }
}

/// The name, in the middle of the window, its letters a little closer.
fn wordmark(font: Font, color: Hsla) -> impl IntoElement {
    const SIZE: f32 = 19.;
    let shape = move |_: Bounds<Pixels>, window: &mut Window, _: &mut App| {
        let run = TextRun {
            len: "notanib".len(),
            font,
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let text = window.text_system();
        let mut line = text.shape_line("notanib".into(), px(SIZE), &[run], None);
        tighten(&mut line, px(SIZE * 0.03));
        line
    };
    canvas(shape, |bounds, line, window, cx| {
        let height = px(28.);
        let left = bounds.center().x - line.width() / 2.;
        let origin = point(left, bounds.center().y - height / 2.);
        let drawn = line.paint(origin, height, TextAlign::Left, None, window, cx);
        if let Err(error) = drawn {
            log::error!("couldn't draw the name: {error}");
        }
    })
    .absolute()
    .inset_0()
}

/// What a sign means, for a pointer that rests on it.
struct Tip {
    says: &'static str,
    keys: SharedString,
    theme: Theme,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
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
            .font_family(".SystemUIFont")
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(theme.ink)
            .child(self.says)
            .when(!self.keys.is_empty(), |el| {
                el.child(div().text_color(theme.soft).child(self.keys.clone()))
            });
        // Under the pointer, clear of the sign it is about and those beside it.
        div().pt(px(18.)).child(says)
    }
}

pub(super) fn tip(
    says: &'static str,
    keys: String,
    theme: Theme,
) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let keys = SharedString::from(keys);
    move |_, cx| {
        let keys = keys.clone();
        cx.new(|_| Tip { says, keys, theme }).into()
    }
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
        .h(px(30.))
        .px(px(6.))
        .rounded(px(6.))
        .cursor_pointer()
        .hover(|el| el.bg(theme.hover))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        });
    focus_ring(el, theme)
}
