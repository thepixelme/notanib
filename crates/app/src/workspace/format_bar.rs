//! A quiet line under the page that says what the words are and changes it, and
//! the strip that asks where a link goes.

use super::*;
use crate::editor::Styles;
use notanib_core::format::{Block, is_address};
use notanib_core::markdown::Kind;
use notanib_core::table::TableEdit;

/// Narrower than this, the line has only what is used most. The menu has all.
const ROOM_FOR_ALL: f32 = 740.;
/// And with this much it has what can be put into a note too.
const ROOM_FOR_MORE: f32 = 910.;
const BAR_HEIGHT: f32 = 36.;

/// Asks where a link goes, above the note.
pub(super) struct LinkBar {
    field: Entity<Editor>,
    /// There was a link already.
    old: bool,
    _edits: Subscription,
}

/// What the strip shows.
#[derive(Clone)]
pub(super) struct LinkLine {
    field: Entity<Editor>,
    old: bool,
    /// What it goes to, as typed, if that can be opened.
    opens: Option<String>,
}

#[derive(Clone, Copy)]
enum Does {
    Block(Block),
    Kind(Kind),
    Line,
    Table,
    Picture,
    Edit(TableEdit),
}

/// In a table there are no headings or lists, but there are rows and columns.
const IN_TABLE: [(&str, &str, Does, bool); 4] = [
    (
        "Add row",
        "Add a row below",
        Does::Edit(TableEdit::RowBelow),
        true,
    ),
    (
        "Add column",
        "Add a column after",
        Does::Edit(TableEdit::ColumnAfter),
        true,
    ),
    (
        "Delete row",
        "Delete row",
        Does::Edit(TableEdit::DeleteRow),
        false,
    ),
    (
        "Delete column",
        "Delete column",
        Does::Edit(TableEdit::DeleteColumn),
        false,
    ),
];

/// Things that are put into a note.
const MORE: [(&str, &str, Does, bool); 3] = [
    ("Line", "Insert a line", Does::Line, false),
    ("Table", "Insert a table", Does::Table, false),
    ("Picture", "Insert a picture", Does::Picture, false),
];

/// The button's name, what a screen reader calls it, what it does, and whether
/// a narrow window has it.
const BUTTONS: [&[(&str, &str, Does, bool)]; 3] = [
    &[
        ("Text", "Text", Does::Block(Block::Text), false),
        ("Title", "Title", Does::Block(Block::Heading(1)), false),
        ("Heading", "Heading", Does::Block(Block::Heading(2)), true),
        (
            "Subheading",
            "Subheading",
            Does::Block(Block::Heading(3)),
            false,
        ),
    ],
    &[
        ("B", "Bold", Does::Kind(Kind::Strong), true),
        ("I", "Italic", Does::Kind(Kind::Emphasis), true),
        ("S", "Strikethrough", Does::Kind(Kind::Strike), false),
        ("Link", "Link", Does::Kind(Kind::Link), true),
    ],
    &[
        ("List", "Bulleted list", Does::Block(Block::Bullets), true),
        (
            "Numbers",
            "Numbered list",
            Does::Block(Block::Numbers),
            false,
        ),
        ("Tasks", "Task list", Does::Block(Block::Tasks), true),
        ("Quote", "Quote", Does::Block(Block::Quote), false),
        ("Code", "Code", Does::Block(Block::Code), false),
    ],
];

impl Styles {
    fn has(&self, does: Does) -> bool {
        match does {
            Does::Kind(kind) => self.kinds.contains(&kind),
            Does::Block(Block::Quote) => self.quote,
            Does::Block(Block::Text) => self.block == Block::Text && !self.quote,
            Does::Block(block) => self.block == block,
            _ => false,
        }
    }
}

impl Workspace {
    pub(super) fn toggle_source(
        &mut self,
        _: &ToggleSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_source(!self.state.source, window, cx);
    }

    fn show_source(&mut self, source: bool, _: &mut Window, cx: &mut Context<Self>) {
        if self.state.source == source {
            return;
        }
        self.state.source = source;
        self.fade_in(cx);
        if let Some(note) = &self.note {
            note.editor
                .update(cx, |editor, cx| editor.set_formatted(!source, cx));
        }
        self.remember();
        cx.set_menus(keys::menus(&self.themes, &self.state));
        cx.notify();
    }

    pub(super) fn toggle_format_bar(
        &mut self,
        _: &ToggleFormatBar,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.format_bar = !self.state.format_bar;
        self.remember();
        cx.set_menus(keys::menus(&self.themes, &self.state));
        cx.notify();
    }

