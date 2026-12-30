//! Draws the note: only the lines on screen are ever shaped.

use super::layout::{Cell, Formatted, Grid, Line, Setting, Sign};
use super::part::{Part, Parts, Shift, Sizes};
use super::picture::{self, Look};
use super::{Editor, Mode, past};
use crate::config::Typography;
use crate::motion;
use crate::theme::{Theme, blend};
use gpui::{
    A11ySubtreeBuilder, AnyElement, App, AvailableSpace, Bounds, ContentMask, CursorStyle,
    DispatchPhase, Element, ElementId, ElementInputHandler, Entity, FontFeatures, FontStyle,
    FontWeight, GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, PathBuilder, Pixels,
    Role, ScrollEvent, SharedString, Size, StrikethroughStyle, Style, TextRun, UnderlineStyle,
    Window, accesskit, fill, point, px, relative, size,
};
use notanib_core::formatted::{Gone, Hidden, LineKind, LineView, Mark};
use notanib_core::markdown;
use notanib_core::templates;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

// How the page is set. The writer's own choices, the fonts, the size, the line
// height and the line length, are in config.rs.

/// Beside the text, when the window is too narrow for the longest line. The
/// least still holds a ribbon.
const SIDE_MARGIN: Range<Pixels> = px(48.)..px(72.);
/// Above the first line, and the same with nothing but the page on screen.
const TOP_MARGIN: Pixels = px(32.);
const QUIET_TOP_MARGIN: Pixels = px(62.);
/// Headings next to ordinary text, and the space above them next to a row of
/// it. Size and space tell them, never weight, and all but the title lean.
const HEADINGS: [(markdown::Style, f32, f32); 4] = [
    (markdown::Style::LEVEL_1, 1.7, 0.8),
    (markdown::Style::LEVEL_2, 1.4, 0.8),
    (markdown::Style::LEVEL_3, 1.15, 0.45),
    (markdown::Style::HEADING, 1., 0.3),
];
/// Their sizes on paper, where the third is bold instead.
const PRINTED_HEADINGS: [f32; 4] = [22. / 11.5, 17. / 11.5, 1., 1.];
/// How far in a quote stands on paper, with its line at the edge.
pub const PRINTED_QUOTE: Pixels = px(26.);
/// The size of code and of tables on paper, next to the words around them.
const PRINTED_CODE: f32 = 9.5 / 11.5;
const PRINTED_TABLE: f32 = 10.5 / 11.5;
/// A row of code on paper, next to an ordinary one.
const PRINTED_CODE_ROW: f32 = 15. / 17.;
/// Around code on paper, whose ground is as wide as the words.
pub const PRINTED_EDGE: Pixels = px(19.4);
/// How much closer letters stand in the two largest, next to their size.
const TIGHT: [(f32, f32); 2] = [(HEADINGS[0].1, 0.045), (HEADINGS[1].1, 0.015)];
/// Space next to a row of ordinary text: under the title, taken off a blank
/// line, taken off one under a lower heading, and between the items of a list.
const UNDER_TITLE: f32 = 0.55;
const BLANK: f32 = 0.2;
const BLANK_UNDER_HEADING: f32 = 0.45;
const ITEM: f32 = 0.19;
/// A block of code next to ordinary text, its rows as well as its letters.
/// Inline code is not set by this: see code_scale.
pub const BLOCK_SCALE: f32 = 0.88;
/// How far the ground behind a block of code reaches past its text.
const CODE_EDGE: Size<Pixels> = size(px(16.), px(4.));
const CODE_CORNER: Pixels = px(6.);
/// The line beside a quote, and how far it stands from the text.
const QUOTE_LINE: Pixels = px(2.);
const QUOTE_GAP: Pixels = px(14.);
/// In the formatted view, next to the size of the words: how far each list
/// stands in from what it is in, and how far its marks stand from its words.
const LIST_STEP: f32 = 1.35;
pub const LIST_GAP: f32 = 0.5;
/// The lines around a block of code when they have nothing to say, next to a
/// row of it.
const FENCE: f32 = 0.45;
/// In a table: around the words of a cell, and the least a column takes, next to
/// the size of the words.
pub const CELL_EDGE: Size<Pixels> = size(px(12.), px(6.));
const COLUMN: f32 = 4.;
/// The columns of a longer table are as wide as its first rows need.
const MEASURED: usize = 60;
/// Above and below a picture, and the most of the window's height it takes.
const PICTURE_EDGE: Pixels = px(6.);
const PICTURE_CORNER: Pixels = px(4.);
const PICTURE_HEIGHT: f32 = 0.75;
/// The tallest box around the name of a picture that isn't shown, next to a row.
const PICTURE_NAME: f32 = 1.7;
/// Ordinary words, for measuring how wide a character is.
const SAMPLE: &str = "the rain had stopped by the time we came to the old house on the hill";
/// The caret next to the letters.
const CARET_HEIGHT: f32 = 1.13;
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
    /// The size of ordinary text.
    em: Pixels,
    /// The lines on screen, each with its top edge in the window.
    pub lines: Vec<(Pixels, Rc<Line>)>,
    /// The note's last line is one of them.
    pub ends: bool,
    /// The caret in ordinary text. It is as tall as the letters beside it.
    caret_height: Pixels,
    pub scrollbar: Option<Bounds<Pixels>>,
    /// How strong that is.
    bar: f32,
    /// The line whose box is changing, and how far it has.
    ticked: Option<(usize, f32)>,
    /// The line across the page or the table that was just made, by its line, and
    /// how far it is drawn.
    drawn: Option<(usize, f32)>,
    /// How a screen reader knows each row: its line's place above, and its own.
    pub nodes: RefCell<HashMap<accesskit::NodeId, (usize, usize)>>,
}

impl Frame {
    /// The line and row nearest to a point in the window.
    fn row_at(&self, position: gpui::Point<Pixels>) -> Option<(&Rc<Line>, usize)> {
        let y = position.y;
        let (top, line) = self
            .lines
            .iter()
            .rev()
            .find(|(top, _)| *top <= y)
            .or(self.lines.first())?;
        Some((line, line.row_at(position.x - self.left, y - *top)))
    }

    pub fn offset_at(&self, position: gpui::Point<Pixels>) -> Option<(usize, bool)> {
        // Above the first line is the start of the note, and below the last its end.
        if let Some((top, line)) = self.lines.first()
            && line.number == 0
            && position.y < *top
        {
            return Some((0, false));
        }
        if let Some((top, line)) = self.lines.last()
            && self.ends
            && position.y > *top + line.height()
        {
            return Some((line.end(), false));
        }
        let (line, row) = self.row_at(position)?;
        Some(line.offset_at(row, position.x - self.left))
    }

    pub fn character_at(&self, position: gpui::Point<Pixels>) -> Option<usize> {
        let (line, row) = self.row_at(position)?;
        Some(line.character_at(row, position.x - self.left))
    }

    /// Whether a point is over the words of a row, not beside or below them.
    pub fn is_on_words(&self, position: gpui::Point<Pixels>) -> bool {
        let Some((top, line)) = self.lines.iter().rev().find(|(top, _)| *top <= position.y) else {
            return false;
        };
        let x = position.x - self.left;
        let places = line.places(line.row_at(x, position.y - *top));
        position.y < *top + line.height()
            && places.first().is_some_and(|first| *first <= x)
            && places.last().is_some_and(|last| x < *last)
    }

    /// The line whose marks are at a point, before its words.
    pub fn marks_at(&self, position: gpui::Point<Pixels>) -> Option<usize> {
        let (line, _) = self.row_at(position)?;
        let marked = line.formatted.is_some() && line.marker.is_some();
        (marked && position.x < self.left + line.indent).then_some(line.number)
    }

    /// Where in the text a screen reader's position is.
    pub fn offset_of(&self, at: &accesskit::TextPosition) -> Option<(usize, bool)> {
        let (line, row) = *self.nodes.borrow().get(&at.node)?;
        let line = &self.lines.get(line)?.1;
        // In the marks before the words, which only a reader sees.
        let Some(range) = line.rows.get(row).map(|row| row.range.clone()) else {
            return Some((line.offset_after(0, 0), false));
        };
        let text = line.shown(row);
        let into = text
            .grapheme_indices(true)
            .nth(at.character_index)
            .map_or(text.len(), |(ix, _)| ix);
        let offset = line.offset_after(into, row);
        let upstream = into == text.len() && !line.rows[row].ends;
        debug_assert!(offset <= line.start + range.end);
        Some((offset, upstream))
    }

