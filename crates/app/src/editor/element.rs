//! Draws the note: only the lines on screen are ever shaped.

use super::layout::{Line, Setting};
use super::part::{Part, Sizes};
use super::{Editor, Mode};
use crate::config::Typography;
use crate::theme::Theme;
use gpui::{
    A11ySubtreeBuilder, App, Bounds, ContentMask, CursorStyle, DispatchPhase, Element, ElementId,
    ElementInputHandler, Entity, FontStyle, FontWeight, GlobalElementId, Hitbox, HitboxBehavior,
    Hsla, InspectorElementId, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Role, ScrollEvent, SharedString, Size, StrikethroughStyle, Style, TextRun,
    UnderlineStyle, Window, accesskit, fill, point, px, relative, size,
};
use notanib_core::markdown;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use unicode_segmentation::UnicodeSegmentation;

// How the page is set. The writer's own choices, the fonts, the size, the line
// height and the line length, are in config.rs.

/// Beside the text, when the window is too narrow for the longest line.
const SIDE_MARGIN: Range<Pixels> = px(24.)..px(48.);
/// Above the first line: a tenth of the window, within these.
const TOP_MARGIN: Range<Pixels> = px(56.)..px(112.);
/// Text passes out of sight here, clear of the window's own buttons.
pub const TOP_STRIP: Pixels = if cfg!(target_os = "macos") {
    px(38.)
} else {
    px(0.)
};
/// Headings next to ordinary text. Below the third level only weight tells.
const HEADINGS: [(markdown::Style, f32); 3] = [
    (markdown::Style::LEVEL_1, 1.5),
    (markdown::Style::LEVEL_2, 1.25),
    (markdown::Style::LEVEL_3, 1.1),
];
/// A block of code next to ordinary text, its rows as well as its letters.
/// Inline code is not set by this: see code_scale.
pub const BLOCK_SCALE: f32 = 0.88;
/// How far the ground behind a block of code reaches past its text.
const CODE_EDGE: Size<Pixels> = size(px(16.), px(4.));
/// Ordinary words, for measuring how wide a character is.
const SAMPLE: &str = "the rain had stopped by the time we came to the old house on the hill";
/// The caret next to the letters.
const CARET_HEIGHT: f32 = 1.25;
const CARET_WIDTH: Pixels = px(2.);
const SCROLLBAR_WIDTH: Pixels = px(4.);

/// What the last frame drew, for hit testing, input methods and screen readers.
pub struct Frame {
    pub bounds: Bounds<Pixels>,
    /// The left edge and width of the text column.
    pub left: Pixels,
    pub width: Pixels,
    pub line_height: Pixels,
    /// How far below the middle of its row ordinary text stands.
    rise: Pixels,
    /// The lines on screen, each with its top edge in the window.
    pub lines: Vec<(Pixels, Rc<Line>)>,
    /// How a screen reader knows each row: its line's place above, and its own.
    pub nodes: RefCell<HashMap<accesskit::NodeId, (usize, usize)>>,
}

impl Frame {
    /// The line and row nearest to a point in the window.
    fn row_at(&self, y: Pixels) -> Option<(&Rc<Line>, usize)> {
        let (top, line) = self
            .lines
            .iter()
            .rev()
            .find(|(top, _)| *top <= y)
            .or(self.lines.first())?;
        let row = ((y - *top).max(px(0.)) / line.row_height) as usize;
        Some((line, row.min(line.rows.len() - 1)))
    }

    pub fn offset_at(&self, position: gpui::Point<Pixels>) -> Option<(usize, bool)> {
        let (line, row) = self.row_at(position.y)?;
        Some(line.offset_at(row, position.x - self.left))
    }

    pub fn character_at(&self, position: gpui::Point<Pixels>) -> Option<usize> {
        let (line, row) = self.row_at(position.y)?;
        Some(line.character_at(row, position.x - self.left))
    }

    /// Where in the text a screen reader's position is.
    pub fn offset_of(&self, at: &accesskit::TextPosition) -> Option<(usize, bool)> {
        let (line, row) = *self.nodes.borrow().get(&at.node)?;
        let line = &self.lines.get(line)?.1;
        let range = line.rows[row].range.clone();
        let ix = line.text[range.clone()]
            .grapheme_indices(true)
            .nth(at.character_index)
            .map_or(range.end, |(ix, _)| range.start + ix);
        let upstream = ix == range.end && row + 1 < line.rows.len();
        Some((line.start + ix, upstream))
    }

