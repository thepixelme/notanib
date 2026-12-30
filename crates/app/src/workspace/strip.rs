//! The strip over a template on the page: its name, and what can be done with it.

use super::title_bar::press;
use super::*;
use crate::icons::{self, icon};
use gpui::MouseButton;

/// The strip over one of the pages.
#[derive(Default)]
pub(super) struct Strip {
    /// Its name, where it can be changed.
    name: Option<Renaming>,
    there: There<PathBuf>,
}

impl Workspace {
    fn template_on(&self, side: usize) -> Option<&Path> {
        let path = self.note_on(side).map(|note| note.path.as_path());
        path.filter(|path| self.is_template(path))
    }

    /// The page that is written on has a template.
    pub(super) fn is_changing_template(&self) -> bool {
        self.template_on(self.state.open.at()).is_some()
    }

    /// Keeps the pages and the strips over them with what is on the pages.
    fn follow_templates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let daily = self.daily_sheet();
        let daily = daily.and_then(|ix| self.sheets[ix].template.path.clone());
        for side in [0, 1] {
            let template = self.template_on(side).map(Path::to_owned);
            let tip = template
                .as_ref()
                .map(|path| match daily.as_ref() == Some(path) {
                    true => "Your daily note begins like this.",
                    false => "Notes you start from this template begin like this.",
                });
            if let Some(editor) = self.editor_on(side) {
                editor.update(cx, |editor, cx| editor.set_template(tip, cx));
            }
            let named = self.strips[side].name.as_ref().map(|name| &name.path);
            if named == template.as_ref() {
                continue;
            }
            self.strips[side].name = template.map(|path| {
                let editor = cx.new(|cx| {
                    let mut editor = Editor::field(&store::title(&path), window, cx);
                    editor.set_placeholder("Name this template");
                    editor.set_label("Name of the template");
                    editor.go_to_end();
                    editor
                });
                let focus = editor.focus_handle(cx);
                let blur = cx.on_blur(&focus, window, move |this, window, cx| {
                    if this.context.now.is_none() {
                        this.keep_template_name(side, window, cx);
                    }
                });
                Renaming {
                    path,
                    editor,
                    _blur: blur,
                }
            });
            let here = side == self.state.open.at() && self.opening.is_none();
            if let Some(name) = self.strips[side].name.as_ref().filter(|_| here)
                && std::mem::take(&mut self.name_next)
            {
                let editor = name.editor.clone();
                window.focus(&editor.focus_handle(cx), cx);
                editor.update(cx, |editor, cx| editor.select_everything(window, cx));
            }
        }
    }

    /// Gives the template the name that was typed.
    fn keep_template_name(&mut self, side: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Renaming { path, editor, .. }) = &self.strips[side].name else {
            return;
        };
        let (path, title) = (path.clone(), editor.read(cx).text().to_string());
        if title.trim() == store::title(&path) {
            return;
        }
        // Until it has it, the field says what it is called. A name that can't
        // be used is told as with any note.
        self.strips[side].name = None;
        if !title.trim().is_empty() {
            self.change_place(path, Change::Title(title), window, cx);
        }
        cx.notify();
    }

    /// Return and Escape in the name go on to the words. With `keep` the name is
    /// as it was typed. False if no name has the keyboard.
    pub(super) fn leave_template_name(
        &mut self,
        keep: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let on = |strip: &Strip| {
            let name = strip.name.as_ref();
            name.is_some_and(|name| name.editor.focus_handle(cx).is_focused(window))
        };
        let Some(side) = self.strips.iter().position(on) else {
            return false;
        };
        if keep {
            self.keep_template_name(side, window, cx);
        } else {
            self.strips[side].name = None;
        }
        self.focus_note(window, cx);
        cx.notify();
        true
    }

    /// Back to where the templates are managed. The note that was on the page
    /// before the template comes back there.
    pub(super) fn back_to_templates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.current().map(Path::to_owned);
        self.edit_template(&EditTemplate, window, cx);
        self.before_settings = None;
        let before = self.before_template.take();
        if let Some((one, Some(before))) = before
            && now == Some(one)
            && self.notes.iter().any(|entry| entry.path == before)
        {
            self.open_at(&before, Spot::Here, false, window, cx);
        }
    }

    /// The strips there are, each with the page it is over.
    pub(super) fn template_strips(
        &mut self,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(usize, AnyElement)> {
        self.follow_templates(window, cx);
        let mut all = Vec::new();
        for side in [0, 1] {
            let now = self.template_on(side).filter(|_| !self.quiet);
            let now = now.map(Path::to_owned);
            let seen = self.strips[side]
                .there
                .follow(now, motion::NOTICE, window, cx);
            all.extend(seen.map(|seen| (side, self.template_strip(side, seen, theme, window, cx))));
        }
        all
    }

    fn template_strip(
        &self,
        side: usize,
        seen: (PathBuf, f32, bool),
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (path, part, live): (PathBuf, f32, bool) = seen;
        let field = self.strips[side].name.as_ref();
        let field = field.map(|name| name.editor.clone());
        let on = field.as_ref();
        let on = on.is_some_and(|field| field.focus_handle(cx).is_focused(window));
        let line = || div().absolute().left_0().bottom_0().w_full().h(px(1.));
        let warm = SharedString::from("template-name");
        let name = div()
            .id("name")
            .group(warm.clone())
            .relative()
            .w(px(190.))
            .min_w(px(96.))
            .flex_shrink(1.)
            .h(px(30.))
            .pt(px(2.))
            .font(Typography::get(cx).text)
            .text_size(px(18.))
            .line_height(px(26.))
            .cursor_text()
            .child(
                line()
                    .invisible()
                    .group_hover(warm, |el| el.visible())
                    .bg(theme.line),
            )
            .children(field)
            .child(turned(
                "line",
                on,
                motion::SEARCH,
                line(),
                move |el, part| el.bg(theme.accent.opacity(part)),
            ));
        let do_it =
            |id: &'static str,
             label: &'static str,
             act: fn(&mut Self, &Path, &mut Window, &mut Context<Self>)| {
                let path = path.clone();
                press(id, label, theme)
                    .text_color(theme.soft)
                    .child(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.turn(side, window, cx);
                        act(this, &path, window, cx);
                    }))
            };
        let back = press("back", "Templates", theme)
            .text_color(theme.soft)
            .flex()
            .items_center()
            .gap(px(7.))
            .child(icon(&icons::LEFT, theme.soft))
            .child("Templates")
            .on_click(cx.listener(move |this, _, window, cx| {
                this.turn(side, window, cx);
                this.back_to_templates(window, cx);
            }));
        let insert = do_it("insert-date", "Insert date", |this, _, window, cx| {
            if let Some(note) = &this.note {
                let editor = note.editor.clone();
                editor.update(cx, |editor, cx| editor.insert_date(cx));
                this.focus_note(window, cx);
            }
        });
        let copy = do_it("duplicate", "Duplicate", |this, path, window, cx| {
            if let Some(template) = this.template_at(path) {
                this.copy_template(&template, true, window, cx);
            }
        });
        let throw = do_it("delete", "Delete", |this, path, window, cx| {
            if let Some(template) = this.template_at(path) {
                this.edit_template(&EditTemplate, window, cx);
                this.before_settings = None;
                this.throw_template(&template, window, cx);
            }
        });
        let el = div()
            .id(("template-strip", side))
            .role(Role::Group)
            .aria_label("Template")
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(12.))
            .pl(px(self.bar_margin() - 8.))
            .pr(px(14.))
            .py(px(6.))
            .bg(theme.head)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(back)
            .child(name)
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(4.))
                    .child(insert)
                    .child(copy)
                    .child(throw),
            );
        bar_in(["left-template", "right-template"][side], part, live, el)
    }

    /// The template with this file, as it is on the page.
    fn template_at(&self, path: &Path) -> Option<Template> {
        let known = self.sheets.iter().map(|sheet| &sheet.template);
        let known = known
            .into_iter()
            .find(|it| it.path.as_deref() == Some(path));
        // One that was made a moment ago may not have been read yet.
        Some(known.cloned().unwrap_or_else(|| Template {
            name: store::title(path),
            folder: String::new(),
            path: Some(path.to_owned()),
        }))
    }
}
