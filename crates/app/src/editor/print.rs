//! Sets a note into pages.
//!
//! The lines are the ones the formatted view draws, set by the same [`Shaper`]
//! and made as large as they are on paper. Here they are cut into rows, and the
//! rows are divided among pages: a heading stays with what follows it, no line of
//! a paragraph stands alone, a table repeats its first row, a picture isn't cut,
//! and footnotes are at the foot of the page they are referred to on.
//!
//! Only the last step knows how large the paper is, so another paper needs no
//! line set again.

use super::element::{
    BLOCK_SCALE, CELL_EDGE, PRINTED_EDGE, PRINTED_QUOTE, Shaper, TICK, bullet_bounds, sign_bounds,
};
use super::layout::{Line, Sign};
use super::part::Part;
use super::picture::{self, Look, is_drawn, own_size};
use super::{Editor, markdown};
use crate::config::Typography;
use crate::fonts;
use crate::print::{
    self, Book, Drawing, Heading, Ink, Kind, Letter, Letters, Link, Paper, Picture, Sheet,
};
use crate::theme::{Theme, blend};
use gpui::{
    App, Bounds, Entity, Hsla, Pixels, Point, RenderImage, Task, Window, point, prelude::*, px,
    size,
};
use notanib_core::Rope;
use notanib_core::formatted::{LineKind, LineView, Mark};
use notanib_core::markdown::{Highlights, front_matter};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

/// The words of a page: their size, their rows, and how wide a row is.
const SIZE: f32 = 11.5;
const ROW: f32 = 17.;
const COLUMN: Pixels = px(408.);
/// The same for the notes at its foot.
const NOTE_SIZE: f32 = 9.5;
const NOTE_ROW: f32 = 13.5;
/// Under a picture, and at the corner of a page.
const CAPTION: Pixels = px(10.);
const NUMBER: Pixels = px(10.);
/// What is free above the words, below them, and below the number of the page.
const ABOVE: Pixels = px(75.);
const BELOW: Pixels = px(84.);
const NUMBER_ABOVE: Pixels = px(40.5);
/// A line is set with rows of this height, where the measures of the formatted
/// view are right, and then made smaller.
const SET_ROW: f32 = 30.;

/// Between paragraphs, and between the items of a list.
const PARAGRAPH: Pixels = px(11.);
const ITEM: Pixels = px(4.5);
/// Around a quote, and between the words above code and its first row.
const QUOTE: Pixels = px(16.);
const CODE: Pixels = px(14.5);
/// Spot the edge of code's ground to its rows.
const CODE_PAD: Pixels = px(7.5);
/// Around tables and pictures, and a line across the page.
const BLOCK: Pixels = px(19.);
const RULE: Pixels = px(12.);
const UNDER_PICTURE: Pixels = px(4.);
/// Between the words and the line above the footnotes at least, from there to the
/// first of them, and between two.
const ABOVE_NOTES: Pixels = px(12.);
const UNDER_LINE: Pixels = px(5.);
const NOTE_GAP: Pixels = px(3.);
const NOTE_LINE: Pixels = px(49.);
/// The tallest picture, so that it goes on either paper with some words.
const TALLEST: Pixels = px(470.);
const HAIR: Pixels = px(0.6);
/// How many rows of a footnote its page has at least. The others can go on.
const LEAST: usize = 3;

/// A note as it is to be printed, on its way.
pub struct Setter {
    editor: Entity<Editor>,
    words: Shaper,
    notes: Shaper,
    /// The next line.
    next: usize,
    lines: usize,
    body: Vec<Bit>,
    /// The footnotes that are referred to, by their number.
    footnotes: HashMap<usize, Vec<Bit>>,
    parts: Vec<print::Part>,
    pictures: Arc<Vec<Picture>>,
    /// Which of them each address is.
    places: HashMap<String, usize>,
    around: Around,
    /// The footnote that is being set, and what is around its lines.
    note: Option<(usize, Around)>,
    referred: HashSet<usize>,
    links: HashMap<usize, usize>,
    /// The numbers of the pages: every digit's letters, and how wide it is.
    digits: Vec<(Vec<Ink>, Pixels)>,
}