    /// The box of a task on a line, and the line's number.
    fn boxes(&self) -> impl Iterator<Item = (Bounds<Pixels>, usize)> + '_ {
        self.lines.iter().filter_map(|(top, line)| {
            let formatted = line.formatted.as_ref()?;
            let Some(Sign::Task(_)) = formatted.sign else {
                return None;
            };
            let origin = point(self.left, *top + line.lead);
            Some((self.sign_bounds(line, origin), line.number))
        })
    }

    /// The task whose box is at a point.
    pub fn task_at(&self, position: gpui::Point<Pixels>) -> Option<usize> {
        self.boxes()
            .find(|(bounds, _)| bounds.dilate(px(5.)).contains(&position))
            .map(|(_, number)| number)
    }

    /// The square that a line's sign is drawn in, beside its words.
    fn sign_bounds(&self, line: &Line, origin: gpui::Point<Pixels>) -> Bounds<Pixels> {
        sign_bounds(line, origin, self.em, self.rise)
    }

    /// The first row below `y`: where it starts, and its top.
    pub fn first_row(&self, y: Pixels) -> Option<(usize, bool, Pixels)> {
        self.lines.iter().find_map(|(top, line)| {
            let row = (0..line.rows.len()).find(|row| *top + line.top_of(*row) >= y)?;
            let start = line.start + line.rows[row].range.start;
            Some((start, false, *top + line.top_of(row)))
        })
    }

    pub fn caret_bounds(&self, offset: usize, upstream: bool) -> Option<Bounds<Pixels>> {
        let (top, line) = self
            .lines
            .iter()
            .find(|(_, line)| (line.start..=line.end()).contains(&offset))?;
        let row = line.row_of(offset, upstream);
        let height = line.row_height;
        Some(Bounds::new(
            point(self.left + line.x_of(offset, row), *top + line.top_of(row)),
            size(CARET_WIDTH, height),
        ))
    }

    /// The caret as it is drawn: as tall as the letters it stands among, not as
    /// tall as their row.
    pub fn caret(&self, offset: usize, upstream: bool) -> Option<Bounds<Pixels>> {
        let mut caret = self.caret_bounds(offset, upstream)?;
        let (_, line) = self.lines.iter().find(|(_, line)| offset <= line.end())?;
        let height = (self.caret_height * line.setting.scale).min(caret.size.height);
        caret.origin.y += (caret.size.height - height) / 2.;
        let row = line.row_of(offset, upstream);
        if let Some(Sign::Picture(_)) = line.formatted.as_ref().and_then(|line| line.sign) {
            // It has a line around it instead.
            return None;
        }
        let after = line.x_of(offset, row) > px(0.) && offset == line.end();
        // Between two letters it stands in the middle. After the last one it
        // has the room to stand clear of it.
        caret.origin.x += if after {
            CARET_WIDTH
        } else {
            -CARET_WIDTH / 2.
        };
        caret.size.height = height;
        Some(caret)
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

/// How tall the line that a template has over it is.
const TIP_HEIGHT: Pixels = px(22.);

pub struct Prepaint {
    frame: Rc<Frame>,
    hitbox: Hitbox,
    boxes: Vec<Hitbox>,
    /// Under the links to notes that aren't there.
    gone: Vec<Bounds<Pixels>>,
    /// Under the link that the pointer is on, how strong, and whether it is one
    /// of those.
    strong: Vec<(Bounds<Pixels>, f32, bool)>,
    selection: Vec<Bounds<Pixels>>,
    /// Words with a colour behind them.
    lit: Vec<Bounds<Pixels>>,
    /// What a template has filled in.
    fields: Vec<Bounds<Pixels>>,
    /// What it says over the first line.
    tip: Option<gpui::ShapedLine>,
    /// The caret, or the selection, is at this picture.
    chosen: Option<usize>,
    /// Words that were looked for, and whether they are the selected ones.
    found: Vec<(Vec<Bounds<Pixels>>, bool)>,
    caret: Option<Bounds<Pixels>>,
    placeholder: Option<Line>,
    /// Words that are only in this version, and those that just came back.
    tinted: Vec<Bounds<Pixels>>,
    landed: (Vec<Bounds<Pixels>>, f32),
    /// What there is to do about its paragraphs.
    offers: Vec<AnyElement>,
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
        let mut prepaint = self.editor.update(cx, |editor, cx| {
            editor.follow_landed(window, cx);
            editor.follow_flash(window, cx);
            editor.air_now = editor.air.now(window, cx);
            editor.follow_tick(window, cx);
            editor.follow_pictures(window, cx);
            let bar = editor.scrollbar_shown || editor.grab.is_some();
            editor.bar.go(if bar { 1. } else { 0. }, motion::HOVER, cx);
            editor.bar_now = editor.bar.now(window, cx);
            let strong = editor.strong_link();
            editor.lines.follow(strong, motion::HOVER, window, cx);
            let shaper = Shaper::new(editor, bounds.size, window, cx);
            let view = bounds.size.height;
            editor.place_scroll(&shaper, view, window, cx);

            let left = bounds.left() + shaper.left;
            let mut lines = Vec::new();
            // On a whole pixel of the screen. Between two, words, headings and the
            // caret would each round their own way, and shake as they scroll.
            let mut top = bounds.top() - window.pixel_snap(editor.scroll.offset);
            let count = editor.buffer.line_count();
            for number in editor.scroll.line..count {
                if top >= bounds.bottom() {
                    break;
                }
                let line = shaper.line(editor, number, window);
                let height = line.height() + editor.room_after(number, &shaper, window, cx);
                lines.push((top, line));
                top += height;
            }
            let ends = lines
                .last()
                .is_some_and(|(_, line)| line.number + 1 == count);
            let scrollbar = scrollbar(editor, &lines, &shaper, bounds);
            let frame = Rc::new(Frame {
                ends,
                caret_height: shaper.typography.size * CARET_HEIGHT,
                scrollbar,
                bounds,
                left,
                width: shaper.width,
                line_height: shaper.line_height,
                rise: shaper.rise,
                em: shaper.typography.size,
                lines,
                nodes: RefCell::default(),
                bar: editor.bar_now,
                ticked: editor.ticked.as_ref().map(|it| (it.line, it.now)),
                drawn: editor.drawn.as_ref().map(|it| (it.line, it.now)),
            });

            let found = found_bounds(editor, &frame);
            // A selected place has its own look, with or without the keyboard.
            let selection = if found.iter().any(|(_, selected)| *selected) {
                Vec::new()
            } else {
                bounds_of(&editor.selection.range(), &frame)
            };
            let focused = editor.has_keyboard(window);
            let caret =
                (focused && !editor.is_past() && editor.caret_shown && editor.selection.is_empty())
                    .then(|| frame.caret(editor.selection.head, editor.upstream))
                    .flatten();
            editor.caret_bottom = frame
                .caret_bounds(editor.selection.head, editor.upstream)
                .map(|caret| caret.bottom() - bounds.top());
            let placeholder = (editor.buffer.is_empty() && !editor.placeholder.is_empty())
                .then(|| shaper.placeholder(&editor.placeholder, cx, window))
                .flatten();
            editor.parts.end_frame();
            editor.read_pictures(window, cx);
            let lit = lit_bounds(editor, &frame);
            let (tinted, landed) = tinted_bounds(editor, &frame);
            let landed = match &editor.flash {
                Some(flash) => (words_bounds(&flash.range, &frame), flash.now),
                None => landed,
            };
            let fields = field_bounds(editor, &frame);
            let tip = (!editor.tip.is_empty()).then(|| shaper.tip(&editor.tip, window));
            let links = editor.links_on(&frame);
            let foot = shaper.foot(window);
            let gone = links.iter().filter(|(_, gone)| *gone);
            let gone = gone.flat_map(|(words, _)| lines_under(words, &frame, foot));
            let gone = gone.collect();
            let strong = editor.lines.each().flat_map(|(words, part)| {
                let gone = links.iter().any(|(it, gone)| it == words && *gone);
                let lines = lines_under(words, &frame, foot).into_iter();
                lines.map(move |line| (line, part, gone))
            });
            let strong = strong.collect();
            let words = links.iter().flat_map(|(words, _)| bounds_of(words, &frame));
            let words: Vec<_> = words.collect();
            let chosen = editor
                .is_formatted()
                .then(|| editor.buffer.line_of(editor.selection.head))
                .filter(|_| !editor.is_past());
            *editor.frame.borrow_mut() = Some(frame.clone());
            editor.tell_reading(cx);
            let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
            let boxes = frame
                .boxes()
                .map(|(bounds, _)| {
                    window.insert_hitbox(bounds.dilate(px(5.)), HitboxBehavior::Normal)
                })
                .collect::<Vec<_>>();
            let links = words
                .into_iter()
                .map(|bounds| window.insert_hitbox(bounds, HitboxBehavior::Normal));
            let boxes = boxes.into_iter().chain(links).collect();
            Prepaint {
                hitbox,
                boxes,
                gone,
                strong,
                frame,
                selection,
                lit,
                fields,
                tip,
                chosen,
                found,
                caret,
                placeholder,
                tinted,
                landed,
                offers: Vec::new(),
            }
        });
        // Over the page, so that they have the pointer first.
        prepaint.offers = self.offers(&prepaint.frame, window, cx);
        prepaint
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
        for hitbox in &prepaint.boxes {
            window.set_cursor_style(CursorStyle::PointingHand, hitbox);
        }

        let note = self.editor.read(cx).mode == Mode::Note;
        let active = self.editor.read(cx).has_keyboard(window);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            let color = if active {
                theme.selection
            } else {
                theme.selection_idle
            };
            // Over the words with a tint it has to show as well.
            let color = if self.editor.read(cx).is_past() {
                blend(color, theme.soft, 0.22)
            } else {
                color
            };
            let frame = &prepaint.frame;
            let code = |line: &Line| line.setting.block;
            for (top, bottom) in stretches(&frame.lines, code) {
                let ground = Bounds::from_corners(
                    point(frame.left - CODE_EDGE.width, top - CODE_EDGE.height),
                    point(
                        frame.left + frame.width + CODE_EDGE.width,
                        bottom + CODE_EDGE.height,
                    ),
                );
                window.paint_quad(outlined(ground, theme.list, CODE_CORNER, theme.edge));
            }
            let deepest = frame.lines.iter().map(|(_, line)| line.setting.quote);
            for level in 0..deepest.max().unwrap_or(0) {
                let quote = move |line: &Line| line.setting.quote > level;
                let boxed = move |line: &Line| quote(line) && line.setting.boxed && level == 0;
                let boxes: Vec<_> = stretches(&frame.lines, boxed).collect();
                for (top, bottom) in stretches(&frame.lines, quote) {
                    let left = frame.left + QUOTE_GAP * (level as f32 - 1.);
                    let line = Bounds::from_corners(
                        point(left, top + QUOTE_GAP / 4.),
                        point(left + QUOTE_LINE, bottom - QUOTE_GAP / 4.),
                    );
                    let color = theme.edge.unwrap_or(theme.row);
                    window.paint_quad(fill(line, color).corner_radii(QUOTE_LINE / 2.));
                }
                for (top, bottom) in boxes {
                    let left = frame.left - QUOTE_GAP;
                    let line = Bounds::from_corners(
                        point(left, top + QUOTE_GAP / 4.),
                        point(left + QUOTE_LINE, bottom - QUOTE_GAP / 4.),
                    );
                    window.paint_quad(fill(line, theme.accent).corner_radii(QUOTE_LINE / 2.));
                }
            }
            paint_grids(frame, theme, window);
            for bounds in &prepaint.fields {
                window.paint_quad(fill(*bounds, theme.selection).corner_radii(px(6.)));
            }
            for bounds in &prepaint.lit {
                window.paint_quad(fill(*bounds, theme.accent.opacity(0.18)).corner_radii(px(3.)));
            }
            for bounds in &prepaint.tinted {
                let bounds = bounds.extend(gpui::Edges {
                    left: px(2.),
                    right: px(2.),
                    ..Default::default()
                });
                window.paint_quad(outlined(bounds, theme.selection, px(3.), theme.edge));
            }
            let (landed, part) = &prepaint.landed;
            for bounds in landed {
                let color = theme.selection.opacity(*part);
                window.paint_quad(fill(*bounds, color).corner_radii(px(3.)));
            }
            for bounds in prepaint.found.iter().flat_map(|(bounds, _)| bounds) {
                window.paint_quad(fill(*bounds, theme.selection).corner_radii(px(2.)));
            }
            for bounds in &prepaint.selection {
                window.paint_quad(fill(*bounds, color));
                if let Some(edge) = theme.edge {
                    let mut line = *bounds;
                    line.origin.y = line.bottom() - px(2.);
                    line.size.height = px(2.);
                    window.paint_quad(fill(line, edge));
                }
            }
            // Which of them it is has to show even while the find bar has the
            // keyboard, and not by colour alone.
            for (bounds, selected) in &prepaint.found {
                if !selected && theme.edge.is_none() {
                    continue;
                }
                for bounds in bounds {
                    let height = if *selected { px(2.) } else { px(1.) };
                    let mut line = *bounds;
                    line.origin.y = line.bottom() - height;
                    line.size.height = height;
                    window.paint_quad(fill(line, theme.accent));
                }
            }
            if let Some((tip, (top, _))) = prepaint.tip.as_ref().zip(frame.lines.first()) {
                // The first line may be scrolled away, and then so is this.
                if frame.lines[0].1.number == 0 {
                    let origin = point(frame.left, *top - TIP_HEIGHT - px(8.));
                    let _ = tip.paint(origin, TIP_HEIGHT, gpui::TextAlign::Left, None, window, cx);
                }
            }
            if let Some(line) = &prepaint.placeholder {
                let origin = point(frame.left, frame.lines.first().map_or(px(0.), |l| l.0));
                paint_line(line, origin, frame, window, cx);
            }
            for (top, line) in &frame.lines {
                if line.formatted.is_some() {
                    let chosen = active && prepaint.chosen == Some(line.number);
                    let origin = point(frame.left, *top + line.lead);
                    paint_picture(&self.editor, line, origin, chosen, window, cx);
                }
                paint_line(line, point(frame.left, *top), frame, window, cx);
            }
            for line in &prepaint.gone {
                paint_dashes(*line, theme.soft.opacity(0.6), window);
            }
            for (line, part, gone) in &prepaint.strong {
                if *gone {
                    paint_dashes(*line, theme.soft.opacity(*part), window);
                } else {
                    window.paint_quad(fill(*line, theme.accent.opacity(*part)));
                }
            }
            if let Some(caret) = prepaint.caret {
                let color = if note { theme.accent } else { theme.ink };
                window.paint_quad(fill(caret, color).corner_radii(px(1.)));
            }
            if let Some(bar) = prepaint.frame.scrollbar {
                let color = theme.scrollbar.opacity(frame.bar);
                window.paint_quad(fill(bar, color).corner_radii(SCROLLBAR_WIDTH / 2.));
            }
            for offer in &mut prepaint.offers {
                offer.paint(window, cx);
            }
        });

        self.listen(prepaint.hitbox.clone(), window);
    }
}