    /// Works on the note wherever the keyboard is, and leaves it there.
    fn format(&mut self, does: Does, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = &self.note else { return };
        match does {
            Does::Kind(Kind::Link) => self.edit_link(&EditLink, window, cx),
            Does::Kind(kind) => note.editor.update(cx, |editor, cx| editor.format(kind, cx)),
            Does::Block(block) => note
                .editor
                .update(cx, |editor, cx| editor.set_block(block, cx)),
            Does::Line => note.editor.update(cx, |editor, cx| editor.insert_line(cx)),
            Does::Table => note.editor.update(cx, |editor, cx| editor.insert_table(cx)),
            Does::Picture => self.insert_picture(&InsertPicture, window, cx),
            Does::Edit(edit) => note
                .editor
                .update(cx, |editor, cx| editor.edit_table(edit, cx)),
        }
        cx.notify();
    }

    pub(super) fn format_bar(
        &self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let note = self.note.as_ref()?;
        let (part, tools) = (self.now.foot, self.now.bar);
        if part <= 0. {
            return None;
        }
        let styles = note.editor.read(cx).styles();
        let list = if self.folder.is_some() && self.list_shown() {
            SIDEBAR_WIDTH
        } else {
            0.
        };
        let room = window.viewport_size().width - px(list);
        let (all, more) = (room >= px(ROOM_FOR_ALL), room >= px(ROOM_FOR_MORE));
        let this = cx.weak_entity();
        let in_table = styles.table;
        let groups = swap("tools", in_table, motion::HOVER, move |in_table| {
            let groups: Vec<&[_]> = if *in_table {
                vec![BUTTONS[1], &IN_TABLE]
            } else if more {
                BUTTONS.into_iter().chain([&MORE[..]]).collect()
            } else {
                BUTTONS.to_vec()
            };
            let groups = groups.into_iter().enumerate().map(|(ix, group)| {
                let shown = group.iter().filter(|(.., often)| all || *often);
                div()
                    .flex()
                    .flex_none()
                    .when(ix > 0, |el| el.ml(px(if all { 12. } else { 4. })))
                    .children(shown.map(|(name, label, does, _)| {
                        let (on, this) = (styles.has(*does), this.clone());
                        tool(name, label, on, theme)
                            .when(*name == "B", |el| el.font_weight(FontWeight::BOLD))
                            .when(*name == "I", |el| el.italic())
                            .when(*name == "S", |el| el.line_through())
                            .on_click(move |_, window, cx| {
                                this.update(cx, |this, cx| this.format(*does, window, cx))
                                    .ok();
                            })
                    }))
            });
            div().flex().children(groups).into_any_element()
        });
        let source = self.state.source;
        // It says what a press does, for "Markdown" alone was taken to mean that
        // Markdown was off.
        let name = swap("symbols-name", source, motion::HOVER, move |on| {
            let (name, color) = if *on {
                ("Hide symbols", theme.accent)
            } else {
                ("Show symbols", theme.soft)
            };
            div().text_color(color).child(name).into_any_element()
        });
        let view = plain_tool("symbols", "Markdown symbols", source, theme)
            .child(name)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.show_source(!source, window, cx);
            }));
        // Without the tools there is room to say it in full.
        let said = (1. - tools * 2.).clamp(0., 1.).min(self.now.marks);
        let why = (said > 0.).then(|| {
            div()
                .absolute()
                .right_full()
                .mr(px(8.))
                .whitespace_nowrap()
                .text_size(px(12.))
                .text_color(theme.soft)
                .opacity(said)
                .child("Showing Markdown symbols")
        });
        let view = div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .children(why)
            .child(view);
        let bar = div()
            .id("format-bar")
            .role(Role::Toolbar)
            .aria_label("Formatting")
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .h(px(BAR_HEIGHT))
            .px(px(14.))
            .overflow_hidden()
            .child(
                div()
                    .flex_none()
                    .opacity(tools)
                    .when(tools > 0., |el| el.child(groups)),
            )
            .child(view);
        // It rises from the window's foot, and the page makes room as it does.
        Some(
            div()
                .flex_none()
                .h(window.pixel_snap(px(BAR_HEIGHT * part)))
                .overflow_hidden()
                .when(part < 1., |el| el.opacity(part))
                .child(bar)
                .into_any_element(),
        )
    }

    // Links.

    pub(super) fn edit_link(&mut self, _: &EditLink, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = &self.note else { return };
        let address = note.editor.read(cx).link_address();
        let field = cx.new(|cx| {
            let mut field = Editor::field(&address, window, cx);
            field.set_placeholder("Web address");
            field.set_label("Where the link goes");
            field
        });
        let edits = cx.subscribe(&field, |_, _, _, cx| cx.notify());
        window.focus(&field.focus_handle(cx), cx);
        self.link_bar = Some(LinkBar {
            field,
            old: !address.is_empty(),
            _edits: edits,
        });
        cx.notify();
    }

    pub(super) fn confirm_link(
        &mut self,
        _: &ConfirmLink,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(bar) = &self.link_bar {
            let address = bar.field.read(cx).text().to_string();
            self.set_link(&address, window, cx);
        }
    }

    fn set_link(&mut self, address: &str, window: &mut Window, cx: &mut Context<Self>) {
        let address = whole_address(address);
        if let Some(note) = &self.note {
            note.editor
                .update(cx, |editor, cx| editor.set_link(&address, cx));
        }
        self.close_link_bar(window, cx);
    }

    pub(super) fn close_link_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.link_bar.take().is_some() {
            self.focus_note(window, cx);
            cx.notify();
        }
    }

    pub(super) fn link_line(&self, cx: &App) -> Option<LinkLine> {
        let bar = self.link_bar.as_ref()?;
        self.note.as_ref()?;
        let address = bar.field.read(cx).text().to_string();
        Some(LinkLine {
            field: bar.field.clone(),
            old: bar.old,
            opens: Some(address).filter(|address| is_address(address)),
        })
    }

    pub(super) fn link_bar(
        &self,
        (line, part, live): (LinkLine, f32, bool),
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let LinkLine { field, old, opens } = line;
        let can_open = opens.is_some();
        // Its place is kept while what is typed can't be opened.
        let open = old.then(|| {
            let open =
                button("open-link", "Open", theme).on_click(cx.listener(move |_, _, _, cx| {
                    if let Some(address) = &opens {
                        cx.open_url(address);
                    }
                }));
            let open = div().child(unless(can_open, open));
            turned("can-open", can_open, motion::HOVER, open, |el, part| {
                el.opacity(part).when(part <= 0., |el| el.invisible())
            })
        });
        let el = div()
            .id("link-bar")
            .when(live, |el| el.key_context("LinkBar"))
            .role(Role::Group)
            .aria_label("Link")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .h(px(BAR))
            .pl(px(self.bar_margin()))
            .pr(px(14.))
            .bg(theme.notice)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(20.))
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .child(field),
            )
            .children(open)
            .when(old, |el| {
                el.child(
                    button("remove-link", "Remove", theme)
                        .on_click(cx.listener(|this, _, window, cx| this.set_link("", window, cx))),
                )
            })
            .child(button("link-done", "Done", theme).on_click(
                cx.listener(|this, _, window, cx| this.confirm_link(&ConfirmLink, window, cx)),
            ));
        bar_in("link", part, live, el)
    }
}

