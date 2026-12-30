//! A note as a PDF: its pages, and beside them the paper and what else there is
//! to choose. It takes the place that the settings take, and what sets it is the
//! same.
//!
//! The pages are set by `editor/print.rs` a few milliseconds at a time, so the
//! first are there at once and the window never waits for a long note.

use super::options::{self, Options, Seen};
use super::question::filled;
use super::settings::Kind;
use super::*;
use crate::config::ExportChoices;
use crate::editor::print::{self as printing, Setter};
use crate::motion::Moving;
use crate::print::{self, Book, Paper, Sheet};
use gpui::{Bounds, Pixels, Task, canvas, hsla};
use std::time::Instant;

/// How long the pages are worked on before the window gets its turn.
const SLICE: Duration = Duration::from_millis(8);
/// After this long, it says that there is more to come.
const SOON: Duration = Duration::from_millis(400);
/// The widest a page is drawn, and what is around it.
const WIDEST: f32 = 640.;
const BETWEEN: f32 = 26.;
const ABOVE: f32 = 34.;
/// Without this much room, the choices are above the pages.
const FOR_BOTH: f32 = 640.;
/// How far the arrow keys take the pages.
const STEP: f32 = 60.;
/// How much of the pages shows in the first frame of another paper.
const FAINT: f32 = 0.25;

/// A note on its way to a PDF, while its pages are shown.
pub(super) struct Export {
    title: String,
    setter: Option<Setter>,
    /// The pages there are so far.
    book: Rc<Book>,
    /// Those are all of them.
    whole: bool,
    /// They take long enough to say so.
    slow: bool,
    /// Where it goes once every page is there.
    to: Option<PathBuf>,
    writing: bool,
    /// The pages coming up.
    fade: Moving,
    scroll: ScrollHandle,
    save: FocusHandle,
    /// Works on the pages. It stops when they are put away.
    _setting: Task<()>,
}

impl Workspace {
    pub(super) fn export_open_note(
        &mut self,
        _: &ExportPdf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(note) = self.note.as_ref().map(|note| note.path.clone()) {
            self.export(note, window, cx);
        }
    }

    /// Shows the pages of any note of the list.
    pub(super) fn export(&mut self, note: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.screen.is_some() {
            return;
        }
        self.open_screen(Kind::General, window, cx);
        let text = self.text_on_screen(Some(&note), cx);
        let root = self.root_of(&note);
        let theme = self.themes.at(gpui::WindowAppearance::Light);
        let title = store::title(&note);
        let read = cx.background_spawn({
            let note = note.clone();
            async move {
                let text = match text {
                    Some(text) => text.as_str().into(),
                    None => store::load(&note)?.text,
                };
                let found = printing::read(&text);
                Ok::<_, LoadError>((text, found))
            }
        });
        let setting = cx.spawn_in(window, async move |this, cx| {
            let started = Instant::now();
            let (text, found) = match read.await {
                Ok(read) => read,
                Err(error) => {
                    this.update_in(cx, |this, window, cx| {
                        this.close_settings(&CloseSettings, window, cx);
                        this.say(format!("Can't read that note: {error}"));
                    })
                    .ok();
                    return;
                }
            };
            let folder = note.parent().map(Path::to_owned);
            let Ok((editor, pictures)) = cx.update(|window, cx| {
                let editor = printing::still(text, found, folder, root, window, cx);
                let pictures = editor.update(cx, |editor, cx| printing::pictures(editor, cx));
                (editor, pictures)
            }) else {
                return;
            };
            let pictures = pictures.await;
            let set = this.update_in(cx, |this, window, cx| {
                let setter = Setter::new(editor, pictures, theme, window, cx);
                if let Some(export) = this.exporting() {
                    export.setter = Some(setter);
                }
            });
            if set.is_err() {
                return;
            }
            // Laying out what there is so far takes longer as there is more of
            // it, so that is done less and less often.
            let mut show = started;
            loop {
                let more = this.update_in(cx, |this, window, cx| {
                    let export = this.exporting()?;
                    let whole = export
                        .setter
                        .as_mut()?
                        .go_on(Instant::now() + SLICE, window, cx);
                    let now = Instant::now();
                    let slow = now - started > SOON;
                    if whole || now >= show {
                        export.whole = whole;
                        export.slow = slow;
                        this.lay_out_pages(false, cx);
                        show = now + (now - started);
                    }
                    (!whole).then_some(())
                });
                if !matches!(more, Ok(Some(()))) {
                    break;
                }
                // Whatever else there is to do comes first.
                cx.background_spawn(async {}).await;
            }
            this.update(cx, |this, cx| this.write_pdf(cx)).ok();
        });
        let save = cx.focus_handle();
        window.focus(&save, cx);
        if let Some(screen) = &mut self.screen {
            screen.export = Some(Export {
                title,
                setter: None,
                book: Rc::default(),
                whole: false,
                slow: false,
                to: None,
                writing: false,
                fade: Moving::at(0.),
                scroll: ScrollHandle::new(),
                save,
                _setting: setting,
            });
        }
        cx.notify();
    }