impl EditorElement {
    /// What stands beside or under paragraphs, each in its place.
    fn offers(&self, frame: &Frame, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
        let editor = self.editor.read(cx);
        let Some(draw) = editor.offers() else {
            return Vec::new();
        };
        let mut places = Vec::new();
        for (top, line) in &frame.lines {
            for (id, under) in editor.offers_on(line.number) {
                places.push(if under {
                    let y = *top + line.height() + past::UNDER_GAP;
                    (id, point(frame.left, y))
                } else {
                    let y = *top + line.lead + (line.row_height - past::OFFER) / 2.;
                    (id, point(frame.left + frame.width + past::OFFER_GAP, y))
                });
            }
        }
        let mask = ContentMask {
            bounds: frame.bounds,
        };
        window.with_content_mask(Some(mask), |window| {
            let offer = |(id, at)| {
                let mut el = draw(id, window, cx);
                let room = gpui::size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
                el.prepaint_as_root(at, room, window, cx);
                el
            };
            places.into_iter().map(offer).collect()
        })
    }
}

/// See [`Frame::sign_bounds`]. `em` is the size of ordinary text and `rise` how
/// far below the middle of its row it stands.
pub fn sign_bounds(
    line: &Line,
    origin: gpui::Point<Pixels>,
    em: Pixels,
    rise: Pixels,
) -> Bounds<Pixels> {
    let side = (em * 0.86).round();
    let baseline = line.row_height / 2. + rise * line.setting.scale;
    // Level with the middle of a capital letter.
    let middle = baseline - em * 0.35;
    let right = origin.x + line.indent - em * LIST_GAP;
    Bounds::new(
        point(right - side, (origin.y + middle - side / 2.).round()),
        size(side, side),
    )
}

/// The square around a list's bullet.
pub fn bullet_bounds(
    line: &Line,
    origin: gpui::Point<Pixels>,
    em: Pixels,
    rise: Pixels,
) -> Bounds<Pixels> {
    let side = em * 0.27;
    let baseline = line.row_height / 2. + rise * line.setting.scale;
    let middle = point(
        origin.x + line.indent - em * 0.815,
        origin.y + baseline - em * 0.225,
    );
    Bounds::new(middle - point(side / 2., side / 2.), size(side, side))
}

/// The tick in a box, as parts of its side.
pub const TICK: [(f32, f32); 3] = [(0.25, 0.53), (0.43, 0.7), (0.75, 0.32)];

/// GPUI's own lines under words are solid or wavy.
fn paint_dashes(line: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    const DASH: Pixels = px(4.);
    const GAP: Pixels = px(3.);
    let mut x = line.left();
    while x < line.right() {
        let dash = Bounds::from_corners(
            point(x, line.top()),
            point((x + DASH).min(line.right()), line.bottom()),
        );
        window.paint_quad(fill(dash, color));
        x += DASH + GAP;
    }
}

/// The top and bottom of each unbroken stretch of lines of one kind.
fn stretches(
    lines: &[(Pixels, Rc<Line>)],
    kind: impl Fn(&Line) -> bool + Clone,
) -> impl Iterator<Item = (Pixels, Pixels)> {
    lines
        .chunk_by({
            let kind = kind.clone();
            move |a, b| kind(&a.1) == kind(&b.1)
        })
        .filter(move |chunk| kind(&chunk[0].1))
        .map(|chunk| {
            let last = &chunk[chunk.len() - 1];
            (chunk[0].0 + chunk[0].1.lead, last.0 + last.1.height())
        })
}

/// The lines around the cells of every table on screen.
fn paint_grids(frame: &Frame, theme: Theme, window: &mut Window) {
    let table = |line: &Line| line.grid.as_ref().map(|grid| grid.table);
    for lines in frame.lines.chunk_by(|a, b| table(&a.1) == table(&b.1)) {
        let (first, last) = (&lines[0], &lines[lines.len() - 1]);
        let Some(grid) = &first.1.grid else { continue };
        let (Some(left), Some(right)) = (grid.edges.first(), grid.edges.last()) else {
            continue;
        };
        // A new one comes up out of the paper.
        let made = frame
            .drawn
            .filter(|(number, _)| (first.1.number..=last.1.number).contains(number));
        let part = made.map_or(1., |(_, part)| part);
        let edge = theme.edge.unwrap_or(theme.line).opacity(part);
        let (left, right) = ((frame.left + *left).round(), (frame.left + *right).round());
        let bottom = last.0 + last.1.height();
        let around = Bounds::from_corners(point(left, first.0), point(right, bottom));
        let head = lines
            .iter()
            .find(|(_, line)| line.grid.as_ref().is_some_and(|grid| grid.row == Some(0)));
        if let Some((top, line)) = head {
            let ground =
                Bounds::from_corners(point(left, *top), point(right, *top + line.height()));
            let mut corners = gpui::Corners::all(px(0.));
            corners.top_left = CODE_CORNER;
            corners.top_right = CODE_CORNER;
            if lines.len() < 3 {
                corners.bottom_left = CODE_CORNER;
                corners.bottom_right = CODE_CORNER;
            }
            window.paint_quad(fill(ground, theme.list.opacity(part)).corner_radii(corners));
        }
        let rows = lines.iter().skip(1);
        for (top, _) in
            rows.filter(|(_, line)| line.grid.as_ref().is_some_and(|grid| grid.row.is_some()))
        {
            let line = Bounds::new(point(left, top.round()), size(right - left, px(1.)));
            window.paint_quad(fill(line, edge));
        }
        for x in &grid.edges[1..grid.edges.len() - 1] {
            let line = Bounds::new(
                point((frame.left + *x).round(), around.top()),
                size(px(1.), around.size.height),
            );
            window.paint_quad(fill(line, edge));
        }
        window.paint_quad(
            fill(around, gpui::transparent_black())
                .corner_radii(CODE_CORNER)
                .border_widths(px(1.))
                .border_color(edge),
        );
    }
}

/// The picture a line consists of, if it does. Its name, if it can't be shown.
fn paint_picture(
    editor: &Entity<Editor>,
    line: &Line,
    origin: gpui::Point<Pixels>,
    chosen: bool,
    window: &mut Window,
    cx: &App,
) {
    let Some(Sign::Picture(size)) = line.formatted.as_ref().and_then(|line| line.sign) else {
        return;
    };
    let theme = Theme::get(cx);
    let editor = editor.read(cx);
    let image = editor
        .picture_on(line.number)
        .and_then(|picture| editor.pictures.image(&picture.address));
    let bounds = Bounds::new(point(origin.x + line.indent, origin.y), size);
    if let Some((image, shows)) = image {
        let corners = gpui::Corners::all(PICTURE_CORNER);
        // While it opens, its foot is still covered. It is never squeezed.
        let own = image.size(0);
        let tall = own.height.0 as f32 / own.width.0.max(1) as f32;
        let whole = gpui::size(size.width, (size.width * tall).max(size.height));
        let whole = Bounds::new(bounds.origin, whole);
        let shown = gpui::ContentMask { bounds };
        let painted = window.with_content_mask(Some(shown), |window| {
            window.paint_image(whole, whole, corners, image, 0, false)
        });
        if let Err(error) = painted {
            log::error!("couldn't draw a picture: {error}");
        }
        if shows < 1. {
            window.paint_quad(fill(bounds, theme.paper.opacity(1. - shows)));
        }
    } else {
        let edge = theme.edge.unwrap_or(theme.line);
        window.paint_quad(outlined(bounds, theme.list, CODE_CORNER, Some(edge)));
    }
    if chosen {
        window.paint_quad(
            fill(bounds.dilate(px(3.)), gpui::transparent_black())
                .corner_radii(PICTURE_CORNER + px(3.))
                .border_widths(px(2.))
                .border_color(theme.accent),
        );
    }
}

fn outlined(bounds: Bounds<Pixels>, color: Hsla, corner: Pixels, edge: Option<Hsla>) -> PaintQuad {
    let ground = fill(bounds, color).corner_radii(corner);
    match edge {
        Some(edge) => ground.border_widths(px(1.)).border_color(edge),
        None => ground,
    }
}