    pub fn caret_bounds(&self, offset: usize, upstream: bool) -> Option<Bounds<Pixels>> {
        let (top, line) = self
            .lines
            .iter()
            .find(|(_, line)| (line.start..=line.end()).contains(&offset))?;
        let row = line.row_of(offset, upstream);
        let height = line.row_height;
        Some(Bounds::new(
            point(
                self.left + line.x_of(offset, row),
                *top + height * row as f32,
            ),
            size(CARET_WIDTH, height),
        ))
    }
}

pub struct EditorElement {
    editor: Entity<Editor>,
}

impl EditorElement {
    pub fn new(editor: Entity<Editor>) -> Self {
        Self { editor }
    }
}

pub struct Prepaint {
    frame: Rc<Frame>,
    hitbox: Hitbox,
    selection: Vec<Bounds<Pixels>>,
    caret: Option<Bounds<Pixels>>,
    scrollbar: Option<Bounds<Pixels>>,
    placeholder: Option<Line>,
}

impl Element for EditorElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = match self.editor.read(cx).mode {
            Mode::Note => relative(1.).into(),
            Mode::Field => window.line_height().into(),
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Prepaint {
        self.editor.update(cx, |editor, cx| {
            let shaper = Shaper::new(editor, bounds.size, window, cx);
            let margin = shaper.top_margin;
            let view = bounds.size.height;
            editor.place_scroll(&shaper, view, window);

            let left = bounds.left() + ((bounds.size.width - shaper.width) / 2.).max(px(0.));
            let mut lines = Vec::new();
            let mut top = bounds.top() - editor.scroll.offset;
            for number in editor.scroll.line..editor.buffer.line_count() {
                if top >= bounds.bottom() {
                    break;
                }
                let line = shaper.line(editor, number, window);
                let height = line.height();
                lines.push((top, line));
                top += height;
            }
            let frame = Rc::new(Frame {
                bounds,
                left,
                width: shaper.width,
                line_height: shaper.line_height,
                rise: shaper.rise,
                lines,
                nodes: RefCell::default(),
            });

            let selection = selection_bounds(editor, &frame);
            let focused = editor.focus.is_focused(window) && window.is_window_active();
            let caret = (focused && editor.caret_shown && editor.selection.is_empty())
                .then(|| frame.caret_bounds(editor.selection.head, editor.upstream))
                .flatten()
                .map(|caret| trim_caret(caret, &shaper));
            editor.caret_bottom = frame
                .caret_bounds(editor.selection.head, editor.upstream)
                .map(|caret| caret.bottom() - bounds.top());
            let scrollbar = scrollbar(editor, &frame, margin, view);
            let placeholder = (editor.buffer.is_empty() && !editor.placeholder.is_empty())
                .then(|| shaper.placeholder(&editor.placeholder, cx, window))
                .flatten();
            *editor.frame.borrow_mut() = Some(frame.clone());
            Prepaint {
                hitbox: window.insert_hitbox(bounds, HitboxBehavior::Normal),
                frame,
                selection,
                caret,
                scrollbar,
                placeholder,
            }
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepaint: &mut Prepaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        let theme = Theme::get(cx);
        let editor = self.editor.read(cx);
        let focus = editor.focus.clone();
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.editor.clone()),
            cx,
        );
        window.set_cursor_style(CursorStyle::IBeam, &prepaint.hitbox);

        let active = focus.is_focused(window) && window.is_window_active();
        let mut shown = bounds;
        if editor.mode == Mode::Note {
            shown.origin.y += TOP_STRIP;
            shown.size.height -= TOP_STRIP;
        }
        window.with_content_mask(Some(ContentMask { bounds: shown }), |window| {
            let color = if active {
                theme.selection
            } else {
                theme.selection_idle
            };
            let frame = &prepaint.frame;
            for (top, line) in &frame.lines {
                if line.setting.block {
                    let ground = Bounds::new(
                        point(frame.left - CODE_EDGE.width, *top - CODE_EDGE.height),
                        size(
                            frame.width + CODE_EDGE.width * 2.,
                            line.height() + CODE_EDGE.height * 2.,
                        ),
                    );
                    window.paint_quad(fill(ground, theme.list));
                }
            }
            for bounds in &prepaint.selection {
                window.paint_quad(fill(*bounds, color));
            }
            if let Some(line) = &prepaint.placeholder {
                let origin = point(frame.left, frame.lines.first().map_or(px(0.), |l| l.0));
                paint_line(line, origin, frame, window, cx);
            }
            for (top, line) in &frame.lines {
                paint_line(line, point(frame.left, *top), frame, window, cx);
            }
            if let Some(caret) = prepaint.caret {
                window.paint_quad(fill(caret, theme.accent).corner_radii(px(1.)));
            }
            if let Some(bar) = prepaint.scrollbar {
                window.paint_quad(fill(bar, theme.scrollbar).corner_radii(SCROLLBAR_WIDTH / 2.));
            }
        });

        self.listen(prepaint.hitbox.clone(), window);
    }
}

