//! A quiet line under the page that says what the words are and changes it, and
//! the strip that asks where a link goes.

use super::sidebar::{menu_shadow, pressed, stepped};
use super::title_bar::{tip, tip_for};
use super::*;
use crate::editor::Styles;
use crate::icons::{self, icon};
use notanib_core::format::{Block, is_address};
use notanib_core::markdown::{Align, Kind};
use notanib_core::table::TableEdit;

pub(super) const BAR_HEIGHT: f32 = 36.;
const BAR_MARGIN: f32 = 14.;
/// Between two groups of tools.
const APART: f32 = 12.;
const TOOL_SIZE: f32 = 12.;
const NARROWEST: f32 = 26.;
/// Inside a tool on each side, its ring's width with it.
const TOOL_MARGIN: f32 = 6. + RING;
/// Between the word More and its sign, and the sign.
const MORE_SIGN: f32 = 5. + 9.;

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

/// The button's name, what a screen reader and the menu call it, what it does,
/// and its place among those that go into the menu as the window gets narrower.
/// The last goes first.
type Tool = (&'static str, &'static str, Does, u8);

const WORDS: &[Tool] = &[
    ("B", "Bold", Does::Kind(Kind::Strong), 0),
    ("I", "Italic", Does::Kind(Kind::Emphasis), 1),
    ("S", "Strikethrough", Does::Kind(Kind::Strike), 10),
    ("Link", "Link", Does::Kind(Kind::Link), 3),
];

const TOOLS: &[&[Tool]] = &[
    &[
        ("Text", "Text", Does::Block(Block::Text), 6),
        ("Title", "Title", Does::Block(Block::Heading(1)), 7),
        ("Heading", "Heading", Does::Block(Block::Heading(2)), 2),
        (
            "Subheading",
            "Subheading",
            Does::Block(Block::Heading(3)),
            8,
        ),
    ],
    WORDS,
    &[
        ("List", "Bulleted list", Does::Block(Block::Bullets), 4),
        ("Numbers", "Numbered list", Does::Block(Block::Numbers), 9),
        ("Tasks", "Task list", Does::Block(Block::Tasks), 5),
        ("Quote", "Quote", Does::Block(Block::Quote), 11),
        ("Code", "Code", Does::Block(Block::Code), 12),
    ],
    // Things that are put into a note.
    &[
        ("Line", "Insert a line", Does::Line, 13),
        ("Table", "Insert a table", Does::Table, 14),
        ("Picture", "Insert a picture", Does::Picture, 15),
    ],
];

/// In a table there are no headings or lists, but there are rows and columns.
const TABLE_TOOLS: &[&[Tool]] = &[
    WORDS,
    &[
        (
            "Add row",
            "Add a row below",
            Does::Edit(TableEdit::RowBelow),
            4,
        ),
        (
            "Add column",
            "Add a column after",
            Does::Edit(TableEdit::ColumnAfter),
            5,
        ),
        (
            "Delete row",
            "Delete row",
            Does::Edit(TableEdit::DeleteRow),
            6,
        ),
        (
            "Delete column",
            "Delete column",
            Does::Edit(TableEdit::DeleteColumn),
            7,
        ),
    ],
];

fn tools(in_table: bool) -> &'static [&'static [Tool]] {
    if in_table { TABLE_TOOLS } else { TOOLS }
}

/// How wide each tool is.
pub(super) type Widths = HashMap<&'static str, f32>;

/// What the bar has room for: every tool whose place is before this one.
#[derive(Clone, Copy, PartialEq)]
struct Fit {
    places: u8,
    /// Where the button for the rest starts.
    more: f32,
}

impl Fit {
    const ALL: u8 = u8::MAX;

    fn new(in_table: bool, room: f32, widths: &Widths) -> Self {
        let room = room - 2. * BAR_MARGIN - APART - widths["Markdown"];
        let more = widths["More"] + MORE_SIGN;
        let end = |places: u8| {
            let mut end = 0.;
            for (ix, group) in tools(in_table).iter().enumerate() {
                let shown = group.iter().filter(|(.., place)| *place < places);
                let wide: f32 = shown.map(|(name, ..)| widths[name]).sum();
                end += if ix > 0 && wide > 0. { APART } else { 0. } + wide;
            }
            end
        };
        if end(Self::ALL) <= room {
            return Self {
                places: Self::ALL,
                more: end(Self::ALL),
            };
        }
        let places = (0..16)
            .rev()
            .find(|places| end(*places) + APART + more <= room)
            .unwrap_or(0);
        Self {
            places,
            more: end(places) + APART,
        }
    }