fn paint_line(
    line: &Line,
    origin: gpui::Point<Pixels>,
    frame: &Frame,
    window: &mut Window,
    cx: &mut App,
) {
    let origin = point(origin.x, origin.y + line.lead);
    let height = line.row_height;
    // The font decides where letters stand in a row, not what is typed there,
    // so no character can nudge the words beside it up or down.
    let baseline = height / 2. + frame.rise * line.setting.scale;
    if let Some(marker) = &line.marker {
        let marks = point(origin.x + line.marker_x, origin.y);
        marker.paint(marks, height, baseline, &[], window, cx);
    }
    for (ix, cell) in line.cells.iter().enumerate() {
        let words = point(origin.x + cell.left, origin.y);
        let shifts = line.shifts(ix);
        cell.words
            .paint(words, height, baseline, &shifts, window, cx);
    }
    if line.cells.is_empty() {
        let words = point(origin.x + line.indent, origin.y);
        line.words.paint(words, height, baseline, &[], window, cx);
    }
    if let Some(sign) = line.formatted.as_ref().and_then(|line| line.sign) {
        paint_sign(sign, line, origin, frame, window, cx);
    }
}

/// A line to the end of the column. A new one draws itself.
fn paint_rule(
    line: &Line,
    from: Pixels,
    origin: gpui::Point<Pixels>,
    frame: &Frame,
    window: &mut Window,
    cx: &App,
) {
    let theme = Theme::get(cx);
    let y = (origin.y + line.row_height / 2.).round();
    let made = frame.drawn.filter(|(number, _)| *number == line.number);
    let width = (frame.width - from).max(px(0.)) * made.map_or(1., |(_, part)| part);
    let bounds = Bounds::new(point(origin.x + from, y), size(width, px(1.)));
    // Dark enough to be seen for what it is.
    let color = theme.edge.unwrap_or(blend(theme.paper, theme.ink, 0.38));
    window.paint_quad(fill(bounds, color));
}

fn paint_sign(
    sign: Sign,
    line: &Line,
    origin: gpui::Point<Pixels>,
    frame: &Frame,
    window: &mut Window,
    cx: &App,
) {
    let theme = Theme::get(cx);
    let bounds = frame.sign_bounds(line, origin);
    match sign {
        Sign::Rule => paint_rule(line, line.indent, origin, frame, window, cx),
        // It needs more than this knows. See paint_picture.
        Sign::Picture(_) => {}
        Sign::Bullet(depth) => {
            let dot = bullet_bounds(line, origin, frame.em, frame.rise);
            let side = dot.size.width;
            let quad = match depth {
                1 => fill(dot, theme.accent).corner_radii(side / 2.),
                2 => fill(dot, gpui::transparent_black())
                    .corner_radii(side / 2.)
                    .border_widths(px(1.))
                    .border_color(theme.accent),
                _ => {
                    let dash = Bounds::new(
                        point(dot.left(), dot.center().y - px(0.5)),
                        size(side, px(1.)),
                    );
                    fill(dash, theme.accent)
                }
            };
            window.paint_quad(quad);
        }
        Sign::Task(done) => {
            let corner = frame.em * 0.2;
            let part = frame
                .ticked
                .filter(|(number, _)| *number == line.number)
                .map_or(1., |(_, part)| part);
            let full = if done { part } else { 1. - part };
            if full < 1. {
                let edge = theme.edge.unwrap_or(theme.soft).opacity(1. - full);
                let quad = fill(bounds, gpui::transparent_black())
                    .corner_radii(corner)
                    .border_widths(px(1.5))
                    .border_color(edge);
                window.paint_quad(quad);
            }
            if full <= 0. {
                return;
            }
            window.paint_quad(fill(bounds, theme.accent.opacity(full)).corner_radii(corner));
            let at = |x: f32, y: f32| {
                bounds.origin + point(bounds.size.width * x, bounds.size.height * y)
            };
            let mut tick = PathBuilder::stroke(px(1.75));
            let [from, by, to] = TICK.map(|(x, y)| at(x, y));
            tick.move_to(from);
            tick.line_to(by);
            tick.line_to(to);
            if let Ok(tick) = tick.build() {
                window.paint_path(tick, theme.paper.opacity(full));
            }
        }
    }
}

impl EditorElement {
    fn listen(&self, hitbox: Hitbox, window: &mut Window) {
        let editor = self.editor.clone();
        let over = hitbox.clone();
        let above = hitbox.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !over.is_hovered(window) {
                return;
            }
            match event.button {
                MouseButton::Left => {
                    editor.update(cx, |editor, cx| editor.mouse_down(event, window, cx));
                }
                MouseButton::Right => {
                    editor.update(cx, |editor, cx| {
                        editor.press_right(event.position, window, cx);
                    });
                }
                _ => {}
            }
        });
        let editor = self.editor.clone();
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && hitbox.should_handle_scroll(window) {
                editor.update(cx, |editor, cx| {
                    if editor.mode == Mode::Note {
                        editor.swiped(event, cx);
                    }
                });
            }
        });
        let editor = self.editor.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble {
                let at = above.is_hovered(window).then_some(event.position);
                editor.update(cx, |editor, cx| editor.point(at, cx));
            }
        });
        // These listen even when nothing is being dragged. A quick click is
        // over before the next frame, and its end must not go unheard.
        let editor = self.editor.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && editor.read(cx).is_held() {
                editor.update(cx, |editor, cx| {
                    if event.pressed_button != Some(MouseButton::Left) {
                        editor.let_go(cx);
                    } else if editor.grab.is_some() {
                        editor.pull_scrollbar(event.position, window, cx);
                    } else {
                        editor.mouse_drag(event.position, window, cx);
                    }
                });
            }
        });
        let editor = self.editor.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture
                && event.button == MouseButton::Left
                && editor.read(cx).is_held()
            {
                editor.update(cx, |editor, cx| {
                    editor.let_go_of_link(window, cx);
                    editor.let_go(cx);
                });
            }
        });
    }
}

/// The writing in a Quick Note, the same whatever size the page has.
const SLIP_SIZE: Pixels = px(18.);
const SLIP_LINE: Pixels = px(28.);
/// Beside its words, for what hangs there.
pub const SLIP_EDGE: Pixels = px(24.);

/// Where the words go in a window.
pub struct Page {
    pub width: Pixels,
    /// An ordinary character's width.
    character: Pixels,
    pub top_margin: Pixels,
}

/// What a page this wide leaves free beside its words, at least.
pub fn side_margin(width: Pixels) -> Pixels {
    (width / 12.).clamp(SIDE_MARGIN.start, SIDE_MARGIN.end)
}

/// Above the first line, that far into Focus.
fn top_margin(quiet: f32) -> Pixels {
    TOP_MARGIN + (QUIET_TOP_MARGIN - TOP_MARGIN) * quiet
}

/// A line above the words needs a place of its own.
fn tip_room(editor: &Editor) -> Pixels {
    if editor.tip.is_empty() {
        px(0.)
    } else {
        TIP_HEIGHT
    }
}

impl Page {
    /// `quiet` is a window with nothing but the page.
    pub fn new(typography: &Typography, view: Size<Pixels>, quiet: bool, window: &Window) -> Self {
        let text = window.text_system();
        let font = text.resolve_font(&typography.text);
        let sample: Pixels = SAMPLE
            .chars()
            .map(|c| text.layout_width(font, typography.size, c))
            .fold(px(0.), |a, b| a + b);
        let character = sample / SAMPLE.len() as f32;
        let longest = character * typography.line_length;
        let margin = side_margin(view.width);
        Self {
            character,
            width: (view.width - margin * 2.).min(longest).max(character * 8.),
            top_margin: top_margin(if quiet { 1. } else { 0. }),
        }
    }
}

/// Above two texts beside each other, and at the sides of each.
const LEVEL_TOP: Pixels = px(24.);

fn level_margins(width: Pixels) -> (Pixels, Pixels) {
    if width < px(330.) {
        (px(26.), px(22.))
    } else {
        (px(36.), px(34.))
    }
}

/// Everything needed to shape a line the way this frame draws it.
pub struct Shaper {
    pub typography: Typography,
    pub theme: Theme,
    mode: Mode,
    formatted: bool,
    /// For paper. See print.rs.
    printed: bool,
    figures: FontFeatures,
    /// For the notes at the foot of a page of paper.
    foot: bool,
    pub width: Pixels,
    character: Pixels,
    pub line_height: Pixels,
    /// Of the window, for a picture.
    pub tallest: Pixels,
    pub top_margin: Pixels,
    /// Where the words start on the page.
    pub left: Pixels,
    pub view: Size<Pixels>,
    /// See Frame.
    pub rise: Pixels,
    /// Inline code next to the words around it.
    code_scale: f32,
    parts: Rc<Parts>,
}

impl Shaper {
    pub fn new(editor: &Editor, view: Size<Pixels>, window: &Window, cx: &App) -> Self {
        let available = view.width;
        let mut typography = Typography::get(cx);
        let theme = Theme::get(cx);
        if editor.slip {
            typography.size = SLIP_SIZE;
            typography.line_height = SLIP_LINE;
        }
        let level = editor.is_level();
        if level {
            typography.size *= past::SMALLER;
            typography.line_height *= past::SMALLER;
        }
        let beside = editor.kept_beside(available);
        let (width, character, line_height, top_margin) = match editor.mode {
            Mode::Note if editor.slip => {
                let page = Page::new(&typography, view, false, window);
                let width = available - SLIP_EDGE * 2.;
                (width, page.character, SLIP_LINE, px(0.))
            }
            Mode::Note if level => {
                let page = Page::new(&typography, view, false, window);
                let (left, right) = level_margins(available);
                let width = (available - left - right).max(page.character * 8.);
                (width, page.character, typography.line_height, LEVEL_TOP)
            }
            Mode::Note => {
                let page = Page::new(&typography, view, editor.quiet, window);
                (
                    (page.width - beside).max(page.character * 8.),
                    page.character,
                    typography.line_height,
                    top_margin(editor.air_now) + tip_room(editor),
                )
            }
            Mode::Field => {
                let style = window.text_style();
                typography.text = style.font();
                typography.size = style.font_size.to_pixels(window.rem_size());
                (available, px(1.), window.line_height(), px(0.))
            }
        };
        let left = if level {
            level_margins(available).0
        } else {
            ((available - width - beside) / 2.).max(px(0.))
        };
        let (rise, code_scale) = measured(&typography, window);
        Self {
            typography,
            theme,
            mode: editor.mode,
            formatted: editor.is_formatted(),
            printed: false,
            figures: FontFeatures::default(),
            foot: false,
            width,
            character,
            line_height,
            tallest: (view.height * PICTURE_HEIGHT).max(line_height * 3.),
            top_margin,
            left,
            view,
            rise,
            code_scale,
            parts: editor.parts.clone(),
        }
    }