fn paint_line(
    line: &Line,
    origin: gpui::Point<Pixels>,
    frame: &Frame,
    window: &mut Window,
    cx: &mut App,
) {
    let height = line.row_height;
    // The font decides where letters stand in a row, not what is typed there,
    // so no character can nudge the words beside it up or down.
    let baseline = height / 2. + frame.rise * line.setting.scale;
    if let Some(marker) = &line.marker {
        marker.paint(origin, height, baseline, window, cx);
    }
    let words = point(origin.x + line.indent, origin.y);
    line.words.paint(words, height, baseline, window, cx);
}

impl EditorElement {
    fn listen(&self, hitbox: Hitbox, window: &mut Window) {
        let editor = self.editor.clone();
        let over = hitbox.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble
                && event.button == MouseButton::Left
                && over.is_hovered(window)
            {
                editor.update(cx, |editor, cx| editor.mouse_down(event, window, cx));
            }
        });
        let editor = self.editor.clone();
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && hitbox.should_handle_scroll(window) {
                editor.update(cx, |editor, cx| {
                    if editor.mode == Mode::Note {
                        let height = Typography::get(cx).line_height;
                        editor.scroll_by(-event.delta.pixel_delta(height).y, cx);
                    }
                });
            }
        });
        // These listen even when nothing is being dragged. A quick click is
        // over before the next frame, and its end must not go unheard.
        let editor = self.editor.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && editor.read(cx).drag.is_some() {
                editor.update(cx, |editor, cx| {
                    if event.pressed_button == Some(MouseButton::Left) {
                        editor.mouse_drag(event.position, window, cx);
                    } else {
                        editor.drag = None;
                    }
                });
            }
        });
        let editor = self.editor.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture
                && event.button == MouseButton::Left
                && editor.read(cx).drag.is_some()
            {
                editor.update(cx, |editor, cx| {
                    editor.drag = None;
                    cx.notify();
                });
            }
        });
    }
}

/// Everything needed to shape a line the way this frame draws it.
pub struct Shaper {
    typography: Typography,
    theme: Theme,
    mode: Mode,
    pub width: Pixels,
    pub line_height: Pixels,
    pub top_margin: Pixels,
    /// See Frame.
    rise: Pixels,
    /// Inline code next to the words around it.
    code_scale: f32,
}

impl Shaper {
    pub fn new(editor: &Editor, view: Size<Pixels>, window: &Window, cx: &App) -> Self {
        let available = view.width;
        let mut typography = Typography::get(cx);
        let theme = Theme::get(cx);
        let (width, line_height, top_margin) = match editor.mode {
            Mode::Note => {
                let text = window.text_system();
                let font = text.resolve_font(&typography.text);
                let sample: Pixels = SAMPLE
                    .chars()
                    .map(|c| text.layout_width(font, typography.size, c))
                    .fold(px(0.), |a, b| a + b);
                let character = sample / SAMPLE.len() as f32;
                let longest = character * typography.line_length;
                let margin = (available / 12.).clamp(SIDE_MARGIN.start, SIDE_MARGIN.end);
                (
                    (available - margin * 2.).min(longest).max(character * 8.),
                    typography.line_height,
                    (view.height / 10.)
                        .clamp(TOP_MARGIN.start, TOP_MARGIN.end)
                        .round(),
                )
            }
            Mode::Field => {
                let style = window.text_style();
                typography.text = style.font();
                typography.size = style.font_size.to_pixels(window.rem_size());
                (available, window.line_height(), px(0.))
            }
        };
        let text = window.text_system();
        let font = text.resolve_font(&typography.text);
        let code = text.resolve_font(&typography.code);
        let size = typography.size;
        let rise = (text.ascent(font, size) - text.descent(font, size).abs()) / 2.;
        let code_scale = code_scale(text.x_height(font, size), text.x_height(code, size));
        Self {
            typography,
            theme,
            mode: editor.mode,
            width,
            line_height,
            top_margin,
            rise,
            code_scale,
        }
    }