/// What people type for an address is often only its name.
fn whole_address(text: &str) -> String {
    let text = text.trim();
    let name = text.split(['/', '?', '#']).next().unwrap_or_default();
    let site = !text.contains([':', ' ', '\\'])
        && !name.contains('@')
        && name.split('.').count() > 1
        && name.split('.').all(|part| !part.is_empty())
        // A note beside this one isn't a site.
        && !name.to_lowercase().ends_with(".md");
    if site {
        format!("https://{text}")
    } else if name.contains('@') && !text.contains([':', ' ', '/']) {
        format!("mailto:{text}")
    } else {
        text.to_owned()
    }
}

/// A word that can be pressed. It doesn't take the keyboard from the note.
fn tool(
    name: &'static str,
    label: &'static str,
    on: bool,
    theme: Theme,
) -> gpui::Stateful<gpui::Div> {
    plain_tool(name, label, on, theme).child(turned(
        "name",
        on,
        motion::HOVER,
        div().child(name),
        move |el, part| el.text_color(blend(theme.soft, theme.ink, part)),
    ))
}

/// A tool that has yet to say what it is.
fn plain_tool(
    id: &'static str,
    label: &'static str,
    on: bool,
    theme: Theme,
) -> gpui::Stateful<gpui::Div> {
    let ground = div()
        .absolute()
        .inset(px(-RING))
        .rounded(px(6.))
        .bg(theme.row);
    let el = div()
        .id(id)
        .relative()
        .role(Role::Button)
        .aria_label(label)
        .aria_toggled(on.into())
        .flex_none()
        .tab_index(0)
        .min_w(px(26.))
        .text_center()
        .px(px(6.))
        .py(px(1.))
        .rounded(px(6.))
        .text_size(px(12.))
        .cursor_pointer()
        .child(glow(theme.hover, 6., RING))
        .child(turned("on", on, motion::HOVER, ground, |el, part| {
            el.opacity(part)
        }))
        .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
            window.prevent_default();
        });
    focus_ring(el, theme)
}

#[cfg(test)]
mod tests {
    use super::whole_address;

    #[test]
    fn completes_an_address() {
        for (typed, meant) in [
            ("example.com", "https://example.com"),
            (" example.com/a?b=c:d ", "example.com/a?b=c:d"),
            ("example.com/a", "https://example.com/a"),
            ("https://example.com", "https://example.com"),
            ("ann@example.com", "mailto:ann@example.com"),
            ("other note.md", "other note.md"),
            ("note.md", "note.md"),
            ("../a/b", "../a/b"),
            ("#part", "#part"),
            ("", ""),
        ] {
            assert_eq!(whole_address(typed), meant, "{typed:?}");
        }
    }
}