    /// For a note on paper, with lines of this width.
    pub fn for_print(
        typography: Typography,
        theme: Theme,
        width: Pixels,
        foot: bool,
        window: &Window,
    ) -> Self {
        let (rise, code_scale) = measured(&typography, window);
        Self {
            line_height: typography.line_height,
            typography,
            theme,
            mode: Mode::Note,
            formatted: true,
            printed: true,
            figures: FontFeatures(Arc::new(vec![("onum".into(), 1)])),
            foot,
            width,
            character: px(1.),
            tallest: Pixels::MAX,
            top_margin: px(0.),
            left: px(0.),
            view: size(width, Pixels::MAX),
            rise,
            code_scale,
            parts: Rc::default(),
        }
    }

    /// Lets go of what was only kept for the next frame.
    pub fn end_frame(&self) {
        self.parts.end_frame();
    }

    /// Some words of our own, on one row.
    pub fn say(&self, text: &str, size: Pixels, color: Hsla, window: &Window) -> Rc<Part> {
        self.say_in(text, size, color, None, window)
    }

    pub fn say_in(
        &self,
        text: &str,
        size: Pixels,
        color: Hsla,
        wrap: Option<Pixels>,
        window: &Window,
    ) -> Rc<Part> {
        let run = self.run(text.len(), markdown::Style::PLAIN, color);
        let sizes = Sizes {
            words: size,
            ..self.sizes(&setting([].into_iter()))
        };
        let text = SharedString::from(text.to_owned());
        self.parts.shape(text, &[run], &sizes, wrap, window)
    }

    /// How far in a quote inside some others stands.
    fn quotes(&self, quote: usize) -> Pixels {
        if self.printed {
            PRINTED_QUOTE * quote as f32
        } else {
            QUOTE_GAP * quote.saturating_sub(1) as f32
        }
    }

    /// What decides where rows break.
    pub fn setting(&self) -> (Pixels, Typography, bool) {
        (self.width, self.typography.clone(), self.formatted)
    }

    pub fn line(&self, editor: &Editor, number: usize, window: &Window) -> Rc<Line> {
        let range = editor.buffer.line_range(number);
        let text = SharedString::from(editor.buffer.slice(range.clone()).into_owned());
        if self.formatted {
            let runs = self.runs(editor, range.clone());
            let mut setting = self.setting_of(editor, number, &range, &text);
            if self.printed {
                let level = HEADINGS
                    .iter()
                    .position(|(_, scale, _)| *scale == setting.scale);
                setting.scale = level.map_or(setting.scale, |level| PRINTED_HEADINGS[level]);
                if setting.block {
                    setting.scale = PRINTED_CODE;
                }
            }
            return Rc::new(self.formatted(editor, number, range, text, &runs, setting, window));
        }
        let runs = self.plain_runs(editor, number);
        let setting = setting([].into_iter());
        Rc::new(self.shape(number, range.start, text, &runs, setting, window))
    }

    /// Who writes in Markdown writes plain text. Colour says what is what, and
    /// nothing else about a letter changes.
    pub(super) fn plain_runs(&self, editor: &Editor, number: usize) -> Vec<TextRun> {
        let range = editor.buffer.line_range(number);
        let text = editor.buffer.slice(range.clone());
        let marker = if self.mode == Mode::Note {
            marker_len(&text)
        } else {
            0
        };
        let words = text.trim_start_matches([' ', '\t', '>']);
        let listed = marker > 0 && !words.starts_with('#');
        let mark = text.len() - words.len()..marker;
        let start = range.start;
        self.runs_of(editor, range.clone(), |part, style| {
            let at = part.start - start..part.end - start;
            let is_mark = listed && at.start < mark.end && at.end > mark.start;
            let color = if is_mark && style.has(markdown::Style::SYNTAX) {
                self.theme.accent
            } else {
                self.syntax(style)
            };
            self.run(part.len(), markdown::Style::PLAIN, color)
        })
    }

    fn setting_of(
        &self,
        editor: &Editor,
        number: usize,
        range: &Range<usize>,
        text: &str,
    ) -> Setting {
        // With its line break, or a blank line in a block of code has no style.
        let spans = editor.highlights.in_range(range.start..range.end + 1);
        let mut setting = setting(spans.iter().map(|span| span.style));
        // The first line has the margin above it, and a heading underlined with
        // === can have several lines, of which the first gets the space.
        let goes_on = || {
            let before = range.start.saturating_sub(2)..range.start;
            let before = editor.highlights.in_range(before);
            !text.trim_start().starts_with('#')
                && before
                    .iter()
                    .any(|span| span.style.has(markdown::Style::HEADING))
        };
        if setting.lead > 0. && (number == 0 || self.mode == Mode::Field || goes_on()) {
            setting.lead = 0.;
        }
        if self.mode == Mode::Field || setting.block {
            return setting;
        }
        let is = |level: markdown::Style| spans.iter().any(|span| span.style.has(level));
        if is(markdown::Style::LEVEL_1) {
            // Of a title underlined with ===, only the last line has it.
            let ends = text.trim_start().starts_with('#') || text.trim_end().ends_with('=');
            setting.tail = if ends { UNDER_TITLE } else { 0. };
        } else if text.trim().is_empty() {
            // Typing in the middle of some blank lines must not move the words
            // below them, so there only the outer lines give up their space.
            let blank = |number: usize| {
                let line = editor.buffer.line_range(number);
                line.len() < 100 && editor.buffer.slice(line).trim().is_empty()
            };
            let last = editor.buffer.line_count() - 1;
            let first = number == 0 || !blank(number - 1);
            let ends = number > 1 && blank(number - 2) && number < last && !blank(number + 1);
            if first {
                let before = range.start.saturating_sub(2)..range.start;
                let before = editor.highlights.in_range(before);
                let under = |level| before.iter().any(|span| span.style.has(level));
                let heading = under(markdown::Style::HEADING) && !under(markdown::Style::LEVEL_1);
                setting.tail = -if heading { BLANK_UNDER_HEADING } else { BLANK };
            } else if ends {
                setting.tail = -BLANK;
            }
        } else if number > 0 && is_item(text) {
            let before = editor.buffer.line_range(number - 1);
            let end = editor.buffer.snap(before.end.min(before.start + 200));
            if is_item(&editor.buffer.slice(before.start..end)) {
                setting.lead = ITEM;
            }
        }
        setting
    }

    /// A line without its marks, and with signs for what they mean.
    #[expect(clippy::too_many_arguments)]
    fn formatted(
        &self,
        editor: &Editor,
        number: usize,
        range: Range<usize>,
        text: SharedString,
        runs: &[TextRun],
        mut setting: Setting,
        window: &Window,
    ) -> Line {
        let view = editor.marks().line_of_text(range.clone(), &text);
        let hidden = view.map();
        setting.quote = view.quote;
        setting.boxed = view.boxed.is_some();
        let mut runs = self.shown_runs(runs, &hidden);
        if setting.boxed {
            // It is there to be read, not a voice from elsewhere.
            for run in runs.iter_mut().filter(|run| run.color == self.theme.soft) {
                if run.font.family != self.typography.code.family {
                    run.color = self.theme.ink;
                }
            }
        }
        if let LineKind::Row(table, row) = view.kind {
            return self.row(editor, &view, (table, row), text, setting, window);
        }
        let words = SharedString::from(hidden.show(&text));

        let em = self.typography.size;
        let quotes = self.quotes(view.quote);
        // Deep in a narrow window, words need the room more.
        let depth = view.depth.saturating_sub(usize::from(self.foot));
        let mut indent = (quotes + em * LIST_STEP * depth as f32).min(self.width / 2.);
        let mut wrap = self.width - indent;
        if self.printed && setting.block {
            indent += PRINTED_EDGE;
            wrap -= PRINTED_EDGE * 2.;
        }
        let mut sizes = self.sizes(&setting);
        sizes.small = small_parts(editor, &range, &hidden);
        let mut words = words;
        if let (true, Mark::Note(count)) = (self.foot, view.mark) {
            // Its number starts its first row, as it does in the words above.
            let number = format!("{count} ");
            let run = self.run(0, markdown::Style::PLAIN, self.theme.accent);
            runs.insert(
                0,
                TextRun {
                    len: number.len(),
                    ..run
                },
            );
            for (range, _) in &mut sizes.small {
                *range = range.start + number.len()..range.end + number.len();
            }
            sizes.small.insert(0, (0..number.len() - 1, Shift::Raised));
            words = format!("{number}{words}").into();
        }
        let plain = self.sizes(&setting);
        let small = |text: String, run: TextRun| {
            let run = TextRun {
                len: text.len(),
                ..run
            };
            self.parts.shape(text.into(), &[run], &plain, None, window)
        };
        let soft = self.run(0, markdown::Style::PLAIN, self.theme.soft);
        let mut marker = None;
        let mut sign = None;
        let mut spoken = None;
        let mut height = self.row_height(&setting);
        match view.mark {
            Mark::None | Mark::Heading(_) => {}
            Mark::Note(_) if self.foot => {}
            Mark::Bullet => {
                sign = Some(Sign::Bullet(view.depth));
                spoken = Some("\u{2022} ".into());
            }
            Mark::Number(_) | Mark::Note(_) => {
                let count = match view.mark {
                    Mark::Number(count) => count,
                    Mark::Note(count) => count as u64,
                    _ => 0,
                };
                let run = if self.printed {
                    self.run(0, markdown::Style::STRONG, self.theme.accent)
                } else {
                    soft.clone()
                };
                let part = small(format!("{count}."), run);
                let x = indent - em * LIST_GAP - part.layout.width;
                marker = Some((part, x));
                let note = matches!(view.mark, Mark::Note(_));
                let what = if note { "Footnote " } else { "" };
                spoken = Some(format!("{what}{count}. ").into());
            }
            Mark::Task(done) => {
                sign = Some(Sign::Task(done));
                spoken = Some(if done { "Done: " } else { "To do: " }.into());
                // What is done steps back.
                let part = editor.ticked_now(number).unwrap_or(1.);
                let back = if done { part } else { 1. - part };
                let color = blend(self.theme.ink, self.theme.soft, back);
                for run in runs.iter_mut().filter(|run| run.color == self.theme.ink) {
                    run.color = color;
                }
            }
        }
        let mut around = self.around(&setting);
        let mut grid = None;
        match &view.kind {
            LineKind::Words | LineKind::Code | LineKind::Row(..) => {}
            LineKind::Rule => {
                sign = Some(Sign::Rule);
                spoken = Some("Divider".into());
            }
            LineKind::Opening(language) if !language.is_empty() => {
                let name = &text[language.start - range.start..language.end - range.start];
                let run = self.run(0, markdown::Style::PLAIN, self.theme.faint);
                marker = Some((small(name.to_owned(), run), px(0.)));
                spoken = Some(format!("Code, {name}").into());
            }
            LineKind::Opening(_) | LineKind::Closing => height = (height * FENCE).round(),
            LineKind::Title(kind) => {
                let run = self.run(0, markdown::Style::PLAIN, self.theme.accent);
                marker = Some((small(kind.name().to_owned(), run), quotes));
                spoken = Some(kind.name().into());
            }
            // What it says is shown above it, so it takes no room. At the end of
            // a note it is where the caret can go on.
            LineKind::Under if number + 1 < editor.buffer.line_count() => {
                around = (px(0.), around.1.max(px(0.)) - height);
                grid = self.grid_under(editor, &range, window);
            }
            LineKind::Under => {
                height = self.line_height;
                around.0 = px(0.);
            }
            LineKind::Picture(ix) => {
                let picture = &editor.highlights.pictures[*ix];
                let own = self.line_height * PICTURE_NAME;
                let (look, open) = editor.pictures.look(&picture.address);
                let room = size(self.width - indent, self.tallest);
                let name = match picture.words.trim() {
                    "" => picture.address.rsplit('/').next().unwrap_or_default(),
                    words => words,
                };
                let told = match &look {
                    _ if self.printed => None,
                    Look::Here(_) | Look::Coming(_) => None,
                    Look::Missing => Some("This picture can\u{2019}t be found"),
                    Look::OnTheWeb if cfg!(target_os = "macos") => {
                        Some("On the web, \u{2318}-click to open")
                    }
                    Look::OnTheWeb => Some("On the web, Ctrl-click to open"),
                };
                spoken = Some(format!("Picture, {name}").into());
                let shown = if let Look::Here(size) | Look::Coming(Some(size)) = look {
                    let full = picture::fit(size, room);
                    let small = own.min(full.height);
                    gpui::size(full.width, small + (full.height - small) * open)
                } else {
                    let told = match told {
                        Some(told) => format!("{name}  \u{b7}  {told}"),
                        None if self.printed => name.to_owned(),
                        None => String::new(),
                    };
                    let part = small(told, soft);
                    let width = part.layout.width + CELL_EDGE.width * 2.;
                    marker = Some((part, indent + CELL_EDGE.width));
                    size(width.min(room.width), own)
                };
                sign = Some(Sign::Picture(shown));
                height = shown.height;
                around = (PICTURE_EDGE, PICTURE_EDGE);
            }
        }
        let words = self.parts.shape(words, &runs, &sizes, Some(wrap), window);
        let line = Line::formatted(
            number,
            range.start,
            text,
            setting,
            height,
            around,
            marker,
            indent,
            words,
            self.width,
            Formatted {
                hidden,
                sign,
                spoken,
            },
        );
        Line { grid, ..line }
    }