    pub fn line(&self, editor: &Editor, number: usize, window: &Window) -> Rc<Line> {
        let range = editor.buffer.line_range(number);
        let text = SharedString::from(editor.buffer.slice(range.clone()).into_owned());
        let runs = self.runs(editor, range.clone());
        // With its line break, or a blank line in a block of code has no style.
        let spans = editor.highlights.in_range(range.start..range.end + 1);
        let setting = setting(spans.iter().map(|span| span.style));
        let marker = if self.mode == Mode::Note && !setting.block {
            marker_len(&text)
        } else {
            0
        };
        Rc::new(self.shape(number, range.start, text, &runs, setting, marker, window))
    }

    #[expect(clippy::too_many_arguments)]
    fn shape(
        &self,
        number: usize,
        start: usize,
        text: SharedString,
        runs: &[TextRun],
        setting: Setting,
        marker: usize,
        window: &Window,
    ) -> Line {
        let words = self.typography.size * setting.scale;
        let sizes = Sizes {
            words,
            code: if setting.block {
                words
            } else {
                words * self.code_scale
            },
            code_family: self.typography.code.family.clone(),
        };
        let part = |text: SharedString, runs: &[TextRun], wrap: Option<Pixels>| {
            Part::shape(text, runs, &sizes, wrap, window)
        };
        // Larger text gets the same space between its rows, not more of it.
        let row_height = if setting.block {
            self.line_height * setting.scale
        } else {
            self.line_height + words - self.typography.size
        };
        let row_height = row_height.round();
        let wrap = (self.mode == Mode::Note).then_some(self.width);
        if marker > 0 {
            let (before, after) = split(runs, marker);
            let shaped = part(text[..marker].to_owned().into(), &before, None);
            let indent = shaped.layout.width;
            // Deep in a narrow window, words need the room more.
            if indent <= self.width / 2. {
                let words = text[marker..].to_owned().into();
                let words = part(words, &after, Some(self.width - indent));
                return Line::new(
                    number,
                    start,
                    text,
                    setting,
                    row_height,
                    Some(shaped),
                    words,
                );
            }
        }
        let words = part(text.clone(), runs, wrap);
        Line::new(number, start, text, setting, row_height, None, words)
    }

    fn placeholder(&self, text: &SharedString, _: &App, window: &Window) -> Option<Line> {
        let run = self.run(text.len(), markdown::Style::PLAIN, self.theme.faint);
        let plain = setting([].into_iter());
        Some(self.shape(0, 0, text.clone(), &[run], plain, 0, window))
    }

    fn run(&self, len: usize, style: markdown::Style, color: Hsla) -> TextRun {
        use markdown::Style as S;
        let mut font = if style.has(S::CODE) {
            self.typography.code.clone()
        } else {
            self.typography.text.clone()
        };
        if style.has(S::STRONG) || style.has(S::HEADING) {
            font.weight = FontWeight::BOLD;
        }
        if style.has(S::EMPHASIS) {
            font.style = FontStyle::Italic;
        }
        TextRun {
            len,
            font,
            color,
            background_color: None,
            underline: None,
            strikethrough: style.has(S::STRIKE).then_some(StrikethroughStyle {
                thickness: px(1.),
                color: None,
            }),
        }
    }

    fn color(&self, style: markdown::Style) -> Hsla {
        use markdown::Style as S;
        if style.has(S::SYNTAX) {
            self.theme.faint
        } else if style.has(S::LINK) {
            self.theme.accent
        } else if style.has(S::CODE) || style.has(S::QUOTE) {
            self.theme.soft
        } else if style.has(S::HEADING) {
            self.theme.heading
        } else {
            self.theme.ink
        }
    }