    fn has(self, tool: &Tool) -> bool {
        tool.3 < self.places
    }
}

/// The menu of tools there is no room for.
#[derive(Clone)]
pub(super) struct ToolsNow {
    /// The tools, and whether the words have them.
    tools: Vec<(usize, &'static Tool, bool)>,
    at: Option<usize>,
    left: f32,
    /// How wide the bar is.
    room: f32,
}

impl Does {
    /// The same as a command, which is what has the shortcut.
    fn action(self) -> Box<dyn Action> {
        use crate::editor as it;
        match self {
            Self::Kind(kind) => match kind {
                Kind::Strong => Box::new(it::Bold),
                Kind::Emphasis => Box::new(it::Italic),
                Kind::Strike => Box::new(it::Strikethrough),
                Kind::Link => Box::new(EditLink),
                _ => Box::new(gpui::NoAction),
            },
            Self::Block(block) => match block {
                Block::Text => Box::new(it::PlainText),
                Block::Heading(1) => Box::new(it::Heading1),
                Block::Heading(2) => Box::new(it::Heading2),
                Block::Heading(3) => Box::new(it::Heading3),
                Block::Bullets => Box::new(it::BulletedList),
                Block::Numbers => Box::new(it::NumberedList),
                Block::Tasks => Box::new(it::TaskList),
                Block::Quote => Box::new(it::Quote),
                Block::Code => Box::new(it::CodeBlock),
                _ => Box::new(gpui::NoAction),
            },
            Self::Line => Box::new(it::InsertLine),
            Self::Table => Box::new(it::InsertTable),
            Self::Picture => Box::new(InsertPicture),
            Self::Edit(edit) => match edit {
                TableEdit::RowAbove => Box::new(it::RowAbove),
                TableEdit::RowBelow => Box::new(it::RowBelow),
                TableEdit::ColumnBefore => Box::new(it::ColumnBefore),
                TableEdit::ColumnAfter => Box::new(it::ColumnAfter),
                TableEdit::Align(Align::Left) => Box::new(it::AlignLeft),
                TableEdit::Align(Align::Center) => Box::new(it::AlignCenter),
                TableEdit::Align(Align::Right) => Box::new(it::AlignRight),
                TableEdit::DeleteRow => Box::new(it::DeleteRow),
                TableEdit::DeleteColumn => Box::new(it::DeleteColumn),
                TableEdit::DeleteTable => Box::new(it::DeleteTable),
            },
        }
    }
}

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
        self.show_source(!self.state.is_markdown(), window, cx);
    }

    fn show_source(&mut self, source: bool, _: &mut Window, cx: &mut Context<Self>) {
        if self.state.is_markdown() == source {
            return;
        }
        self.state.source = source;
        self.state.open.set_markdown(source);
        // The other page has its own.
        let open = &self.state.open;
        self.fade_in(open.is_two().then(|| open.at()), cx);
        if let Some(note) = &self.note {
            note.editor
                .update(cx, |editor, cx| editor.set_formatted(!source, cx));
        }
        self.remember();
        self.set_menus(cx);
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
        self.set_menus(cx);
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

    /// In Focus it comes for words that are selected, and goes with them.
    pub(super) fn bar_wanted(&self, cx: &App) -> bool {
        // Nothing is written in an earlier version.
        if self.versions.is_some() {
            return false;
        }
        let selected = || {
            let note = self.note.as_ref();
            note.is_some_and(|note| note.editor.read(cx).styles().selected)
        };
        if self.quiet {
            selected()
        } else {
            self.state.format_bar
        }
    }

    fn fit(&self, window: &Window, cx: &App) -> Option<(Styles, Fit)> {
        let styles = self.note.as_ref()?.editor.read(cx).styles();
        let fit = Fit::new(styles.table, self.bar_room(window), &self.widths(window));
        Some((styles, fit))
    }

    /// The names don't change, so they are measured once.
    fn widths(&self, window: &Window) -> Rc<Widths> {
        let measure = || {
            let names = [TOOLS, TABLE_TOOLS].into_iter().flatten().copied();
            let names = names.flatten().map(|(name, ..)| *name);
            let names = names.chain(["More", "Markdown"]);
            Rc::new(names.map(|name| (name, tool_width(name, window))).collect())
        };
        Rc::clone(self.tool_widths.get_or_init(measure))
    }

    fn bar_room(&self, window: &Window) -> f32 {
        // A list that lies over the page lies over the bar too.
        let beside = !self.narrow && self.folder.is_some() && self.list_shown();
        f32::from(window.viewport_size().width) - if beside { self.width } else { 0. }
    }

    /// The tools the bar has no room for, with the group each is in.
    fn tools_left(&self, window: &Window, cx: &App) -> Vec<(usize, &'static Tool, bool)> {
        let Some((styles, fit)) = self.fit(window, cx) else {
            return Vec::new();
        };
        let groups = tools(styles.table).iter().enumerate();
        groups
            .flat_map(|(ix, group)| group.iter().map(move |tool| (ix, tool)))
            .filter(|(_, tool)| !fit.has(tool))
            .map(|(ix, tool)| (ix, tool, styles.has(tool.2)))
            .collect()
    }

    fn open_tools(&mut self, by_key: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_renaming(window, cx);
        self.tools = Some(by_key.then_some(0));
        self.tools_scroll = ScrollHandle::new();
        window.focus(&self.menu_focus.clone(), cx);
        cx.notify();
    }

    pub(super) fn step_tools(&mut self, by: isize, window: &Window, cx: &mut Context<Self>) {
        let Some(at) = self.tools else { return };
        let tools = self.tools_left(window, cx);
        let at = stepped(at, by, tools.len());
        self.tools = Some(Some(at));
        // In a low window the menu scrolls. The lines between the groups are
        // items of it too.
        let lines = tools.iter().take(at + 1).map(|(group, ..)| group);
        let lines = lines
            .collect::<Vec<_>>()
            .windows(2)
            .filter(|two| two[0] != two[1])
            .count();
        self.tools_scroll.scroll_to_item(at + lines);
        cx.notify();
    }

    pub(super) fn choose_tool(
        &mut self,
        at: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tool = at.and_then(|at| self.tools_left(window, cx).get(at).copied());
        self.close_menu(window, cx);
        if let Some((_, tool, _)) = tool {
            self.format(tool.2, window, cx);
        }
    }

    /// The bar, and over it the menu of what it has no room for.
    pub(super) fn format_bar(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(AnyElement, Option<AnyElement>)> {
        let (styles, fit) = self.fit(window, cx)?;
        let live = self.bar_wanted(cx);
        let tools_left = self.tools_left(window, cx);
        if self.tools.is_some() && (!live || tools_left.is_empty()) {
            self.close_menu(window, cx);
        }
        let menu = self.tools.map(|at| ToolsNow {
            tools: tools_left.clone(),
            at,
            left: BAR_MARGIN + fit.more,
            room: self.bar_room(window),
        });
        let menu = self.tool_menus.follow(menu, motion::MENU, window, cx);
        let menu = menu.map(|seen| self.tools_menu(seen, theme, window, cx));
        let part = self.now.bar;
        let foot = self.now.foot;
        if foot <= 0. {
            return None;
        }
        let bar = (part > 0.).then(|| {
            let some_on = tools_left.iter().any(|(.., on)| *on);
            let bar = self.tools_bar(styles, fit, some_on, theme, window, cx);
            unless(live, bar.when(part < 1., |el| el.opacity(part)))
        });
        // It rises from the window's foot, and the page makes room as it does.
        let el = div()
            .flex_none()
            .h(window.pixel_snap(px(BAR_HEIGHT * foot)))
            .overflow_hidden()
            // The page keeps the keyboard.
            .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                window.prevent_default();
            })
            .children(bar)
            .into_any_element();
        Some((el, menu))
    }

    fn tools_bar(
        &self,
        styles: Styles,
        fit: Fit,
        some_on: bool,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let this = cx.weak_entity();
        let in_table = styles.table;
        let open = self.tools.is_some();
        let widths = self.widths(window);
        let groups = swap("tools", in_table, motion::HOVER, move |in_table| {
            let mut ix = 0_usize;
            let mut before = false;
            let groups = tools(*in_table).iter().map(|group| {
                let any = group.iter().any(|tool| fit.has(tool));
                let apart = before && any;
                before |= any;
                let shown = group.iter().map(|tool| {
                    let (name, label, does, _) = *tool;
                    let (on, this) = (styles.has(does), this.clone());
                    let el = self::tool(name, label, on, theme)
                        .tooltip(move |window, cx| {
                            let keys = shortcuts::hint(&*does.action(), cx);
                            tip(label, keys, theme)(window, cx)
                        })
                        .when(name == "B", |el| el.font_weight(FontWeight::BOLD))
                        .when(name == "I", |el| el.italic())
                        .when(name == "S", |el| el.line_through())
                        .on_click(move |_, window, cx| {
                            this.update(cx, |this, cx| this.format(does, window, cx))
                                .ok();
                        });
                    ix += 1;
                    squeezed(("fit", ix), fit.has(tool), widths[name], el)
                });
                let tools = div().flex().flex_none().children(shown);
                ix += 1;
                turned(("apart", ix), apart, motion::HOVER, tools, |el, part| {
                    el.ml(px(APART * part))
                })
            });
            let groups: Vec<_> = groups.collect();
            let this = this.clone();
            let more = self::tool("More", "More formatting", some_on, theme)
                .aria_expanded(open)
                .flex()
                .items_center()
                .gap(px(5.))
                .child(icon(&icons::UP, theme.soft))
                .on_click(move |event, window, cx| {
                    this.update(cx, |this, cx| {
                        let shut = this.menu_shut.take();
                        // The press that shut the menu doesn't open it again.
                        if shut.is_none() || shut != pressed(event) {
                            let by_key = matches!(event, ClickEvent::Keyboard(_));
                            this.open_tools(by_key, window, cx);
                        }
                    })
                    .ok();
                });
            let more = div().pl(px(APART)).child(more);
            let whole = APART + widths["More"] + MORE_SIGN;
            let more = squeezed("more", fit.places != Fit::ALL, whole, more);
            div()
                .id(if *in_table {
                    "table-tools"
                } else {
                    "text-tools"
                })
                .flex()
                .children(groups)
                .child(more)
                .into_any_element()
        });
        let source = self.state.is_markdown();
        let view = tool("Markdown", "Show Markdown", source, theme)
            .tooltip(tip_for("Show Markdown", ToggleSource, theme))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.show_source(!source, window, cx);
            }));
        div()
            .id("format-bar")
            .role(Role::Toolbar)
            .aria_label("Formatting")
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .h(px(BAR_HEIGHT))
            .px(px(BAR_MARGIN))
            .overflow_hidden()
            .child(div().flex_1().min_w_0().overflow_hidden().child(groups))
            .child(view)
    }

    /// Opens upwards from the button at the end of the bar.
    fn tools_menu(
        &self,
        (menu, part, live): (ToolsNow, f32, bool),
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const ROW: f32 = 28.;
        const WIDE: f32 = if cfg!(target_os = "macos") {
            200.
        } else {
            250.
        };
        let count = menu.tools.len();
        let mut group = menu.tools.first().map(|(group, ..)| *group);
        let mut items = Vec::new();
        for (ix, (of, tool, on)) in menu.tools.into_iter().enumerate() {
            let (name, label, does, _) = *tool;
            if group.replace(of) != Some(of) {
                let line = div().flex_none().my(px(4.)).mx(px(8.)).h(px(1.));
                items.push(line.bg(theme.line).into_any_element());
            }
            let at = menu.at == Some(ix);
            let keys = shortcuts::hint(&*does.action(), cx);
            let item = div()
                .id(name)
                .role(Role::MenuItem)
                .aria_label(label)
                .aria_toggled(on.into())
                .aria_position_in_set(ix + 1)
                .aria_size_of_set(count)
                .when(at, |el| el.aria_active_descendant())
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .h(px(ROW))
                .pl(px(10.))
                .pr(px(14.))
                .rounded(px(6.))
                .cursor_pointer()
                .child(glow(theme.hover, 6., 0.).held(at))
                .child(
                    div()
                        .flex_none()
                        .w(px(22.))
                        .when(on, |el| el.child(icon(&icons::CHECK, theme.ink))),
                )
                .child(div().flex_1().child(label))
                .child(div().flex_none().text_color(theme.soft).child(keys))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.close_menu(window, cx);
                    this.format(does, window, cx);
                }));
            items.push(item.into_any_element());
        }
        let tallest = f32::from(window.viewport_size().height) - title_bar::HEIGHT - BAR_HEIGHT;
        let el = div()
            .id("more-tools")
            .when(live, |el| {
                el.key_context("Menu").track_focus(&self.menu_focus)
            })
            .role(Role::Menu)
            .aria_label("More formatting")
            .occlude()
            .absolute()
            .left(px(menu.left.min(menu.room - WIDE - 8.)))
            .w(px(WIDE))
            // It opens upwards, a little way.
            .bottom(px(BAR_HEIGHT - 2. - 6. * (1. - part)))
            .when(part < 1., |el| el.opacity(solid(part, live)))
            .flex()
            .flex_col()
            .max_h(px(tallest - 8.))
            .overflow_y_scroll()
            .track_scroll(&self.tools_scroll)
            .p(px(5.))
            .bg(theme.paper)
            .border_1()
            .border_color(theme.edge.unwrap_or(theme.line))
            .rounded(px(8.))
            .shadow(vec![menu_shadow()])
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(theme.ink)
            .whitespace_nowrap()
            .when(live, |el| {
                el.on_mouse_down_out(cx.listener(
                    |this, event: &gpui::MouseDownEvent, window, cx| {
                        this.close_menu(window, cx);
                        this.menu_shut = Some(event.position);
                    },
                ))
            })
            .children(items);
        gpui::deferred(unless(live, el)).into_any_element()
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