    /// What is left of some runs, with the signs that are shown instead.
    fn shown_runs(&self, runs: &[TextRun], hidden: &Hidden) -> Vec<TextRun> {
        without(runs, hidden.gone(), |gone| {
            self.run(gone.show.len(), gone.style, self.color(gone.style))
        })
    }

    // Tables.

    /// A line of a table: its cells beside each other, each wrapped in its own
    /// column.
    fn row(
        &self,
        editor: &Editor,
        view: &LineView,
        (table, row): (usize, usize),
        text: SharedString,
        mut setting: Setting,
        window: &Window,
    ) -> Line {
        if self.printed {
            setting.scale = PRINTED_TABLE;
        }
        let edges = self.columns(editor, table, view, window);
        let runs = self.runs(editor, view.range.clone());
        let aligns = &editor.highlights.tables[table].aligns;
        let mut cells = Vec::with_capacity(view.cells.len());
        for (ix, cell) in view.cells.iter().enumerate() {
            let cell = with_caret(editor, cell);
            let align = aligns.get(ix).copied().unwrap_or_default();
            let left = edges[ix] + CELL_EDGE.width;
            let right = (edges[ix + 1] - CELL_EDGE.width).max(left + px(1.));
            let (words, hidden) = self.cell(
                editor,
                view,
                &cell,
                &text,
                &runs,
                align,
                Some(right - left),
                window,
            );
            let start = view.range.start;
            cells.push(Cell {
                words,
                hidden,
                range: cell.start - start..cell.room - start,
                left,
                right,
                align,
            });
        }
        let spoken = (row == 0).then(|| "Table: ".into());
        let line = Line::formatted(
            editor.buffer.line_of(view.range.start),
            view.range.start,
            text,
            setting,
            self.row_height(&setting),
            (CELL_EDGE.height, CELL_EDGE.height),
            None,
            edges[0] + CELL_EDGE.width,
            cells[0].words.clone(),
            self.width,
            Formatted {
                hidden: view.map(),
                sign: None,
                spoken,
            },
        );
        let row = Some(row);
        line.with_cells(cells, Grid { table, edges, row })
    }

    /// The words of one cell.
    #[expect(clippy::too_many_arguments)]
    fn cell(
        &self,
        editor: &Editor,
        view: &LineView,
        cell: &markdown::Cell,
        text: &str,
        runs: &[TextRun],
        align: markdown::Align,
        wrap: Option<Pixels>,
        window: &Window,
    ) -> (Rc<Part>, Hidden) {
        let hidden = view.cell_map(cell);
        let mut runs = self.shown_runs(runs, &hidden);
        let mut plain = setting([].into_iter());
        if self.printed {
            // Figures in columns stand better alike.
            for run in &mut runs {
                run.font.features = FontFeatures::default();
            }
            plain.scale = PRINTED_TABLE;
        }
        let mut sizes = self.sizes(&plain);
        sizes.small = small_parts(editor, &view.range, &hidden);
        sizes.apart = align != markdown::Align::Left && wrap.is_some();
        let words = SharedString::from(hidden.show(text));
        (self.parts.shape(words, &runs, &sizes, wrap, window), hidden)
    }

    /// The left edge of a table and the right one of each column: as wide as
    /// their words, unless the page isn't. Then the widest give way.
    fn columns(
        &self,
        editor: &Editor,
        table: usize,
        view: &LineView,
        window: &Window,
    ) -> Rc<[Pixels]> {
        let found = &editor.highlights.tables[table];
        let rows = &found.rows[..found.rows.len().min(MEASURED)];
        let (Some(first), Some(last)) = (rows.first(), rows.last()) else {
            return Rc::new([]);
        };
        let start = editor.buffer.snap(first.range.start);
        let end = editor.buffer.snap(last.range.end).max(start);
        let mut key = DefaultHasher::new();
        editor.buffer.slice(start..end).hash(&mut key);
        // Right after an edit the cells have only moved along with it.
        rows.iter()
            .flat_map(|row| &row.cells)
            .for_each(|cell| (cell.start - start.min(cell.start), cell.words).hash(&mut key));
        let head = editor.selection.head;
        (start..=end).contains(&head).then_some(head).hash(&mut key);
        for size in [self.width, self.typography.size, self.line_height] {
            f32::from(size).to_bits().hash(&mut key);
        }
        for font in [&self.typography.text, &self.typography.code] {
            font.family.hash(&mut key);
        }
        editor.marked.is_some().hash(&mut key);
        view.quote.hash(&mut key);
        let quotes = self.quotes(view.quote);
        self.parts.table(key.finish(), || {
            let least = (self.typography.size * COLUMN).round() + CELL_EDGE.width * 2.;
            let mut widths = vec![least; found.aligns.len()];
            for row in rows {
                let number = editor.buffer.line_of(editor.buffer.snap(row.range.start));
                let range = editor.buffer.line_range(number);
                let text = editor.buffer.slice(range.clone());
                let view = editor.marks().line_of_text(range.clone(), &text);
                let runs = self.runs(editor, range);
                for (ix, cell) in view.cells.iter().enumerate() {
                    let cell = with_caret(editor, cell);
                    let align = markdown::Align::Left;
                    let (words, _) =
                        self.cell(editor, &view, &cell, &text, &runs, align, None, window);
                    let width = words.layout.width.ceil() + px(1.) + CELL_EDGE.width * 2.;
                    if ix == widths.len() {
                        // More cells than columns: they are in the note, so they
                        // are on the page.
                        widths.push(least);
                    }
                    widths[ix] = widths[ix].max(width);
                }
            }
            // Rows further down can have more cells than any measured here.
            let most = found.rows.iter().map(|row| row.cells.len()).max();
            widths.resize(widths.len().max(most.unwrap_or(0)), least);
            // On paper there is nothing around it, so its words start and end where
            // the others do.
            let over = if self.printed {
                CELL_EDGE.width
            } else {
                px(0.)
            };
            let (quotes, room) = (quotes - over, self.width - quotes + over * 2.);
            share(&mut widths, room);
            if self.printed {
                let sum = widths.iter().fold(px(0.), |sum, width| sum + *width);
                let more = ((room - sum) / widths.len() as f32).max(px(0.));
                widths.iter_mut().for_each(|width| *width += more);
            }
            let mut edge = quotes;
            let edges = widths.iter().map(|width| {
                edge += *width;
                edge.round()
            });
            [quotes].into_iter().chain(edges).collect()
        })
    }

    /// The line under the first row of a table is part of what is around it.
    fn grid_under(&self, editor: &Editor, line: &Range<usize>, window: &Window) -> Option<Grid> {
        let tables = &editor.highlights.tables;
        let table = tables.iter().position(|it| it.under.start == line.start)?;
        let view = editor.marks().line(editor.buffer.line_of(line.start));
        Some(Grid {
            table,
            edges: self.columns(editor, table, &view, window),
            row: None,
        })
    }

    fn sizes(&self, setting: &Setting) -> Sizes {
        let words = self.typography.size * setting.scale;
        Sizes {
            words,
            code: if setting.block {
                words
            } else {
                words * self.code_scale
            },
            code_family: self.typography.code.family.clone(),
            tight: TIGHT
                .iter()
                .find(|(scale, _)| *scale == setting.scale)
                .map_or(px(0.), |(_, tight)| words * *tight),
            small: Vec::new(),
            apart: false,
        }
    }

    /// The space above a line and below it.
    fn around(&self, setting: &Setting) -> (Pixels, Pixels) {
        let space = |share: f32| (self.line_height * share).round();
        (space(setting.lead), space(setting.tail))
    }

    /// Larger text gets the same space between its rows, not more of it.
    fn row_height(&self, setting: &Setting) -> Pixels {
        let height = if self.printed && setting.block {
            self.line_height * PRINTED_CODE_ROW
        } else if setting.block {
            self.line_height * setting.scale
        } else {
            self.line_height + self.typography.size * (setting.scale - 1.)
        };
        if self.printed { height } else { height.round() }
    }