    fn runs(&self, editor: &Editor, line: Range<usize>) -> Vec<TextRun> {
        let mut runs = Vec::new();
        let mut at = line.start;
        let mut push = |range: Range<usize>, style: markdown::Style| {
            if !range.is_empty() {
                runs.push(self.run(range.len(), style, self.color(style)));
            }
        };
        for span in editor.highlights.in_range(line.clone()) {
            // Spans moved along with an edit can end inside a character until
            // the next parse, and a run must not.
            let start = editor.buffer.snap(span.range.start).clamp(at, line.end);
            let end = editor.buffer.snap(span.range.end).clamp(start, line.end);
            push(at..start, markdown::Style::PLAIN);
            push(start..end, span.style);
            at = end;
        }
        push(at..line.end, markdown::Style::PLAIN);
        match &editor.marked {
            Some(marked) => underline(runs, line, marked, self.theme.soft),
            None => runs,
        }
    }
}

/// The size that makes code's small letters as tall as those of the words
/// around it. Never larger than they are: a font drawn small is meant to be.
fn code_scale(text: Pixels, code: Pixels) -> f32 {
    if text > px(0.) && code > px(0.) {
        (text / code).clamp(0.75, 1.)
    } else {
        1.
    }
}

fn setting(styles: impl Iterator<Item = markdown::Style>) -> Setting {
    use markdown::Style as S;
    let mut setting = Setting {
        scale: 1.,
        block: false,
    };
    for style in styles {
        if style.has(S::BLOCK) {
            return Setting {
                scale: BLOCK_SCALE,
                block: true,
            };
        }
        for (level, scale) in HEADINGS {
            if style.has(level) {
                setting.scale = scale;
            }
        }
    }
    setting
}