/// What can't be cut: a row of words, a picture, or a row of a table. Places in
/// it count from its top and from the left edge of the words.
#[derive(Default)]
struct Bit {
    height: Pixels,
    /// Above it, unless it starts a page.
    gap: Pixels,
    inks: Vec<Ink>,
    links: Vec<Link>,
    /// The footnotes it refers to.
    notes: Vec<usize>,
    /// It is on the same page as the next.
    keep: bool,
    /// Rows with nothing between them, of which none is to stand alone.
    group: usize,
    /// The quotes it is in, from the outermost, for the lines beside them.
    quotes: Vec<usize>,
    /// The block of code it is in, and where the ground of that starts.
    code: Option<(usize, Pixels)>,
    /// The table it is in, which row it is, and where the table starts.
    table: Option<(usize, usize, Pixels)>,
    heading: Option<(u8, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sort {
    Words,
    /// It starts an item of a list.
    Item,
    Heading(u8),
    Code(usize),
    Table(usize),
    Picture,
    Caption,
    Rule,
}

/// Where the setter is in the structure of the text.
#[derive(Default)]
struct Around {
    last: Option<Sort>,
    blank: bool,
    group: usize,
    quotes: Vec<usize>,
    lists: Vec<List>,
    /// The paragraph, the code or the table that goes on.
    open: Option<(Sort, usize)>,
    /// All of it is in this.
    inside: Option<usize>,
}

struct List {
    part: usize,
    counted: bool,
    body: usize,
}

impl Around {
    fn inside(&self) -> Option<usize> {
        let list = self.lists.last().map(|list| list.body);
        list.or(self.quotes.last().copied()).or(self.inside)
    }
}

/// A picture of the note that was read, and the address it has there.
pub type Read = (String, Picture);

/// Reads the pictures of a note. Those that aren't there are left out.
pub fn pictures(editor: &Editor, cx: &App) -> Task<Vec<Read>> {
    let mut known = HashSet::new();
    let wanted = editor.highlights.pictures.iter();
    let wanted: Vec<_> = wanted
        .map(|picture| picture.address.clone())
        .filter(|address| !picture::is_on_the_web(address))
        .filter(|address| known.insert(address.clone()))
        .collect();
    let around = editor.pictures.around.clone();
    let found = cx.background_spawn(async move {
        let found = wanted.into_iter();
        let found = found.filter_map(|address| Some((around.find(&address)?, address)));
        found.collect::<Vec<_>>()
    });
    cx.spawn(async move |cx| {
        let found = found.await.into_iter();
        let found: Vec<_> = cx.update(|cx| {
            let mut all = Vec::new();
            for (file, address) in found {
                all.push((address, picture::read(&file, cx), file));
            }
            all
        });
        let read = cx.background_spawn(async move {
            let mut read = Vec::new();
            for (address, image, file) in found {
                if let Ok(image) = image.await {
                    let file = Some(file);
                    read.push((address, Picture { file, image }));
                }
            }
            read
        });
        read.await
    })
}

/// A note that is only there to be printed, as it is now.
pub fn still(
    text: Rope,
    highlights: Highlights,
    folder: Option<PathBuf>,
    root: Option<PathBuf>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Editor> {
    cx.new(|cx| {
        let mut editor = Editor::note(Rope::new(), window, cx);
        editor.buffer = notanib_core::Buffer::new(text);
        editor.highlights = highlights;
        editor.formatted = true;
        editor.set_folder(folder, root, cx);
        editor
    })
}

/// The writer's typeface in the sizes of a page. Ours, if theirs can't go into a
/// file.
fn typography(size: f32, row: f32, cx: &App) -> Typography {
    let mut typography = Typography::get(cx);
    for (font, ours) in [
        (&mut typography.text, fonts::WRITING),
        (&mut typography.code, fonts::CODE),
    ] {
        if !print::can_print(font) {
            font.family = fonts::here(ours).into();
        }
    }
    typography.size = px(size * SET_ROW / row);
    typography.line_height = px(SET_ROW);
    typography
}

impl Setter {
    pub fn new(
        editor: Entity<Editor>,
        read: Vec<Read>,
        theme: Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let mut theme = theme;
        theme.paper = gpui::white();
        // On white the soft ink of a tinted page looks like another colour.
        theme.soft = blend(theme.paper, theme.ink, 0.72);
        let shaper = |size, row, foot, cx: &App| {
            let width = COLUMN * (SET_ROW / row);
            Shaper::for_print(typography(size, row, cx), theme, width, foot, window)
        };
        let mut words = shaper(SIZE, ROW, false, cx);
        let mut notes = shaper(NOTE_SIZE, NOTE_ROW, true, cx);
        words.tallest = TALLEST * (SET_ROW / ROW);
        notes.tallest = TALLEST * (SET_ROW / NOTE_ROW) / 2.;
        let places = read.iter().enumerate();
        let places = places
            .map(|(ix, (address, _))| (address.clone(), ix))
            .collect();
        editor.update(cx, |editor, _| {
            for (address, picture) in &read {
                let drawn = picture.file.as_ref().is_some_and(|file| is_drawn(file));
                let size = own_size(&picture.image, drawn);
                editor.pictures.put(address, picture.image.clone(), size);
            }
        });
        let pictures = read.into_iter().map(|(_, picture)| picture).collect();
        let k = ROW / SET_ROW;
        let digits = (0..10)
            .map(|digit: u32| {
                let part = words.say(&digit.to_string(), NUMBER / k, theme.soft, window);
                let mut inks = Vec::new();
                let from = Spot::plain(&part, px(0.), px(0.), k);
                draw(&from, |_, ink| inks.push(ink));
                (inks, part.layout.width * k)
            })
            .collect();
        let it = editor.read(cx);
        let skipped = front_matter(&it.buffer.slice(0..it.buffer.len()));
        let referred = referred(&it.highlights);
        Self {
            next: if skipped == 0 {
                0
            } else {
                it.buffer.line_of(skipped.saturating_sub(1)) + 1
            },
            lines: it.buffer.line_count(),
            words,
            notes,
            body: Vec::new(),
            footnotes: HashMap::new(),
            parts: Vec::new(),
            pictures: Arc::new(pictures),
            places,
            around: Around::default(),
            note: None,
            referred,
            links: HashMap::new(),
            digits,
            editor,
        }
    }

    /// Goes on until a moment, but by a line at least. Whether that was all.
    pub fn go_on(&mut self, until: Instant, window: &Window, cx: &App) -> bool {
        let editor = self.editor.clone();
        let editor = editor.read(cx);
        while self.next < self.lines {
            self.line(editor, self.next, window);
            self.next += 1;
            if Instant::now() >= until {
                break;
            }
        }
        let done = self.next >= self.lines;
        if done {
            // Let go of what was only for setting it.
            self.words.end_frame();
            self.notes.end_frame();
        }
        done
    }

    fn part(&mut self, kind: Kind, inside: Option<usize>) -> usize {
        self.parts.push(print::Part { kind, inside });
        self.parts.len() - 1
    }

    fn line(&mut self, editor: &Editor, number: usize, window: &Window) {
        let view = editor.marks().line(number);
        let note = editor
            .highlights
            .notes
            .iter()
            .find(|note| {
                note.range.contains(&view.range.start) && self.referred.contains(&note.number)
            })
            .map(|note| note.number);
        // Where a note ends, there are often blank lines that are still its own.
        let mut around = match (self.note.take(), note) {
            (Some((open, around)), Some(now)) if open == now => around,
            (_, Some(_)) => Around {
                inside: Some(self.part(Kind::Footnote, None)),
                ..Around::default()
            },
            (_, None) => std::mem::take(&mut self.around),
        };
        let bits = self.bits(editor, &view, number, note.is_some(), &mut around, window);
        match note {
            Some(note) => {
                self.footnotes.entry(note).or_default().extend(bits);
                self.note = Some((note, around));
            }
            None => {
                self.body.extend(bits);
                self.around = around;
            }
        }
    }

    /// A line of the note as what goes on a page.
    fn bits(
        &mut self,
        editor: &Editor,
        view: &LineView,
        number: usize,
        foot: bool,
        around: &mut Around,
        window: &Window,
    ) -> Vec<Bit> {
        let sort = match &view.kind {
            // Its ground says that it is code.
            LineKind::Opening(_) | LineKind::Closing => {
                around.open = None;
                around.blank = false;
                return Vec::new();
            }
            LineKind::Under => return Vec::new(),
            LineKind::Rule => Sort::Rule,
            LineKind::Picture(_) => Sort::Picture,
            LineKind::Row(table, _) => Sort::Table(*table),
            LineKind::Code => match around.open {
                Some((sort @ Sort::Code(_), _)) if !around.blank => sort,
                _ => Sort::Code(number),
            },
            LineKind::Title(_) => Sort::Words,
            LineKind::Words => match view.mark {
                Mark::Heading(level) => Sort::Heading(level),
                Mark::Bullet | Mark::Number(_) | Mark::Task(_) => Sort::Item,
                Mark::None | Mark::Note(_) => Sort::Words,
            },
        };
        let shaper = if foot { &self.notes } else { &self.words };
        let line = shaper.line(editor, number, window);
        let empty = line.words.text.trim().is_empty() && line.marker.is_none();
        if sort == Sort::Words && empty {
            around.blank = true;
            around.open = None;
            return Vec::new();
        }

        // The quotes and lists it is in.
        let before = around.quotes.clone();
        if view.quote != around.quotes.len() {
            around.quotes.truncate(view.quote);
            around.lists.clear();
            around.open = None;
            while around.quotes.len() < view.quote {
                let inside = around.quotes.last().copied().or(around.inside);
                let quote = self.part(Kind::Quote, inside);
                around.quotes.push(quote);
            }
        }
        let depth = view.depth.saturating_sub(usize::from(foot));
        around.lists.truncate(depth);
        let mut marker = None;
        if sort == Sort::Item && depth > 0 {
            let counted = matches!(view.mark, Mark::Number(_));
            let mut same = None;
            if around.lists.len() == depth {
                let list = around.lists.pop();
                same = list.filter(|list| list.counted == counted);
            }
            let inside = around.inside();
            let part = match same {
                Some(list) => list.part,
                None => self.part(Kind::List { counted }, inside),
            };
            let item = self.part(Kind::Item, Some(part));
            marker = Some(self.part(Kind::Marker, Some(item)));
            let body = self.part(Kind::Body, Some(item));
            around.lists.push(List {
                part,
                counted,
                body,
            });
        }

        // What it is itself.
        let goes_on = around.open.filter(|(open, _)| match sort {
            Sort::Words => matches!(open, Sort::Words | Sort::Item) && !around.blank,
            Sort::Code(_) | Sort::Table(_) => *open == sort,
            _ => false,
        });
        let part = match goes_on {
            Some((_, part)) => part,
            None => {
                let kind = match sort {
                    Sort::Words | Sort::Item | Sort::Caption | Sort::Rule => Kind::Words,
                    Sort::Heading(level) => Kind::Heading(level, line.words.text.trim().into()),
                    Sort::Code(_) => Kind::Code,
                    Sort::Table(_) => Kind::Table,
                    Sort::Picture => Kind::Picture(None),
                };
                let inside = around.inside();
                self.part(kind, inside)
            }
        };
        around.open = Some((sort, part));

        let gap = gap(around, sort, &before);
        if gap > px(0.) || goes_on.is_none() {
            around.group += 1;
        }
        let k = if foot { NOTE_ROW } else { ROW } / SET_ROW;
        let bit = Bit {
            quotes: around.quotes.clone(),
            group: around.group,
            ..Bit::default()
        };
        let mut bits = match sort {
            Sort::Table(table) => self.row(editor, &line, (table, part), bit, k),
            Sort::Picture => self.picture(editor, view, &line, part, bit, k, foot, window),
            _ => self.rows(editor, view, &line, (part, marker), bit, k, foot),
        };
        if let Some(first) = bits.first_mut() {
            first.gap = gap;
        }
        let last = bits.len().saturating_sub(1);
        for (ix, bit) in bits.iter_mut().enumerate() {
            match sort {
                Sort::Heading(level) => {
                    bit.keep = true;
                    if ix == 0 {
                        bit.heading = Some((level, line.words.text.trim().to_owned()));
                    }
                }
                Sort::Code(code) => bit.code = Some((code, (line.indent - PRINTED_EDGE) * k)),
                // Its name stays above what it says.
                _ if matches!(view.kind, LineKind::Title(_)) => bit.keep = ix == last,
                _ => {}
            }
        }
        around.last = Some(if sort == Sort::Picture && last > 0 {
            Sort::Caption
        } else {
            sort
        });
        around.blank = false;
        bits
    }

    /// The rows of a line of words, with what is before them.
    #[expect(clippy::too_many_arguments)]
    fn rows(
        &mut self,
        editor: &Editor,
        view: &LineView,
        line: &Line,
        (part, marker): (usize, Option<usize>),
        bit: Bit,
        k: f32,
        foot: bool,
    ) -> Vec<Bit> {
        let rows = line.words.breaks.len() + 1;
        let mut bits: Vec<_> = (0..rows)
            .map(|_| Bit {
                height: line.row_height * k,
                ..bit.copy()
            })
            .collect();
        let shaper = if foot { &self.notes } else { &self.words };
        let (em, rise, theme) = (shaper.typography.size, shaper.rise, shaper.theme);
        let baseline = line.row_height / 2. + rise * line.setting.scale;
        if let Some(before) = &line.marker {
            let mut from = Spot::plain(before, line.marker_x, baseline, k);
            from.part = Some(marker.unwrap_or(part));
            draw(&from, |_, ink| bits[0].inks.push(ink));
        }
        let origin = point(px(0.), px(0.));
        let sign = line.formatted.as_ref().and_then(|line| line.sign);
        let mut sign_ink = |drawing| {
            bits[0].inks.push(Ink {
                part: marker,
                drawing,
            });
        };
        match sign {
            Some(Sign::Bullet(depth)) => {
                let mut dot = scaled(bullet_bounds(line, origin, em, rise), k);
                // Nearer the edge that the words around the list start at.
                dot.origin.x -= px(3.);
                let round = depth < 3;
                if !round {
                    dot.origin.y = dot.center().y - HAIR / 2.;
                    dot.size.height = HAIR;
                }
                sign_ink(Drawing::Box {
                    corner: if round { dot.size.width / 2. } else { px(0.) },
                    bounds: dot,
                    fill: (depth != 2).then_some(theme.accent),
                    edge: (depth == 2).then_some((HAIR, theme.accent)),
                });
            }
            Some(Sign::Task(done)) => {
                let bounds = scaled(sign_bounds(line, origin, em, rise), k);
                sign_ink(Drawing::Box {
                    bounds,
                    corner: em * 0.2 * k,
                    fill: done.then_some(theme.accent),
                    edge: (!done).then_some((px(0.85), theme.soft)),
                });
                if done {
                    let at = |(x, y)| {
                        let across = bounds.size;
                        bounds.origin + point(across.width * x, across.height * y)
                    };
                    sign_ink(Drawing::Stroke {
                        points: TICK.map(at).into(),
                        width: px(1.),
                        color: theme.paper,
                    });
                }
            }
            Some(Sign::Rule) => bits[0].inks.push(Ink {
                part: None,
                drawing: Drawing::Box {
                    bounds: Bounds::from_corners(
                        point(line.indent * k, line.row_height * k / 2.),
                        point(COLUMN, line.row_height * k / 2. + HAIR),
                    ),
                    corner: px(0.),
                    fill: Some(blend(theme.paper, theme.ink, 0.38)),
                    edge: None,
                },
            }),
            Some(Sign::Picture(_)) | None => {}
        }
        let map = view.map();
        // Before the first word of a footnote stands its number.
        let shown = map.show(&line.text).len();
        let number = if view.is_whole() {
            0
        } else {
            line.words.text.len().saturating_sub(shown)
        };
        let to_file = |at: usize| line.start + map.letter(at.saturating_sub(number));
        let from = Spot {
            part: Some(part),
            ..Spot::plain(&line.words, line.indent, baseline, k)
        };
        self.letters(
            editor,
            &from,
            &line.words,
            view.range.clone(),
            &to_file,
            &mut bits,
        );
        bits
    }

    /// The words of a line or of a cell, with their links and references.
    fn letters(
        &mut self,
        editor: &Editor,
        from: &Spot,
        words: &Part,
        range: Range<usize>,
        to_file: &dyn Fn(usize) -> usize,
        bits: &mut [Bit],
    ) {
        let links = editor.marks().links_over(range.clone());
        let addresses = &editor.highlights.addresses;
        let after = addresses.partition_point(|it| it.range.start < range.end);
        let first = addresses.partition_point(|it| it.range.end <= range.start);
        let mut goes = Vec::new();
        let mut at = 0;
        for run in &words.runs {
            let place = to_file(at);
            at += run.len;
            let link = links.iter().find(|link| link.words.contains(&place));
            let bare = || {
                let found = addresses[first.min(after)..after].iter();
                let mut found = found.filter(|it| it.range.contains(&place));
                found.next().map(|it| (it.range.start, it.to.clone()))
            };
            let to = link
                .map(|link| (link.range.start, link.address.clone()))
                .or_else(bare)
                .filter(|(_, to)| can_be_followed(to));
            goes.push(to.map(|(start, to)| {
                let part = match self.links.get(&start) {
                    Some(part) => *part,
                    None => {
                        let part = self.part(Kind::Link, from.part);
                        self.links.insert(start, part);
                        part
                    }
                };
                (to, part)
            }));
            let references = &editor.highlights.references;
            let before = references.partition_point(|it| it.range.end <= place);
            let note = references
                .get(before)
                .filter(|it| it.range.contains(&place))
                .and_then(|it| number_of(&editor.highlights, &it.name))
                .filter(|number| self.referred.contains(number));
            if let Some(note) = note {
                // The row it is on is known when its letters are drawn.
                goes.last_mut().map(|it| it.take());
                let row = words.breaks.partition_point(|(start, _)| *start < at);
                let row = row.min(bits.len() - 1);
                if !bits[row].notes.contains(&note) {
                    bits[row].notes.push(note);
                }
            }
        }
        let rows = bits.len();
        for stretch in &words.stretches() {
            let row = stretch.row.min(rows - 1);
            let to = goes.get(stretch.run).and_then(Option::as_ref);
            let part = to.map_or(from.part, |(_, part)| Some(*part));
            let here = Spot { part, ..*from };
            let mut inks = Vec::new();
            let (left, right) = here.stretch(words, stretch, &mut inks);
            bits[row].inks.extend(inks);
            if let Some((to, part)) = to {
                let height = bits[row].height;
                let links = &mut bits[row].links;
                let around = Bounds::from_corners(point(left, px(0.)), point(right, height));
                match links.last_mut() {
                    Some(last) if last.part == Some(*part) => {
                        last.bounds = last.bounds.union(&around);
                    }
                    _ => links.push(Link {
                        bounds: around,
                        to: to.clone(),
                        part: Some(*part),
                    }),
                }
            }
        }
    }

    /// A row of a table, whole, or a row of letters at a time if no page could
    /// hold it.
    fn row(
        &mut self,
        editor: &Editor,
        line: &Line,
        (table, part): (usize, usize),
        bit: Bit,
        k: f32,
    ) -> Vec<Bit> {
        let Some(grid) = &line.grid else {
            return Vec::new();
        };
        let number = grid.row.unwrap_or(0);
        let levels = line.rows.iter().map(|row| row.level + 1).max().unwrap_or(1);
        let mut bits: Vec<_> = (0..levels)
            .map(|_| Bit {
                height: line.row_height * k,
                table: Some((table, number, (grid.edges[0] + CELL_EDGE.width) * k)),
                ..bit.copy()
            })
            .collect();
        let row = self.part(Kind::Row, Some(part));
        let baseline = line.row_height / 2. + self.words.rise * line.setting.scale;
        for (ix, cell) in line.cells.iter().enumerate() {
            let kind = if number == 0 {
                Kind::Column
            } else {
                Kind::Cell
            };
            let part = self.part(kind, Some(row));
            let shifts = line.shifts(ix);
            let from = Spot {
                part: Some(part),
                shifts: &shifts,
                ..Spot::plain(&cell.words, cell.left, baseline, k)
            };
            let to_file = |at| line.start + cell.hidden.letter(at);
            let range = line.start + cell.range.start..line.start + cell.range.end;
            self.letters(editor, &from, &cell.words, range, &to_file, &mut bits);
        }
        let edge = CELL_EDGE.height * k;
        let height = line.row_height * k * levels as f32 + edge * 2.;
        if height > Paper::Letter.size().height / 3. {
            return bits;
        }
        let mut whole = bit.copy();
        whole.height = height;
        whole.table = bits[0].table;
        whole.keep = number == 0;
        for (level, bit) in bits.into_iter().enumerate() {
            let down = edge + line.row_height * k * level as f32;
            let by = point(px(0.), down);
            whole.inks.extend(bit.inks.iter().map(|ink| moved(ink, by)));
            whole.links.extend(bit.links.into_iter().map(|link| Link {
                bounds: link.bounds + by,
                ..link
            }));
            whole.notes.extend(bit.notes);
        }
        vec![whole]
    }

    #[expect(clippy::too_many_arguments)]
    fn picture(
        &mut self,
        editor: &Editor,
        view: &LineView,
        line: &Line,
        part: usize,
        bit: Bit,
        k: f32,
        foot: bool,
        window: &Window,
    ) -> Vec<Bit> {
        let LineKind::Picture(ix) = view.kind else {
            return Vec::new();
        };
        let picture = &editor.highlights.pictures[ix];
        let words = picture.words.trim();
        let shaper = if foot { &self.notes } else { &self.words };
        let theme = shaper.theme;
        let place = self.places.get(&picture.address).copied();
        let sign = line.formatted.as_ref().and_then(|line| line.sign);
        let here = matches!(editor.pictures.look(&picture.address).0, Look::Here(_));
        let (Some(place), Some(Sign::Picture(own)), true) = (place, sign, here) else {
            // Its name stands for it.
            self.parts[part].kind = Kind::Words;
            let mut bit = bit;
            bit.height = shaper.line_height * k;
            if let Some(name) = &line.marker {
                let baseline = shaper.line_height / 2. + shaper.rise;
                let mut from = Spot::plain(name, line.indent, baseline, k);
                let web = can_be_followed(&picture.address);
                let link = web.then(|| self.part(Kind::Link, Some(part)));
                from.part = link.or(Some(part));
                draw(&from, |_, ink| bit.inks.push(ink));
                if web {
                    bit.links.push(Link {
                        bounds: Bounds::new(
                            point(line.indent * k, px(0.)),
                            size(name.layout.width * k, bit.height),
                        ),
                        to: picture.address.clone(),
                        part: link,
                    });
                }
            }
            return vec![bit];
        };
        self.parts[part].kind = Kind::Picture(Some(words.to_owned()).filter(|it| !it.is_empty()));
        let left = line.indent * k;
        let mut whole = bit.copy();
        whole.height = own.height * k;
        whole.inks.push(Ink {
            part: Some(part),
            drawing: Drawing::Picture {
                bounds: Bounds::new(point(left, px(0.)), size(own.width * k, own.height * k)),
                corner: px(3.),
                picture: place,
            },
        });
        let mut bits = vec![whole];
        // The name of its file says nothing to a reader.
        let file = self.pictures[place].file.as_ref();
        let stem = file.and_then(|file| file.file_stem());
        let named = stem.is_some_and(|stem| stem.to_string_lossy() == words);
        if words.is_empty() || named {
            return bits;
        }
        bits[0].keep = true;
        let wrap = Some(shaper.width - line.indent);
        let caption = shaper.say_in(words, CAPTION / k, theme.soft, wrap, window);
        let rows = caption.breaks.len() + 1;
        let baseline =
            shaper.line_height / 2. + shaper.rise * (CAPTION / k / shaper.typography.size);
        let first = bits.len();
        for row in 0..rows {
            bits.push(Bit {
                height: shaper.line_height * k * BLOCK_SCALE,
                gap: if row == 0 { UNDER_PICTURE } else { px(0.) },
                keep: row + 1 < rows,
                ..bit.copy()
            });
        }
        // Its words are the picture's own, which has said them already.
        let from = Spot::plain(&caption, line.indent, baseline * BLOCK_SCALE, k);
        draw(&from, |row, ink| {
            bits[first + row.min(rows - 1)].inks.push(ink)
        });
        bits
    }

    /// What there is so far, on pages.
    pub fn book(&self, title: &str, paper: Paper, numbers: bool) -> Book {
        let across = paper.size();
        let mut press = Press {
            setter: self,
            keeps: keeps(&self.body),
            room: across.height - ABOVE - BELOW,
            left: (across.width - COLUMN) / 2.,
            sheets: Vec::new(),
            headings: Vec::new(),
            placed: Vec::new(),
            down: px(0.),
            foot: VecDeque::new(),
            told: HashSet::new(),
        };
        press.run();
        let (mut sheets, headings) = (press.sheets, press.headings);
        if sheets.is_empty() {
            sheets.push(Sheet::default());
        }
        if numbers {
            for (ix, sheet) in sheets.iter_mut().enumerate() {
                let right = across.width - (across.width - COLUMN) / 2.;
                self.number(ix + 1, point(right, across.height - NUMBER_ABOVE), sheet);
            }
        }
        Book {
            title: title.to_owned(),
            paper: across,
            sheets: sheets.into_iter().map(Arc::new).collect(),
            headings,
            parts: Arc::new(self.parts.clone()),
            pictures: self.pictures.clone(),
        }
    }

    fn number(&self, number: usize, right: Point<Pixels>, sheet: &mut Sheet) {
        let digits = number.to_string().into_bytes();
        let mut at = right;
        for digit in digits.into_iter().rev() {
            let (inks, width) = &self.digits[usize::from(digit - b'0')];
            at.x -= *width;
            sheet.inks.extend(inks.iter().map(|ink| moved(ink, at)));
        }
    }

    /// The pictures, for the screen to let go of.
    pub fn images(&self) -> impl Iterator<Item = Arc<RenderImage>> {
        self.pictures.iter().map(|picture| picture.image.clone())
    }
}

impl Bit {
    /// The same with nothing on it.
    fn copy(&self) -> Self {
        Self {
            quotes: self.quotes.clone(),
            group: self.group,
            ..Self::default()
        }
    }
}

/// The footnotes the text refers to, or that one of these does. The others stay
/// where they are.
fn referred(highlights: &Highlights) -> HashSet<usize> {
    let from = |at: usize| {
        let mut notes = highlights.notes.iter();
        notes
            .find(|note| note.range.contains(&at))
            .map(|note| note.number)
    };
    let links: Vec<_> = highlights
        .references
        .iter()
        .filter_map(|it| Some((from(it.range.start), number_of(highlights, &it.name)?)))
        .collect();
    let mut found = HashSet::new();
    loop {
        let before = found.len();
        for (from, to) in &links {
            if from.is_none_or(|from| found.contains(&from)) {
                found.insert(*to);
            }
        }
        if found.len() == before {
            return found;
        }
    }
}

/// On paper only the web can be reached. Anything else, a script say, is words.
fn can_be_followed(address: &str) -> bool {
    let start = address.split_once(':').map_or("", |(start, _)| start);
    ["http", "https", "mailto"]
        .iter()
        .any(|known| start.eq_ignore_ascii_case(known))
}

fn number_of(highlights: &Highlights, name: &str) -> Option<usize> {
    let mut notes = highlights.notes.iter();
    notes.find(|note| note.name == name).map(|note| note.number)
}

/// Above a line, from what it is and what was before it.
fn gap(around: &Around, sort: Sort, quotes: &[usize]) -> Pixels {
    let Some(last) = around.last else {
        return px(0.);
    };
    if let (Sort::Code(a), Sort::Code(b)) | (Sort::Table(a), Sort::Table(b)) = (last, sort)
        && a == b
    {
        return px(0.);
    }
    let after = match last {
        Sort::Heading(1) => px(23.5),
        Sort::Heading(2) => px(8.),
        Sort::Heading(_) => px(3.5),
        Sort::Code(_) => CODE,
        Sort::Table(_) | Sort::Picture | Sort::Caption => BLOCK,
        Sort::Rule => RULE,
        Sort::Words | Sort::Item => px(0.),
    };
    let before = match sort {
        Sort::Heading(1) => px(28.),
        Sort::Heading(2) => px(24.),
        Sort::Heading(_) => px(20.5),
        Sort::Code(_) => CODE,
        Sort::Table(_) | Sort::Picture | Sort::Caption => BLOCK,
        Sort::Rule => RULE,
        Sort::Words | Sort::Item => px(0.),
    };
    let beside = if quotes == around.quotes {
        px(0.)
    } else if quotes.first() == around.quotes.first() {
        PARAGRAPH
    } else {
        QUOTE
    };
    let heading = matches!(last, Sort::Heading(_));
    // A heading stands close to what it is for.
    let before = if heading { before.min(BLOCK) } else { before };
    let most = after.max(before).max(beside);
    if most > px(0.) {
        most
    } else if around.blank {
        PARAGRAPH
    } else if sort == Sort::Item {
        ITEM
    } else {
        px(0.)
    }
}

/// Which bits stay with the one after them: also the first and the last two rows
/// of whatever has several.
fn keeps(bits: &[Bit]) -> Vec<bool> {
    let mut keeps: Vec<bool> = bits.iter().map(|bit| bit.keep).collect();
    let mut start = 0;
    for group in bits.chunk_by(|a, b| a.group == b.group && a.table.is_none()) {
        let end = start + group.len();
        if group.len() > 1 {
            keeps[start] = true;
            keeps[end - 2] = true;
        }
        start = end;
    }
    keeps
}

/// Divides the bits among pages.
struct Press<'a> {
    setter: &'a Setter,
    keeps: Vec<bool>,
    room: Pixels,
    left: Pixels,
    sheets: Vec<Sheet>,
    headings: Vec<Heading>,
    /// What is on the page so far, each with its top. The first row of a table
    /// that goes on is there again, but isn't said again.
    placed: Vec<(usize, Pixels, bool)>,
    down: Pixels,
    /// The rows of footnotes that are still to be put at the foot of a page.
    foot: VecDeque<(usize, usize)>,
    told: HashSet<usize>,
}

impl<'a> Press<'a> {
    fn run(&mut self) {
        let setter = self.setter;
        let bits = &setter.body;
        let mut ix = 0;
        while ix < bits.len() {
            let mut end = ix;
            while self.keeps[end] && end + 1 < bits.len() {
                end += 1;
            }
            let chain = ix..end + 1;
            let bottom = self.bottom(chain.clone());
            let notes = self.notes(chain.clone());
            let all = self.foot.iter().chain(&notes).copied().collect::<Vec<_>>();
            let whole = bottom + self.tall(&all) <= self.room;
            let least = bottom + self.tall(&all[..all.len().min(LEAST)]) <= self.room;
            let early = self.down < self.room * 0.6;
            if whole || least && (self.placed.is_empty() || early) {
                chain.for_each(|ix| self.place(ix));
            } else if !self.placed.is_empty() {
                self.end();
                continue;
            } else {
                // No page can hold it all, so it is cut after all.
                self.place(ix);
                while ix < end && self.fits(ix + 1) {
                    ix += 1;
                    self.place(ix);
                }
                ix += 1;
                continue;
            }
            ix = end + 1;
        }
        if !self.placed.is_empty() {
            self.end();
        }
        while !self.foot.is_empty() {
            self.end();
        }
    }

    fn fits(&self, ix: usize) -> bool {
        let notes = self.notes(ix..ix + 1);
        let all: Vec<_> = self.foot.iter().chain(&notes).copied().collect();
        let least = &all[..all.len().min(LEAST)];
        self.bottom(ix..ix + 1) + self.tall(least) <= self.room
    }

    /// Above a bit, from what is before it on the page.
    fn above(&self, ix: usize, before: Option<usize>) -> Pixels {
        let bits = &self.setter.body;
        let code = |ix: usize| bits[ix].code.map(|(code, _)| code);
        let Some(before) = before else {
            let pad = if code(ix).is_some() { CODE_PAD } else { px(0.) };
            return pad + self.again(ix).map_or(px(0.), |head| bits[head].height);
        };
        let mut gap = bits[ix].gap;
        if code(before) != code(ix) {
            gap += CODE_PAD
                * (usize::from(code(before).is_some()) + usize::from(code(ix).is_some())) as f32;
        }
        gap
    }

    /// The first row of the table that goes on with this bit on a new page.
    fn again(&self, ix: usize) -> Option<usize> {
        let bits = &self.setter.body;
        let (table, row, _) = bits[ix].table?;
        let head = (0..ix)
            .rev()
            .take_while(|ix| bits[*ix].table.is_some_and(|(other, ..)| other == table));
        let head = head.last().filter(|_| row > 0)?;
        let whole = bits[head].table.is_some_and(|(_, row, _)| row == 0) && bits[head].keep;
        (whole && bits[head].height + bits[ix].height <= self.room).then_some(head)
    }

    /// How far down the page some bits would reach.
    fn bottom(&self, chain: Range<usize>) -> Pixels {
        let bits = &self.setter.body;
        let mut before = self.placed.last().map(|(ix, ..)| *ix);
        let mut down = self.down;
        for ix in chain {
            down += self.above(ix, before) + bits[ix].height;
            before = Some(ix);
        }
        let code = before.is_some_and(|ix| bits[ix].code.is_some());
        down + if code { CODE_PAD } else { px(0.) }
    }

    /// The rows of the footnotes that some bits are the first to refer to.
    fn notes(&self, chain: Range<usize>) -> Vec<(usize, usize)> {
        let mut found: Vec<usize> = Vec::new();
        let mut look: VecDeque<usize> = self.setter.body[chain]
            .iter()
            .flat_map(|bit| bit.notes.iter().copied())
            .collect();
        while let Some(note) = look.pop_front() {
            if self.told.contains(&note) || found.contains(&note) {
                continue;
            }
            found.push(note);
            // One can refer to another.
            let rows = self.setter.footnotes.get(&note);
            look.extend(rows.into_iter().flatten().flat_map(|bit| &bit.notes));
        }
        let rows = |note: usize| {
            let rows = self.setter.footnotes.get(&note).map_or(0, Vec::len);
            (0..rows).map(move |row| (note, row))
        };
        found.into_iter().flat_map(rows).collect()
    }

    fn above_note(&self, (note, row): (usize, usize), first: bool) -> Pixels {
        match (first, row) {
            (true, _) => px(0.),
            (false, 0) => NOTE_GAP,
            (false, _) => self.setter.footnotes[&note][row].gap,
        }
    }

    /// How much of the page some footnotes take, with what is above them.
    fn tall(&self, notes: &[(usize, usize)]) -> Pixels {
        let mut tall = px(0.);
        for (ix, note) in notes.iter().enumerate() {
            tall += self.above_note(*note, ix == 0) + self.setter.footnotes[&note.0][note.1].height;
        }
        if notes.is_empty() {
            tall
        } else {
            tall + ABOVE_NOTES + UNDER_LINE
        }
    }

    fn place(&mut self, ix: usize) {
        let notes = self.notes(ix..ix + 1);
        self.told.extend(notes.iter().map(|(note, _)| *note));
        self.foot.extend(notes);
        let before = self.placed.last().map(|(ix, ..)| *ix);
        let top = self.down + self.above(ix, before);
        if before.is_none()
            && let Some(head) = self.again(ix)
        {
            self.placed.push((head, px(0.), true));
        }
        self.placed.push((ix, top, false));
        self.down = top + self.setter.body[ix].height;
    }

    /// Finishes a page: what is behind the words, the words, and the footnotes.
    fn end(&mut self) {
        let setter = self.setter;
        let bits = &setter.body;
        let theme = setter.words.theme;
        let placed = std::mem::take(&mut self.placed);
        let mut sheet = Sheet::default();
        let origin = point(self.left, ABOVE);
        let mut behind = |bounds: Bounds<Pixels>, corner, color| {
            sheet.inks.push(Ink {
                part: None,
                drawing: Drawing::Box {
                    bounds: bounds + origin,
                    corner,
                    fill: Some(color),
                    edge: None,
                },
            });
        };
        let bottom = |(ix, top, _): &(usize, Pixels, bool)| *top + bits[*ix].height;
        for group in placed.chunk_by(|a, b| bits[a.0].code == bits[b.0].code) {
            if let (Some((_, left)), [first, .., last] | [first @ last]) =
                (bits[group[0].0].code, group)
            {
                let from = point(left, first.1 - CODE_PAD);
                let to = point(COLUMN, bottom(last) + CODE_PAD);
                behind(Bounds::from_corners(from, to), px(3.5), theme.list);
            }
        }
        let deepest = placed.iter().map(|(ix, ..)| bits[*ix].quotes.len()).max();
        for level in 0..deepest.unwrap_or(0) {
            let quote = |ix: usize| bits[ix].quotes.get(level);
            for group in placed.chunk_by(|a, b| quote(a.0) == quote(b.0)) {
                if let (Some(_), [first, .., last] | [first @ last]) = (quote(group[0].0), group) {
                    let left = PRINTED_QUOTE * (ROW / SET_ROW) * level as f32;
                    let from = point(left, first.1);
                    let to = point(left + px(1.), bottom(last));
                    behind(Bounds::from_corners(from, to), px(0.), theme.accent);
                }
            }
        }
        for pair in placed.windows(2) {
            let [(above, ..), (ix, top, _)] = pair else {
                continue;
            };
            if let (Some((table, before, _)), Some((other, row, left))) =
                (bits[*above].table, bits[*ix].table)
                && table == other
                && before != row
            {
                // The line under the names of the columns is the strongest.
                let (color, height) = if before == 0 {
                    (blend(theme.paper, theme.ink, 0.7), px(0.8))
                } else {
                    (theme.line, HAIR)
                };
                let line =
                    Bounds::new(point(left, *top - height / 2.), size(COLUMN - left, height));
                behind(line, px(0.), color);
            }
        }
        for (ix, top, again) in &placed {
            let bit = &bits[*ix];
            let at = origin + point(px(0.), *top);
            if let Some((level, text)) = &bit.heading {
                self.headings.push(Heading {
                    level: *level,
                    text: text.clone(),
                    sheet: self.sheets.len(),
                    top: at.y,
                });
            }
            add(bit, at, *again, &mut sheet);
        }
        self.end_foot(&mut sheet, origin);
        self.sheets.push(sheet);
        self.down = px(0.);
    }

    /// As many rows of the footnotes as there is room for, at the very foot.
    fn end_foot(&mut self, sheet: &mut Sheet, origin: Point<Pixels>) {
        let room = self.room - self.down;
        let all: Vec<_> = self.foot.iter().copied().collect();
        let mut count = all.len();
        while count > 1 && self.tall(&all[..count]) > room {
            count -= 1;
        }
        if count == 0 {
            return;
        }
        let here = &all[..count];
        let mut top = self.room - self.tall(here) + ABOVE_NOTES;
        let line = Bounds::new(origin + point(px(0.), top), size(NOTE_LINE, HAIR));
        sheet.inks.push(Ink {
            part: None,
            drawing: Drawing::Box {
                bounds: line,
                corner: px(0.),
                fill: Some(self.setter.words.theme.line),
                edge: None,
            },
        });
        top += UNDER_LINE;
        for (ix, note) in here.iter().enumerate() {
            let bit = &self.setter.footnotes[&note.0][note.1];
            top += self.above_note(*note, ix == 0);
            add(bit, origin + point(px(0.), top), false, sheet);
            top += bit.height;
        }
        self.foot.drain(..count);
    }
}

/// Puts a bit on a page. If it is there again, nobody has to hear it again.
fn add(bit: &Bit, at: Point<Pixels>, again: bool, sheet: &mut Sheet) {
    sheet.inks.extend(bit.inks.iter().map(|ink| Ink {
        part: ink.part.filter(|_| !again),
        ..moved(ink, at)
    }));
    let links = bit.links.iter().filter(|_| !again);
    sheet.links.extend(links.map(|link| Link {
        bounds: link.bounds + at,
        ..link.clone()
    }));
}

fn moved(ink: &Ink, by: Point<Pixels>) -> Ink {
    let mut ink = ink.clone();
    match &mut ink.drawing {
        Drawing::Letters(letters) => {
            for letter in &mut letters.letters {
                letter.at += by;
            }
        }
        Drawing::Box { bounds, .. } | Drawing::Picture { bounds, .. } => *bounds = *bounds + by,
        Drawing::Stroke { points, .. } => {
            for point in points {
                *point += by;
            }
        }
    }
    ink
}

fn scaled(bounds: Bounds<Pixels>, k: f32) -> Bounds<Pixels> {
    Bounds::new(
        point(bounds.origin.x * k, bounds.origin.y * k),
        size(bounds.size.width * k, bounds.size.height * k),
    )
}

/// Where shaped words go.
#[derive(Clone, Copy)]
struct Spot<'a> {
    words: &'a Rc<Part>,
    left: Pixels,
    baseline: Pixels,
    /// How far each row is moved.
    shifts: &'a [Pixels],
    /// How much smaller they are on paper.
    k: f32,
    part: Option<usize>,
}

impl<'a> Spot<'a> {
    fn plain(words: &'a Rc<Part>, left: Pixels, baseline: Pixels, k: f32) -> Self {
        Self {
            words,
            left,
            baseline,
            shifts: &[],
            k,
            part: None,
        }
    }