    fn shape(
        &self,
        number: usize,
        start: usize,
        text: SharedString,
        runs: &[TextRun],
        setting: Setting,
        window: &Window,
    ) -> Line {
        let sizes = self.sizes(&setting);
        let row_height = self.row_height(&setting);
        let wrap = (self.mode == Mode::Note).then_some(self.width);
        let words = self.parts.shape(text.clone(), runs, &sizes, wrap, window);
        let edge = match self.mode {
            Mode::Note => self.width,
            Mode::Field => Pixels::MAX,
        };
        Line::new(number, start, text, setting, row_height, words, edge)
    }

    fn placeholder(&self, text: &SharedString, _: &App, window: &Window) -> Option<Line> {
        let run = self.run(text.len(), markdown::Style::PLAIN, self.theme.faint);
        let plain = setting([].into_iter());
        Some(self.shape(0, 0, text.clone(), &[run], plain, window))
    }

    fn tip(&self, text: &SharedString, window: &Window) -> gpui::ShapedLine {
        let mut run = self.run(text.len(), markdown::Style::PLAIN, self.theme.soft);
        run.font.style = FontStyle::Italic;
        let text_system = window.text_system();
        text_system.shape_line(text.clone(), px(15.), &[run], None)
    }

    fn run(&self, len: usize, style: markdown::Style, color: Hsla) -> TextRun {
        use markdown::Style as S;
        let mut font = if style.has(S::CODE) {
            self.typography.code.clone()
        } else {
            self.typography.text.clone()
        };
        // Marks are there to be read past.
        let words = !style.has(S::SYNTAX);
        let heavy = self.printed && (style.has(S::LEVEL_3) || style.has(S::COLUMN));
        if (style.has(S::STRONG) || heavy) && words {
            font.weight = FontWeight::BOLD;
        }
        // Not its marks: the letters of a heading lean, a # never does.
        let leans = style.has(S::HEADING) && !style.has(S::LEVEL_1) && !heavy && words;
        if style.has(S::EMPHASIS) || leans {
            font.style = FontStyle::Italic;
        }
        // Figures that belong to a sentence.
        if self.printed && !style.has(S::CODE) {
            font.features = self.figures.clone();
        }
        TextRun {
            len,
            font,
            color,
            background_color: None,
            // Colour alone doesn't say it's a link. A raised number does.
            underline: if style.has(S::LINK) && !style.has(S::RAISED) && words {
                Some(UnderlineStyle {
                    thickness: px(1.),
                    color: Some(color.opacity(0.5)),
                    wavy: false,
                })
            } else {
                (style.has(S::UNDERLINE) && words).then_some(UnderlineStyle {
                    thickness: px(1.),
                    color: None,
                    wavy: false,
                })
            },
            strikethrough: (style.has(S::STRIKE) && words).then_some(StrikethroughStyle {
                thickness: px(1.),
                color: None,
            }),
        }
    }

    fn color(&self, style: markdown::Style) -> Hsla {
        use markdown::Style as S;
        if style.has(S::SYNTAX) {
            self.theme.faint
        } else if style.has(S::LINK) || style.has(S::FIELD) {
            self.theme.accent
        } else if self.printed && style.has(S::QUOTE) && style.has(S::EMPHASIS) {
            // What someone said, and not who.
            self.theme.ink
        } else if self.printed && style.has(S::CODE) && style.has(S::BLOCK) {
            // Its ground already says what it is.
            self.theme.ink
        } else if style.has(S::CODE) || style.has(S::QUOTE) {
            self.theme.soft
        } else if style.has(S::HEADING) {
            self.theme.heading
        } else {
            self.theme.ink
        }
    }

    /// The colour of a part of the note where its Markdown shows.
    fn syntax(&self, style: markdown::Style) -> Hsla {
        use markdown::Style as S;
        let theme = &self.theme;
        if style.has(S::SYNTAX) || style.has(S::STRIKE) {
            theme.faint
        } else if style.has(S::CODE) {
            theme.inks.code
        } else if style.has(S::LINK) {
            theme.inks.link
        } else if style.has(S::HEADING) {
            theme.accent
        } else if style.has(S::STRONG) {
            theme.inks.strong
        } else if style.has(S::EMPHASIS) {
            theme.inks.emphasis
        } else if style.has(S::QUOTE) {
            theme.soft
        } else {
            theme.ink
        }
    }

    /// How far below its line ordinary text reaches.
    fn foot(&self, window: &Window) -> Pixels {
        let text = window.text_system();
        let font = text.resolve_font(&self.typography.text);
        text.descent(font, self.typography.size).abs()
    }

    fn runs(&self, editor: &Editor, line: Range<usize>) -> Vec<TextRun> {
        self.runs_of(editor, line, |part, style| {
            self.run(part.len(), style, self.color(style))
        })
    }

    /// A line in parts of one style each.
    fn runs_of(
        &self,
        editor: &Editor,
        line: Range<usize>,
        run: impl Fn(Range<usize>, markdown::Style) -> TextRun,
    ) -> Vec<TextRun> {
        let mut runs = Vec::new();
        let mut at = line.start;
        let mut push = |range: Range<usize>, style: markdown::Style| {
            if range.is_empty() {
                return;
            }
            let links = style.has(markdown::Style::LINK) && !style.has(markdown::Style::SYNTAX);
            let gone = links && editor.is_gone(range.start);
            let mut run = run(range, style);
            if gone {
                run.color = self.theme.soft;
                run.underline = None;
            }
            runs.push(run);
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

/// How far below the middle of its row ordinary text stands, and how large code
/// is beside it.
fn measured(typography: &Typography, window: &Window) -> (Pixels, f32) {
    let text = window.text_system();
    let font = text.resolve_font(&typography.text);
    let code = text.resolve_font(&typography.code);
    let size = typography.size;
    let rise = (text.ascent(font, size) - text.descent(font, size).abs()) / 2.;
    let scale = code_scale(text.x_height(font, size), text.x_height(code, size));
    (rise, scale)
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
        quote: 0,
        boxed: false,
        lead: 0.,
        tail: 0.,
    };
    for style in styles {
        if style.has(S::BLOCK) {
            return Setting {
                scale: BLOCK_SCALE,
                block: true,
                ..setting
            };
        }
        setting.quote = setting.quote.max(usize::from(style.has(S::QUOTE)));
        if let Some((_, scale, lead)) = HEADINGS.iter().find(|(level, ..)| style.has(*level)) {
            setting.scale = *scale;
            setting.lead = *lead;
        }
    }
    setting
}

/// The length of what comes before a line's words: a heading's marks, or spaces,
/// quote marks, a list marker, a task box. From the text alone, so it holds still while a large note
/// is parsed again.
pub fn marker_len(text: &str) -> usize {
    let blank = |text: &str| text.len() - text.trim_start_matches([' ', '\t']).len();
    let mut at = blank(text);
    let marks = text[at..].bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&marks) && at < 4 {
        let space = blank(&text[at + marks..]);
        return if space > 0 {
            whole(text, at + marks + space)
        } else {
            0
        };
    }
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
    whole(text, at)
}

/// Whether a line starts an item of a list.
fn is_item(text: &str) -> bool {
    let text = text.trim_start_matches([' ', '\t', '>']);
    !text.starts_with('#') && marker_len(text) > 0
}

/// Where a line can be split at `at`, or nowhere.
fn whole(text: &str, at: usize) -> usize {
    // A mark drawn over the last space belongs to it.
    let split = text.grapheme_indices(true).any(|(ix, _)| ix == at);
    if split && at < text.len() { at } else { 0 }
}

/// Divides what room there is among columns that want more. Those that want no
/// more than an even share get what they want.
fn share(widths: &mut [Pixels], room: Pixels) {
    let sum = |widths: &[Pixels]| widths.iter().fold(px(0.), |sum, width| sum + *width);
    if sum(widths) <= room {
        return;
    }
    let mut order: Vec<usize> = (0..widths.len()).collect();
    order.sort_by(|a, b| f32::from(widths[*a]).total_cmp(&widths[*b].into()));
    let mut left = room;
    for (done, ix) in order.iter().enumerate() {
        let even = left / (widths.len() - done) as f32;
        widths[*ix] = widths[*ix].min(even);
        left -= widths[*ix];
    }
}

/// A cell with the spaces after its words up to the caret, if it is among them:
/// they were just typed. The others only line up the bars in the file.
fn with_caret(editor: &Editor, cell: &markdown::Cell) -> markdown::Cell {
    let head = editor.selection.head;
    let among = (cell.words..=cell.room).contains(&head);
    markdown::Cell {
        room: if among { head } else { cell.words },
        ..*cell
    }
}

/// Which parts of what is shown of a line are raised or lowered.
fn small_parts(
    editor: &Editor,
    line: &Range<usize>,
    hidden: &Hidden,
) -> Vec<(Range<usize>, Shift)> {
    use markdown::Style as S;
    let spans = editor.highlights.in_range(line.clone()).iter();
    let spans = spans.filter(|span| !span.style.has(S::SYNTAX));
    let small = spans.filter_map(|span| {
        let shift = if span.style.has(S::RAISED) {
            Shift::Raised
        } else if span.style.has(S::LOWERED) {
            Shift::Lowered
        } else {
            return None;
        };
        let place = |at: usize| hidden.on_page(at.clamp(line.start, line.end) - line.start);
        let range = place(span.range.start)..place(span.range.end);
        (!range.is_empty()).then_some((range, shift))
    });
    small.collect()
}

/// The runs that are left when some of a line isn't shown, and those of what is
/// there instead.
fn without(runs: &[TextRun], hidden: &[Gone], sign: impl Fn(&Gone) -> TextRun) -> Vec<TextRun> {
    let mut out: Vec<TextRun> = Vec::with_capacity(runs.len());
    let mut hidden = hidden.iter().peekable();
    let mut start = 0;
    for run in runs {
        let end = start + run.len;
        let mut len = 0;
        let mut at = start;
        while let Some(gone) = hidden.peek().filter(|gone| gone.range.start < end) {
            len += gone.range.start.saturating_sub(at);
            at = at.max(gone.range.end.min(end));
            if gone.range.end > end {
                break;
            }
            if !gone.show.is_empty() {
                if len > 0 {
                    out.push(TextRun { len, ..run.clone() });
                }
                len = 0;
                // In the look of the words around it, unless it has its own.
                out.push(if gone.style == markdown::Style::PLAIN {
                    TextRun {
                        len: gone.show.len(),
                        ..run.clone()
                    }
                } else {
                    sign(gone)
                });
            }
            hidden.next();
        }
        len += end - at;
        if len > 0 {
            out.push(TextRun { len, ..run.clone() });
        }
        start = end;
    }
    out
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
                    underline: if inside {
                        Some(UnderlineStyle {
                            thickness: px(1.),
                            color: Some(color),
                            wavy: false,
                        })
                    } else {
                        run.underline
                    },
                    ..run.clone()
                });
            }
        }
        at = end;
    }
    out
}