    fn exporting(&mut self) -> Option<&mut Export> {
        self.screen.as_mut()?.export.as_mut()
    }

    /// Puts what is set on pages, as large as the paper is.
    fn lay_out_pages(&mut self, other: bool, cx: &mut Context<Self>) {
        let (paper, numbers) = (self.state.export.paper, self.state.export.page_numbers);
        let Some(export) = self.exporting() else {
            return;
        };
        let Some(setter) = &export.setter else { return };
        let first = export.book.sheets.is_empty();
        export.book = Rc::new(setter.book(&export.title, paper, numbers));
        if other {
            export.fade.jump(FAINT);
        }
        if other || first {
            export.fade.go(1., motion::SWITCH, cx);
        }
        cx.notify();
    }

    fn change_export(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut ExportChoices)) {
        let before = self.state.export.clone();
        change(&mut self.state.export);
        if self.state.export != before {
            self.remember();
            self.lay_out_pages(true, cx);
        }
    }

    // Saving it.

    /// Asks where to.
    fn save_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.state.export.folder.clone();
        let folder = notanib_core::folders::there(folder.as_slice()).pop();
        let folder = folder.or_else(dirs::document_dir).or_else(dirs::home_dir);
        let Some(export) = self.exporting().filter(|it| it.to.is_none() && !it.writing) else {
            return;
        };
        let name = format!("{}.pdf", export.title);
        let folder = folder.unwrap_or_else(|| PathBuf::from("."));
        let answer = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut path))) = answer.await else {
                return;
            };
            if path.extension().is_none() {
                path.set_extension("pdf");
            }
            this.update(cx, |this, cx| {
                if let Some(export) = this.exporting() {
                    export.to = Some(path);
                    this.write_pdf(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Writes it, if it is known where to and every page is there.
    fn write_pdf(&mut self, cx: &mut Context<Self>) {
        let Some(export) = self.exporting().filter(|it| it.whole) else {
            return;
        };
        let Some(path) = export.to.take() else { return };
        export.writing = true;
        let book = Book::clone(&export.book);
        let faces = print::faces(&book, cx.text_system());
        let work = cx.background_spawn(async move {
            let file = print::write(&book, &faces());
            let written =
                file.and_then(|file| store::put(&path, &file).map_err(|error| store::why(&error)));
            written.map(|()| path)
        });
        // On its own, so that it is written even if the pages are put away.
        cx.spawn(async move |this, cx| {
            let written = work.await;
            this.update(cx, |this, cx| this.pdf_written(written, cx))
                .ok();
        })
        .detach();
        cx.notify();
    }

    fn pdf_written(&mut self, written: Result<PathBuf, String>, cx: &mut Context<Self>) {
        if let Some(export) = self.exporting() {
            export.writing = false;
        }
        match written {
            Ok(path) => {
                let folder = path.parent().map(Path::to_owned);
                let place = folder.as_deref().and_then(Path::file_name);
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let says = match place {
                    Some(place) => {
                        let place = place.to_string_lossy();
                        format!("Saved \u{201c}{name}\u{201d} in {place}")
                    }
                    None => format!("Saved \u{201c}{name}\u{201d}"),
                };
                self.message = Some((About::Exported, says.into()));
                self.exported = Some(path);
                self.offer_for_a_while(About::Exported, cx);
                self.state.export.folder = folder;
                self.remember();
                if self.exporting().is_some() {
                    // The window isn't at hand here.
                    self.to_do = Some(Box::new(CloseSettings));
                }
            }
            Err(error) => self.say(format!("Couldn't save the PDF: {error}")),
        }
        cx.notify();
    }

    pub(super) fn show_exported(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.exported.take() {
            cx.reveal_path(&path);
        }
        self.over(About::Exported);
        cx.notify();
    }

    // Drawing.

    pub(super) fn export_keys(
        el: gpui::Stateful<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let end = f32::INFINITY;
        Self::screen_keys(el, cx)
            .on_action(cx.listener(|this, _: &PreviousNote, _, cx| this.turn_pages(-STEP, cx)))
            .on_action(cx.listener(|this, _: &NextNote, _, cx| this.turn_pages(STEP, cx)))
            .on_action(cx.listener(|this, _: &PreviousNotes, _, cx| {
                let by = this.window_of_pages();
                this.turn_pages(-by, cx);
            }))
            .on_action(cx.listener(|this, _: &NextNotes, _, cx| {
                let by = this.window_of_pages();
                this.turn_pages(by, cx);
            }))
            .on_action(cx.listener(move |this, _: &FirstNote, _, cx| this.turn_pages(-end, cx)))
            .on_action(cx.listener(move |this, _: &LastNote, _, cx| this.turn_pages(end, cx)))
    }

    fn window_of_pages(&mut self) -> f32 {
        let export = self.exporting();
        let high = export.map_or(px(0.), |it| it.scroll.bounds().size.height);
        (f32::from(high) - STEP).max(STEP)
    }

    fn turn_pages(&mut self, by: f32, cx: &mut Context<Self>) {
        let Some(export) = self.exporting() else {
            return;
        };
        let mut offset = export.scroll.offset();
        let end = f32::from(export.scroll.max_offset().y);
        offset.y = px((f32::from(offset.y) - by).clamp(-end, 0.));
        export.scroll.set_offset(offset);
        cx.notify();
    }

    /// The pictures of the pages, once those are gone.
    pub(super) fn let_go_of_pages(&mut self, cx: &mut App) {
        let left = self.screen_left.take().and_then(|screen| screen.export);
        for image in left
            .iter()
            .flat_map(|it| &it.setter)
            .flat_map(Setter::images)
        {
            cx.drop_image(image, None);
        }
    }

    /// Everything under the title bar while a note is on its way to a PDF.
    pub(super) fn export_screen(
        &mut self,
        notice: &mut Option<AnyElement>,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let live = self.screen.is_some();
        let screen = self.shown_screen()?;
        let options = screen.options.clone();
        let options = screen
            .option_menus
            .follow(options, motion::MENU, window, cx);
        let pages = self.export_page(&options, theme, window, cx)?;
        let el = self.comes_up();
        // The screen's own words keep the face the app came with.
        let own = gpui::Font {
            family: crate::fonts::here(crate::fonts::WRITING).into(),
            ..Typography::get(cx).text
        };
        let el = el.font(own).children(notice.take_if(|_| live)).child(pages);
        Some(unless(live, el))
    }

    fn export_page(
        &mut self,
        options: &Seen,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let whole = f32::from(window.viewport_size().width);
        let screen = self.shown_screen()?;
        let export = screen.export.as_mut()?;
        let fade = export.fade.now(window, cx);
        let (book, scroll, save) = (
            export.book.clone(),
            export.scroll.clone(),
            export.save.clone(),
        );
        let count = book.sheets.len();
        let says: SharedString = match (export.whole, export.slow) {
            _ if export.writing || export.to.is_some() => "Saving\u{2026}".into(),
            (true, _) if count == 1 => "1 page".into(),
            (true, _) => format!("{} pages", self.settings.number_format.write(count)).into(),
            (false, true) => "Setting the pages\u{2026}".into(),
            (false, false) => "".into(),
        };
        let beside = whole >= FOR_BOTH;
        let aside = if whole < 900. { 260. } else { 324. };
        let says = div()
            .id("page-count")
            .role(Role::Status)
            .aria_label(says.clone())
            .h(px(24.))
            .text_color(theme.soft)
            .whitespace_nowrap()
            .child(swap("page-count", says, motion::SEARCH, |says| {
                div().child(says.clone()).into_any_element()
            }));
        let save = filled("save-pdf", "Save PDF\u{2026}", theme)
            .track_focus(&save)
            .h(px(38.))
            .justify_center()
            .font_family(crate::fonts::INTERFACE)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(14.))
            .on_click(cx.listener(|this, _, window, cx| this.save_pdf(window, cx)));
        let paper = self.paper_menu(options, theme, cx);
        let on = self.state.export.page_numbers;
        let numbers = options::switch("page-numbers", "Page numbers", on, theme).on_click(
            cx.listener(|this, _, _, cx| {
                this.change_export(cx, |it| it.page_numbers = !it.page_numbers);
            }),
        );
        let choices = if beside {
            let row = |name: &'static str, control: AnyElement| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .h(px(54.))
                    .border_b_1()
                    .border_color(theme.line)
                    .child(name)
                    .child(control)
            };
            div()
                .flex()
                .flex_col()
                .flex_none()
                .w(px(aside))
                .h_full()
                .pt(px(28.))
                .px(px(23.))
                .pb(px(22.))
                .bg(theme.list)
                .border_r_1()
                .border_color(theme.line)
                .child(settings::title("Export as PDF", theme))
                .child(says)
                .child(div().h(px(16.)))
                .child(row("Paper", paper))
                .child(row("Page numbers", numbers.into_any_element()))
                .child(div().flex_1().min_h(px(16.)))
                .child(save)
        } else {
            let one = |name: &'static str, control: AnyElement| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(name)
                    .child(control)
            };
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(px(10.))
                .w_full()
                .px(px(20.))
                .py(px(14.))
                .bg(theme.list)
                .border_b_1()
                .border_color(theme.line)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.))
                        .child(
                            div()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(22.))
                                        .line_height(px(28.))
                                        .text_color(theme.heading)
                                        .whitespace_nowrap()
                                        .child("Export as PDF"),
                                )
                                .child(says),
                        )
                        .child(save),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_x(px(16.))
                        .gap_y(px(6.))
                        .child(one("Paper", paper))
                        .child(one("Page numbers", numbers.into_any_element())),
                )
        };
        let room = if beside { whole - aside } else { whole };
        let side = if room < 500. { 20. } else { 40. };
        let wide = px((room - 2. * side).clamp(100., WIDEST)).floor();
        let sheets = book.sheets.iter().enumerate();
        let sheets = sheets.map(|(ix, sheet)| page(&book, sheet, ix, wide, count));
        let desk = div()
            .id("desk")
            .role(Role::Document)
            .aria_label("Pages")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .bg(theme.head)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(BETWEEN))
                    .py(px(if beside { ABOVE } else { 22. }))
                    .when(fade < 1., |el| el.opacity(fade))
                    .children(sheets),
            );
        Some(
            div()
                .flex()
                .when(!beside, |el| el.flex_col())
                .flex_1()
                .min_h_0()
                .text_size(px(16.))
                .line_height(px(24.))
                .child(choices)
                .child(desk)
                .into_any_element(),
        )
    }

    fn paper_menu(&self, seen: &Seen, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let names = Paper::ALL.map(|paper| paper.name().into()).to_vec();
        let mut options = Options::new("paper", "Paper", names, |this, (ix, _), _, cx| {
            this.change_export(cx, |it| it.paper = Paper::ALL[ix]);
        });
        let now = self.state.export.paper;
        options.now = Paper::ALL.iter().position(|paper| *paper == now);
        options.more = Paper::ALL.map(Paper::measures).to_vec();
        self.options_button(options, seen, theme, cx)
    }
}

/// One page as it will be on paper, which is white whatever the theme is.
fn page(book: &Rc<Book>, sheet: &Arc<Sheet>, ix: usize, wide: Pixels, count: usize) -> AnyElement {
    let high = (wide * (book.paper.height / book.paper.width)).floor();
    let (book, sheet) = (book.clone(), sheet.clone());
    div()
        .id(("sheet", ix))
        .role(Role::Image)
        .aria_label(format!("Page {} of {count}", ix + 1))
        .flex_none()
        .w(wide)
        .h(high)
        .bg(gpui::white())
        .shadow(vec![
            options::shade(hsla(0., 0., 0., 0.10), 0., 0., 1.),
            options::shade(hsla(0., 0., 0., 0.12), 3., 14., 0.),
        ])
        .child(
            canvas(
                |_, _, _| {},
                move |bounds: Bounds<Pixels>, (), window, _| {
                    if bounds.intersects(&window.content_mask().bounds) {
                        print::paint(&book, &sheet, bounds, window);
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

#[cfg(test)]
#[path = "export_tests.rs"]
mod tests;