/// The length of what comes before a line's words: spaces, quote marks, a list
/// marker, a task box. From the text alone, so it holds still while a large note
/// is parsed again.
pub fn marker_len(text: &str) -> usize {
    let blank = |text: &str| text.len() - text.trim_start_matches([' ', '\t']).len();
    let mut at = blank(text);
    while text[at..].starts_with('>') {
        at += 1;
        at += blank(&text[at..]);
    }
    let rest = &text[at..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let marker = match rest.as_bytes().get(digits) {
        Some(b'-' | b'*' | b'+') if digits == 0 => 1,
        Some(b'.' | b')') if (1..=9).contains(&digits) => digits + 1,
        _ => 0,
    };
    if marker > 0 && blank(&rest[marker..]) > 0 {
        at += marker + blank(&rest[marker..]);
        for task in ["[ ] ", "[x] ", "[X] "] {
            if text[at..].starts_with(task) {
                at += task.len();
            }
        }
    }
    // A mark drawn over the last space belongs to it.
    let whole = text
        .grapheme_indices(true)
        .map(|(ix, _)| ix)
        .take_while(|ix| *ix <= at)
        .last()
        .unwrap_or(0);
    if whole == at && at < text.len() {
        at
    } else {
        0
    }
}

fn split(runs: &[TextRun], at: usize) -> (Vec<TextRun>, Vec<TextRun>) {
    let (mut before, mut after) = (Vec::new(), Vec::new());
    let mut start = 0;
    for run in runs {
        let first = at.saturating_sub(start).min(run.len);
        for (len, side) in [(first, &mut before), (run.len - first, &mut after)] {
            if len > 0 {
                side.push(TextRun { len, ..run.clone() });
            }
        }
        start += run.len;
    }
    (before, after)
}

/// Underlines text an input method is still composing.
fn underline(
    runs: Vec<TextRun>,
    line: Range<usize>,
    marked: &Range<usize>,
    color: Hsla,
) -> Vec<TextRun> {
    let mut out = Vec::with_capacity(runs.len() + 2);
    let mut at = line.start;
    for run in runs {
        let end = at + run.len;
        let from = marked.start.clamp(at, end);
        let to = marked.end.clamp(from, end);
        for (range, inside) in [(at..from, false), (from..to, true), (to..end, false)] {
            if !range.is_empty() {
                out.push(TextRun {
                    len: range.len(),
                    underline: inside.then_some(UnderlineStyle {
                        thickness: px(1.),
                        color: Some(color),
                        wavy: false,
                    }),
                    ..run.clone()
                });
            }
        }
        at = end;
    }
    out
}

/// A caret as tall as the letters, not as tall as the line spacing.
fn trim_caret(caret: Bounds<Pixels>, shaper: &Shaper) -> Bounds<Pixels> {
    let height =
        caret.size.height * (shaper.typography.size * CARET_HEIGHT / shaper.line_height).min(1.);
    let mut caret = caret;
    caret.origin.y += (caret.size.height - height) / 2.;
    caret.origin.x -= px(1.);
    caret.size.height = height;
    caret
}

fn selection_bounds(editor: &Editor, frame: &Frame) -> Vec<Bounds<Pixels>> {
    let range = editor.selection.range();
    if range.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (top, line) in &frame.lines {
        if range.start > line.end() || range.end < line.start {
            continue;
        }
        let height = line.row_height;
        for row in 0..line.rows.len() {
            let Some(span) = line.span_in_row(&range, row) else {
                continue;
            };
            let last = row + 1 == line.rows.len();
            // Show that the line break itself is selected.
            let end = if last && range.end > line.end() {
                span.end + frame.line_height * 0.25
            } else {
                span.end
            };
            if end > span.start {
                out.push(Bounds::from_corners(
                    point(frame.left + span.start, *top + height * row as f32),
                    point(frame.left + end, *top + height * (row + 1) as f32),
                ));
            }
        }
    }
    out
}

/// A hint of where you are. It counts lines, since the height of text that was
/// never shaped isn't known.
fn scrollbar(
    editor: &Editor,
    frame: &Frame,
    margin: Pixels,
    view: Pixels,
) -> Option<Bounds<Pixels>> {
    if editor.mode == Mode::Field || !editor.scrollbar_shown {
        return None;
    }
    let total = editor.buffer.line_count() as f32;
    let first = frame.lines.first()?;
    let into = ((frame.bounds.top() - first.0) / first.1.height()).clamp(0., 1.);
    let shown = frame.lines.len() as f32;
    if editor.scroll.line == 0 && shown >= total && editor.scroll.offset <= -margin {
        return None;
    }
    let track = view - px(8.);
    let height = (track * (shown / total)).max(px(28.)).min(track);
    let progress = ((editor.scroll.line as f32 + into) / (total - 1.).max(1.)).clamp(0., 1.);
    Some(Bounds::new(
        point(
            frame.bounds.right() - SCROLLBAR_WIDTH - px(3.),
            frame.bounds.top() + px(4.) + (track - height) * progress,
        ),
        size(SCROLLBAR_WIDTH, height),
    ))
}

/// Describes the rows on screen to a screen reader.
pub fn describe(
    frame: &Frame,
    selection: notanib_core::Selection,
    upstream: bool,
    builder: &mut A11ySubtreeBuilder,
) {
    let mut anchor = None;
    let mut focus = None;
    for (place, (top, line)) in frame.lines.iter().enumerate() {
        let height = line.row_height;
        for (ix, row) in line.rows.iter().enumerate() {
            let last = ix + 1 == line.rows.len();
            let id = builder.synthetic_node_id((line.number, ix));
            frame.nodes.borrow_mut().insert(id, (place, ix));
            let mut node = accesskit::Node::new(Role::TextRun);
            let mut value = line.text[row.range.clone()].to_owned();
            if last {
                value.push('\n');
            }
            let lengths: Vec<u8> = value
                .graphemes(true)
                .map(|g| u8::try_from(g.len()).unwrap_or(u8::MAX))
                .collect();
            let words: Vec<u8> = value
                .split_word_bound_indices()
                .filter(|(_, word)| !word.trim().is_empty())
                .map_while(|(at, _)| u8::try_from(value[..at].graphemes(true).count()).ok())
                .collect();
            for (offset, found) in [
                (selection.anchor, &mut anchor),
                (selection.head, &mut focus),
            ] {
                let here = (line.start + row.range.start..=line.start + row.range.end)
                    .contains(&offset)
                    && line.row_of(offset, upstream) == ix;
                if here {
                    let text = &value[..offset - line.start - row.range.start];
                    *found = Some(accesskit::TextPosition {
                        node: id,
                        character_index: text.graphemes(true).count(),
                    });
                }
            }
            node.set_value(value);
            node.set_character_lengths(lengths);
            node.set_word_starts(words);
            let y = f64::from(f32::from(*top + height * ix as f32));
            let x = f64::from(f32::from(frame.left));
            node.set_bounds(accesskit::Rect {
                x0: x,
                y0: y,
                x1: x + f64::from(f32::from(frame.width)),
                y1: y + f64::from(f32::from(height)),
            });
            builder.push_child(id, node);
        }
    }
    if let (Some(anchor), Some(focus)) = (anchor, focus) {
        builder
            .parent_node()
            .set_text_selection(accesskit::TextSelection { anchor, focus });
    }
}