/// How wide a tool is in the bar.
fn tool_width(name: &'static str, window: &Window) -> f32 {
    let mut font = gpui::font(crate::fonts::INTERFACE);
    match name {
        "B" => font.weight = FontWeight::BOLD,
        "I" => font.style = gpui::FontStyle::Italic,
        _ => {}
    }
    let run = gpui::TextRun {
        len: name.len(),
        font,
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let text = window.text_system();
    let line = text.shape_line(name.into(), px(TOOL_SIZE), &[run], None);
    (f32::from(line.width()).ceil() + 2. * TOOL_MARGIN).max(NARROWEST)
}

/// A tool that the bar has room for or not. It closes up and opens out, and the
/// others move over.
fn squeezed(
    id: impl Into<gpui::ElementId>,
    shown: bool,
    wide: f32,
    el: impl IntoElement,
) -> AnyElement {
    let el = unless(shown, el);
    turned(
        id,
        shown,
        motion::HOVER,
        div().flex_none(),
        move |place, part| {
            if part >= 1. {
                place.child(el)
            } else if part <= 0. {
                place
            } else {
                let place = place.w(px(wide * part)).overflow_hidden();
                place.opacity(part).child(el)
            }
        },
    )
}

/// A word that can be pressed. It doesn't take the keyboard from the note.
fn tool(
    name: &'static str,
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
        .id(name)
        .relative()
        .role(Role::Button)
        .aria_label(label)
        .aria_toggled(on.into())
        .flex_none()
        .tab_index(0)
        .min_w(px(NARROWEST))
        .text_center()
        .px(px(6.))
        .py(px(1.))
        .rounded(px(6.))
        .text_size(px(TOOL_SIZE))
        .cursor_pointer()
        .child(glow(theme.hover, 6., RING))
        .child(turned("on", on, motion::HOVER, ground, |el, part| {
            el.opacity(part)
        }))
        .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
            window.prevent_default();
        })
        .child(turned(
            "name",
            on,
            motion::HOVER,
            div().child(name),
            move |el, part| el.text_color(blend(theme.soft, theme.ink, part)),
        ));
    focus_ring(el, theme)
}