    /// Letters that are alike, with the lines under them or through them. Where
    /// they start and end.
    fn stretch(
        &self,
        words: &Part,
        stretch: &super::part::Stretch,
        inks: &mut Vec<Ink>,
    ) -> (Pixels, Pixels) {
        let k = self.k;
        let shift = self.shifts.get(stretch.row).copied().unwrap_or(px(0.));
        let left = self.left + shift;
        let place = |x: Pixels, up: Pixels| point((left + x) * k, (self.baseline - up) * k);
        let letters: Vec<Letter> = stretch
            .letters
            .iter()
            .map(|(id, at, says)| Letter {
                id: id.0,
                at: place(at.x, stretch.up - at.y),
                says: says.clone(),
            })
            .collect();
        let Some(run) = words.runs.get(stretch.run) else {
            return (px(0.), px(0.));
        };
        let from = letters.first().map_or(px(0.), |letter| letter.at.x);
        // A space at the end of a row has nothing under it.
        let blank = |letter: &&Letter| words.text[letter.says.clone()].trim().is_empty();
        let spaces = letters.iter().rev().take_while(blank).last();
        let right = spaces.map_or((left + stretch.right) * k, |letter| letter.at.x);
        let size = stretch.size * k;
        let base = (self.baseline - stretch.up) * k;
        let mut line = |y: Pixels, color: Hsla| {
            if right > from {
                inks.push(Ink {
                    part: None,
                    drawing: Drawing::Box {
                        bounds: Bounds::from_corners(point(from, y), point(right, y + HAIR)),
                        corner: px(0.),
                        fill: Some(color),
                        edge: None,
                    },
                });
            }
        };
        if let Some(under) = &run.underline {
            line(base + size * 0.16, under.color.unwrap_or(run.color));
        }
        if let Some(through) = &run.strikethrough {
            line(base - size * 0.25, through.color.unwrap_or(run.color));
        }
        inks.push(Ink {
            part: self.part,
            drawing: Drawing::Letters(Letters {
                font: stretch.font,
                size,
                color: run.color,
                emoji: stretch.emoji,
                text: words.text.clone(),
                letters,
            }),
        });
        (from, right)
    }
}

/// Every letter of some words, with the row it is on.
fn draw(from: &Spot, mut ink: impl FnMut(usize, Ink)) {
    for stretch in &from.words.stretches() {
        let mut inks = Vec::new();
        from.stretch(from.words, stretch, &mut inks);
        inks.into_iter().for_each(|it| ink(stretch.row, it));
    }
}

/// Finds the styles of a note, for [`still`]. It can take a while.
pub fn read(text: &Rope) -> Highlights {
    markdown::highlight(&text.to_string())
}

#[cfg(all(test, target_os = "macos"))]
#[path = "print_tests.rs"]
mod tests;