/// The ground behind what a template has filled in.
fn field_bounds(editor: &Editor, frame: &Frame) -> Vec<Bounds<Pixels>> {
    if !editor.template {
        return Vec::new();
    }
    let lines = frame.lines.iter().map(|(_, line)| line);
    let lines = lines.filter(|line| line.formatted.is_some());
    let fields = lines.flat_map(|line| {
        let text = editor.buffer.slice(line.start..line.end());
        let fields = templates::fields(&text).into_iter();
        fields.map(|(range, _)| line.start + range.start..line.start + range.end)
    });
    let bounds = fields.flat_map(|range| bounds_of(&range, frame));
    let bounds = bounds.map(|mut bounds| {
        let inset = (bounds.size.height - frame.caret_height * 1.3) / 2.;
        let inset = inset.max(px(0.));
        bounds.origin.y += inset;
        bounds.size.height -= inset * 2.;
        // A little past its letters, over the spaces at its sides.
        bounds.origin.x -= px(4.);
        bounds.size.width += px(8.);
        bounds
    });
    bounds.collect()
}

/// The ground behind highlighted words.
fn lit_bounds(editor: &Editor, frame: &Frame) -> Vec<Bounds<Pixels>> {
    use markdown::Style as S;
    let (Some((_, first)), Some((_, last))) = (frame.lines.first(), frame.lines.last()) else {
        return Vec::new();
    };
    let spans = editor.highlights.in_range(first.start..last.end());
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for span in spans {
        if !span.style.has(S::HIGHLIGHT) || span.style.has(S::SYNTAX) {
            continue;
        }
        match ranges.last_mut() {
            Some(before) if before.end == span.range.start => before.end = span.range.end,
            _ => ranges.push(span.range.clone()),
        }
    }
    let each = ranges.iter().flat_map(|range| words_bounds(range, frame));
    each.collect()
}

/// The ground behind some words. Not the whole row, or two rows would run
/// together.
fn words_bounds(range: &Range<usize>, frame: &Frame) -> Vec<Bounds<Pixels>> {
    let mut all = bounds_of(range, frame);
    for bounds in &mut all {
        let inset = (bounds.size.height - frame.caret_height * 1.12) / 2.;
        let inset = inset.max(px(0.));
        bounds.origin.y += inset;
        bounds.size.height -= inset * 2.;
    }
    all
}

type Landed = (Vec<Bounds<Pixels>>, f32);

/// Behind the words only this version has, and behind those that came back.
fn tinted_bounds(editor: &Editor, frame: &Frame) -> (Vec<Bounds<Pixels>>, Landed) {
    let (Some(past), Some((_, first)), Some((_, last))) =
        (&editor.past, frame.lines.first(), frame.lines.last())
    else {
        return Default::default();
    };
    let from = past.tinted.partition_point(|it| it.end <= first.start);
    let shown = past.tinted[from..].iter();
    let shown = shown.take_while(|it| it.start < last.end());
    let tinted = shown.flat_map(|it| words_bounds(it, frame)).collect();
    let landed = past.landed.as_ref();
    let landed = landed.map(|(range, _, part)| (words_bounds(range, frame), *part));
    (tinted, landed.unwrap_or_default())
}

fn found_bounds(editor: &Editor, frame: &Frame) -> Vec<(Vec<Bounds<Pixels>>, bool)> {
    let (Some(find), Some((_, first)), Some((_, last))) =
        (&editor.finding, frame.lines.first(), frame.lines.last())
    else {
        return Vec::new();
    };
    let selected = editor.selection.range();
    let from = find
        .places
        .partition_point(|place| place.end <= first.start);
    find.places[from..]
        .iter()
        .take_while(|place| place.start < last.end())
        .map(|place| (bounds_of(place, frame), *place == selected))
        .collect()
}

/// Where a line goes under each row of some words, as GPUI draws its own.
/// `foot` is how far below its line ordinary text reaches.
fn lines_under(words: &Range<usize>, frame: &Frame, foot: Pixels) -> Vec<Bounds<Pixels>> {
    let mut out = Vec::new();
    for (top, line) in &frame.lines {
        if words.start > line.end() || words.end < line.start || line.height() <= px(0.) {
            continue;
        }
        let scale = line.setting.scale;
        let baseline = line.row_height / 2. + frame.rise * scale;
        for row in 0..line.rows.len() {
            let span = line.span_in_row(words, row);
            if let Some(span) = span.filter(|span| span.end > span.start) {
                let y = *top + line.top_of(row) + baseline + foot * scale * 0.618;
                out.push(Bounds::new(
                    point(frame.left + span.start, y),
                    size(span.end - span.start, px(1.)),
                ));
            }
        }
    }
    out
}

/// Where a stretch of text is on screen.
fn bounds_of(range: &Range<usize>, frame: &Frame) -> Vec<Bounds<Pixels>> {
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
            let Some(span) = line.span_in_row(range, row) else {
                continue;
            };
            // The line under a heading or in a table takes no room.
            if line.height() <= px(0.) {
                continue;
            }
            let last = row + 1 == line.rows.len();
            // Show that the line break itself is selected.
            let end = if last && range.end > line.end() {
                span.end + frame.line_height * 0.25
            } else {
                span.end
            };
            if end > span.start {
                // The space above a heading is selected with what is before it.
                let above = if row == 0 && range.start < line.start {
                    line.lead
                } else {
                    px(0.)
                };
                out.push(Bounds::from_corners(
                    point(frame.left + span.start, *top + line.top_of(row) - above),
                    point(frame.left + end, *top + line.top_of(row) + height),
                ));
            }
        }
    }
    out
}

/// Where you are in the note, and a handle to go elsewhere. The height of text
/// that was never shaped isn't known, so the length of the text stands for it.
/// The handle is the same size all the way down.
fn scrollbar(
    editor: &Editor,
    lines: &[(Pixels, Rc<Line>)],
    shaper: &Shaper,
    bounds: Bounds<Pixels>,
) -> Option<Bounds<Pixels>> {
    let shown = editor.scrollbar_shown || editor.grab.is_some() || editor.bar_now > 0.;
    if editor.mode == Mode::Field || !shown {
        return None;
    }
    let count = editor.buffer.line_count();
    if editor.scroll.line == 0 && lines.len() == count && editor.scroll.offset <= -editor.top_margin
    {
        return None;
    }
    let per_row = shaper.width / shaper.character;
    let rows = (editor.buffer.len() as f32 / per_row + count as f32 / 2.).max(count as f32);
    let track = track(bounds);
    let shown = bounds.size.height / (shaper.line_height * rows);
    let height = (track.size.height * shown)
        .max(px(28.))
        .min(track.size.height);
    let top = track.top() + (track.size.height - height) * editor.progress(lines);
    Some(Bounds::new(
        point(track.left(), top),
        size(SCROLLBAR_WIDTH, height),
    ))
}

/// What the scroll bar moves in.
pub fn track(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let corner = bounds.top_right() + point(-SCROLLBAR_WIDTH - px(3.), px(4.));
    Bounds::new(corner, size(SCROLLBAR_WIDTH, bounds.size.height - px(8.)))
}

/// Describes the rows on screen to a screen reader. `scale` turns points into
/// the pixels it measures in.
pub fn describe(
    frame: &Frame,
    scale: f32,
    selection: notanib_core::Selection,
    upstream: bool,
    builder: &mut A11ySubtreeBuilder,
) {
    let pixels = |points: Pixels| f32::from(points) * scale;
    let mut anchor = None;
    let mut focus = None;
    for (place, (top, line)) in frame.lines.iter().enumerate() {
        let height = line.row_height;
        for (ix, row) in line.rows.iter().enumerate() {
            let last = ix + 1 == line.rows.len();
            let id = builder.synthetic_node_id((line.number, ix));
            frame.nodes.borrow_mut().insert(id, (place, ix));
            let mut node = accesskit::Node::new(Role::TextRun);
            let spoken = line
                .formatted
                .as_ref()
                .and_then(|line| line.spoken.as_ref());
            if ix == 0
                && let Some(spoken) = spoken
            {
                // The signs of the formatted view, for those who don't see them.
                let id = builder.synthetic_node_id((line.number, usize::MAX));
                frame.nodes.borrow_mut().insert(id, (place, usize::MAX));
                let mut node = accesskit::Node::new(Role::TextRun);
                node.set_value(spoken.to_string());
                let lengths = spoken.graphemes(true).map(|g| g.len() as u8);
                node.set_character_lengths(lengths.collect::<Vec<_>>());
                node.set_word_starts(vec![0]);
                node.set_bounds(accesskit::Rect {
                    x0: pixels(frame.left).into(),
                    y0: pixels(*top + line.top_of(0)).into(),
                    x1: pixels(frame.left + line.indent).into(),
                    y1: pixels(*top + line.top_of(0) + height).into(),
                });
                builder.push_child(id, node);
            }
            let mut value = line.shown(ix).to_owned();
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
                    let text = &value[..line.shown_before(offset, ix)];
                    *found = Some(accesskit::TextPosition {
                        node: id,
                        character_index: text.graphemes(true).count(),
                    });
                }
            }
            let stops = line.places(ix);
            let left = stops.first().copied().unwrap_or_default();
            let from = frame.left + left;
            let y = *top + line.top_of(ix);
            node.set_bounds(accesskit::Rect {
                x0: pixels(from).into(),
                y0: pixels(y).into(),
                x1: pixels(frame.left + frame.width).into(),
                y1: pixels(y + height).into(),
            });
            node.set_text_direction(accesskit::TextDirection::LeftToRight);
            // One for each character. The line's end, when it has one, is the
            // last stop and takes no room.
            if stops.len() == lengths.len() + usize::from(!last) {
                let ends = stops.iter().skip(1).chain(stops.last());
                node.set_character_widths(
                    stops
                        .iter()
                        .zip(ends)
                        .take(lengths.len())
                        .map(|(from, to)| pixels(*to - *from))
                        .collect::<Vec<_>>(),
                );
                node.set_character_positions(
                    stops
                        .iter()
                        .take(lengths.len())
                        .map(|x| pixels(*x - left))
                        .collect::<Vec<_>>(),
                );
            }
            node.set_value(value);
            node.set_character_lengths(lengths);
            node.set_word_starts(words);
            builder.push_child(id, node);
        }
    }
    if let (Some(anchor), Some(focus)) = (anchor, focus) {
        builder
            .parent_node()
            .set_text_selection(accesskit::TextSelection { anchor, focus });
    }
}