#[cfg(test)]
mod tests {
    use super::super::sidebar_tests::come_to_rest;
    use super::super::tests::Desk;
    use super::super::*;
    use super::{BAR_HEIGHT, TOOLS, whole_address};
    use gpui::{Modifiers, TestAppContext, VisualTestContext};

    /// One note, "one two", in a window that wide, with the bar.
    fn page(width: f32, cx: &mut TestAppContext) -> (Desk, &mut VisualTestContext) {
        let (desk, cx) = Desk::open(&[("a.md", "one two")], cx);
        desk.show("a.md", cx);
        cx.dispatch_action(ToggleFormatBar);
        resize(width, cx);
        come_to_rest(cx);
        (desk, cx)
    }

    fn resize(width: f32, cx: &mut VisualTestContext) {
        cx.simulate_resize(gpui::size(px(width), px(700.)));
        cx.run_until_parked();
    }

    fn left(desk: &Desk, cx: &mut VisualTestContext) -> Vec<&'static str> {
        desk.workspace.update_in(cx, |this, window, cx| {
            let tools = this.tools_left(window, cx);
            tools.iter().map(|(_, tool, _)| tool.0).collect()
        })
    }

    fn keys(keys: &str, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
    }

    /// Holds the first word.
    const SELECT: &str = if cfg!(target_os = "macos") {
        "cmd-up alt-shift-right"
    } else {
        "ctrl-home ctrl-shift-right"
    };

    #[gpui::test]
    fn what_has_no_room_is_in_the_menu(cx: &mut TestAppContext) {
        let (desk, cx) = page(1600., cx);
        assert!(left(&desk, cx).is_empty());
        let mut before = 0;
        for width in (420..1600).rev().step_by(20) {
            resize(width as f32, cx);
            let shown = desk.workspace.read_with(cx, |this, _| this.list_shown());
            let now = left(&desk, cx).len();
            // The list goes by itself in a narrow window, and leaves room.
            if shown || width < 700 {
                assert!(now >= before, "{width}");
            }
            before = now;
        }
        let all: usize = TOOLS.iter().map(|group| group.len()).sum();
        let left = left(&desk, cx);
        assert!(left.len() < all, "nothing is in the bar");
        assert!(left.contains(&"Picture") && !left.contains(&"B"));
        resize(1600., cx);
        assert_eq!(super::tests::left(&desk, cx).len(), 0);
    }

    #[gpui::test]
    fn the_menu_formats_from_the_keyboard(cx: &mut TestAppContext) {
        let (desk, cx) = page(420., cx);
        let quote = left(&desk, cx).iter().position(|name| *name == "Quote");
        desk.workspace
            .update_in(cx, |this, window, cx| this.open_tools(true, window, cx));
        cx.run_until_parked();
        for _ in 0..quote.unwrap() {
            cx.simulate_keystrokes("down");
        }
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(desk.text(cx), "> one two");
        // The keyboard is back in the note.
        cx.simulate_input("x");
        assert_eq!(desk.text(cx).len(), 10);
        // More room, and there is nothing for the menu to show.
        desk.workspace
            .update_in(cx, |this, window, cx| this.open_tools(true, window, cx));
        resize(1600., cx);
        cx.simulate_input("y");
        assert_eq!(desk.text(cx).len(), 11);
    }

    #[gpui::test]
    fn in_focus_the_bar_comes_for_a_selection(cx: &mut TestAppContext) {
        let (desk, cx) = page(1000., cx);
        cx.dispatch_action(ToggleFocus);
        let bar = |cx: &mut VisualTestContext| {
            come_to_rest(cx);
            desk.workspace
                .read_with(cx, |this, _| (this.now.bar, this.now.foot))
        };
        // Its place is there without it, so it moves nothing when it comes.
        assert_eq!(bar(cx), (0., 1.));
        keys(SELECT, cx);
        assert_eq!(bar(cx), (1., 1.));
        // The first tool is there to press, and leaves the words selected.
        let text = gpui::point(px(30.), px(700. - BAR_HEIGHT / 2.));
        let title = text + gpui::point(px(40.), px(0.));
        cx.simulate_click(title, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(desk.text(cx), "# one two");
        assert_eq!(bar(cx), (1., 1.));
        keys("right", cx);
        assert_eq!(bar(cx), (0., 1.));
        cx.simulate_click(text, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(desk.text(cx), "# one two");
        // Whether the bar is shown otherwise has nothing to do with it.
        cx.dispatch_action(ToggleFormatBar);
        keys(SELECT, cx);
        assert_eq!(bar(cx), (1., 1.));
        cx.dispatch_action(ToggleFocus);
        assert_eq!(bar(cx), (0., 0.));
    }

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
