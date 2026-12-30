//! How the list goes from one order to the next. The rows that stay glide to
//! their new places, those that come are uncovered where the others make room,
//! and those that go are covered as it closes, so no two names ever cross. From
//! one view to another the rows there were go first, and then the others come.

use super::*;
use crate::ease::inert;
use crate::motion::{self, Feel, Moving, between};
use gpui::{Bounds, Hsla, Pixels, Size, UniformListDecoration};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// More rows than this between the first change and the last take their places
/// at once.
const MOST: usize = 4000;

/// What a row looks like, for drawing it once more when its note is gone.
#[derive(Clone)]
pub(super) struct Face {
    pub sign: Option<Sign>,
    pub title: SharedString,
    pub day: Option<SharedString>,
    pub left: f32,
    pub height: f32,
    pub open: bool,
    /// How much of a stroke it has for being on the other page.
    pub beside: f32,
    /// A folder that can't be reached.
    pub away: bool,
    /// How much of a light is on a folder that was just added.
    pub lit: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Sign {
    Folder {
        open: bool,
    },
    Note,
    /// No row of its own, but something said under one.
    Words,
}

/// A row as the last frame had it. Tops are from the start of the list.
#[derive(Clone)]
struct Drawn {
    key: u64,
    top: f32,
    strength: f32,
    /// It was on its way out already.
    gone: bool,
    face: Face,
}

/// What a list is of. Within one, rows are followed to their new places.
#[derive(Clone, PartialEq)]
struct About {
    view: View,
    shown: Shown,
    /// It has folders, whose rows are lower.
    tree: bool,
    /// It is what was found.
    found: bool,
}

/// From one list to another.
struct Turning {
    moving: Moving,
    /// The rows that were on screen, from its top.
    before: Vec<Drawn>,
    /// Which way they go, and how far.
    by: f32,
}

/// How a whole list is drawn: how far aside, and how strong.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Turn {
    pub left: f32,
    pub strength: f32,
}

/// The stroke beside the open note. At rest it belongs to the row, and between
/// two of them it is drawn by itself.
struct Stroke {
    key: Option<u64>,
    /// How far it still is from its row, in hundreds of points: a spring rests
    /// within a thousandth of what it counts in.
    away: Moving,
    strength: Moving,
    /// Where its row was last.
    top: f32,
    /// In this frame. None at rest.
    now: Option<(f32, f32)>,
}

const HUNDRED: f32 = 100.;

impl Default for Stroke {
    fn default() -> Self {
        Self {
            key: None,
            away: Moving::at(0.),
            strength: Moving::at(1.),
            top: 0.,
            now: None,
        }
    }
}

#[derive(Default)]
pub(super) struct Rows {
    about: Option<About>,
    turning: Option<Turning>,
    /// How far that has come in this frame.
    turned: f32,
    stroke: Stroke,
    /// What is said over the list and under it.
    pub says: There<&'static str>,
    pub more: There<String>,
    /// Which note or folder is on each row.
    keys: Vec<u64>,
    /// The list was worked out again since.
    pub stale: bool,
    drawn: Vec<Drawn>,
    /// How far the list was scrolled, and how high it was.
    scrolled: f32,
    room: f32,
    shift: Option<Shift>,
    /// How far the shift has come in this frame.
    part: f32,
}

/// From one order to the next.
struct Shift {
    moving: Moving,
    /// Rows before this one are the same in both.
    same: usize,
    /// And from these on, in the old order and the new.
    old_end: usize,
    new_end: usize,
    /// For the rows between, where they were and where they went.
    came_from: Vec<Option<usize>>,
    went_to: Vec<Option<usize>>,
    /// The rows that were on screen.
    before: HashMap<u64, Drawn>,
    old_keys: Vec<u64>,
    height: f32,
    room: f32,
    was_scrolled: f32,
    /// How much further down the old places are, now that the list has
    /// scrolled. Known once it is laid out.
    slid: Option<f32>,
}

/// Where and how to draw a row: from its own top, what shows of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spot {
    pub top: f32,
    pub shown: (f32, f32),
    pub strength: f32,
}

impl Spot {
    fn clip(top: f32, height: f32, from: f32, to: f32, strength: f32) -> Self {
        let start = (from - top).clamp(0., height);
        Self {
            top,
            shown: (start, (to - top).clamp(start, height)),
            strength,
        }
    }
}

pub(super) fn key(kind: &str, name: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    (kind, name).hash(&mut hasher);
    hasher.finish()
}

impl Rows {
    /// The list isn't on screen, so whatever happens to it needs no showing.
    pub fn away(&mut self) {
        self.about = None;
        self.shift = None;
        self.turning = None;
        self.stroke = Stroke::default();
        self.drawn.clear();
        self.stale = true;
    }

    /// The same note under another name keeps its row.
    pub fn renamed(&mut self, old: u64, new: u64) {
        for key in &mut self.keys {
            if *key == old {
                *key = new;
            }
        }
        if self.stroke.key == Some(old) {
            self.stroke.key = Some(new);
        }
        for row in &mut self.drawn {
            if row.key == old {
                row.key = new;
            }
        }
        if let Some(shift) = &mut self.shift
            && let Some(row) = shift.before.remove(&old)
        {
            shift.before.insert(new, row);
        }
    }

    fn follow(&mut self, about: About, keys: Vec<u64>, height: f32, tabs: [View; 3], cx: &App) {
        self.stale = false;
        let was = self.about.replace(about.clone());
        if keys == self.keys {
            return;
        }
        let old = std::mem::replace(&mut self.keys, keys);
        self.shift = None;
        // Nothing was on screen to go anywhere.
        let Some(was) = was.filter(|_| !cx.reduce_motion()) else {
            return;
        };
        if was != about {
            return self.turn_from(&was, &about, tabs, cx);
        }
        if !old.is_empty() {
            self.shift = self.shift_from(old, height);
            if let Some(shift) = &mut self.shift {
                let feel = if about.found {
                    motion::SEARCH
                } else {
                    shift.feel()
                };
                shift.moving.go(1., feel, cx);
            }
        }
    }

    fn turn_from(&mut self, was: &About, about: &About, tabs: [View; 3], cx: &App) {
        const ASIDE: f32 = 14.;
        let place = |view| tabs.iter().position(|it| *it == view);
        let by = match place(about.view).cmp(&place(was.view)) {
            std::cmp::Ordering::Less => -ASIDE,
            std::cmp::Ordering::Equal => 0.,
            std::cmp::Ordering::Greater => ASIDE,
        };
        let shown = self.turn().strength;
        let mut before: Vec<Drawn> = self.drawn.clone();
        for row in &mut before {
            row.top += self.scrolled;
            row.strength *= shown;
        }
        // Of two that are on their way, the one that shows more.
        if let Some(turning) = self.turning.take()
            && shown < 0.5
            && self.turned < 0.2
        {
            before = turning.before;
        }
        let feel = if was.view == about.view {
            motion::SEARCH
        } else {
            motion::VIEW
        };
        let mut moving = Moving::at(0.);
        moving.go(1., feel, cx);
        self.turning = Some(Turning { moving, before, by });
        self.turned = 0.;
    }

    pub fn turn(&self) -> Turn {
        let come = self.turning.as_ref().map_or(1., |_| {
            // Once most of the others are gone.
            ((self.turned - 0.3) / 0.7).clamp(0., 1.)
        });
        let by = self.turning.as_ref().map_or(0., |turning| turning.by);
        Turn {
            left: by * (1. - come),
            strength: come,
        }
    }

    /// The rows of the list there was, over this one.
    pub fn leaving(&self, theme: Theme) -> Option<impl IntoElement + use<>> {
        let turning = self.turning.as_ref()?;
        let gone = (self.turned * 2.5).min(1.);
        if gone >= 1. {
            return None;
        }
        let rows = turning.before.iter().map(|row| {
            let spot = Spot {
                top: row.top,
                shown: (0., row.face.height),
                strength: row.strength,
            };
            let el = div().id(("gone", row.key)).size_full();
            let el = row.face.clone().show(el, true, None, theme);
            placed(spot, row.face.height, el)
        });
        let rows = div()
            .absolute()
            .top_0()
            .left(px(-turning.by * gone))
            .size_full()
            .opacity(1. - gone)
            .children(rows.collect::<Vec<_>>());
        Some(inert(rows))
    }

    /// Sends the stroke to the row of the open note.
    fn follow_stroke(&mut self, open: Option<u64>, height: f32, window: &Window, cx: &App) {
        let place = |key: u64| self.keys.iter().position(|it| *it == key);
        let row = open.and_then(place);
        let top = row.map(|row| {
            let spot = self.spot(row, self.scrolled);
            spot.map_or(row as f32 * height, |spot| spot.top)
        });
        let known = self.stroke.key;
        // A note that isn't in this list has no stroke in it.
        let open = open.filter(|_| row.is_some());
        if self.turning.is_some() || self.drawn.is_empty() {
            self.stroke = Stroke {
                key: open,
                strength: Moving::at(if open.is_some() { 1. } else { 0. }),
                top: top.unwrap_or(0.),
                ..Stroke::default()
            };
            return;
        }
        if known != open {
            let was = known.and_then(|key| {
                let drawn = self.drawn.iter().find(|row| row.key == key && !row.gone);
                let place = || Some(self.keys.iter().position(|it| *it == key)? as f32 * height);
                drawn.map(|row| row.top).or_else(place)
            });
            let stroke = &mut self.stroke;
            stroke.key = open;
            match (was, top) {
                (Some(was), Some(top)) => {
                    let by = (was - top).clamp(-self.room, self.room);
                    stroke.away.push(by / HUNDRED, motion::MARK, cx);
                }
                (None, Some(_)) => {
                    stroke.away.jump(0.);
                    stroke.strength.jump(0.);
                }
                _ => {}
            }
            let there = if open.is_some() { 1. } else { 0. };
            stroke.strength.go(there, motion::MARK, cx);
        }
        let stroke = &mut self.stroke;
        if let Some(top) = top {
            stroke.top = top;
        }
        let (away, strength) = (stroke.away.now(window, cx), stroke.strength.now(window, cx));
        let moving = stroke.away.is_moving() || stroke.strength.is_moving();
        stroke.now = moving.then_some((away * HUNDRED, strength));
    }

    /// Whether the open note's row draws the stroke.
    pub fn stroked(&self) -> bool {
        self.stroke.now.is_none()
    }

    fn shift_from(&self, old: Vec<u64>, height: f32) -> Option<Shift> {
        let new = &self.keys;
        let same = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        let (old_rest, new_rest) = (&old[same..], &new[same..]);
        let after = old_rest
            .iter()
            .rev()
            .zip(new_rest.iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let (old_end, new_end) = (old.len() - after, new.len() - after);
        let (left, right) = (&old[same..old_end], &new[same..new_end]);
        let mut came_from = vec![None; right.len()];
        let mut went_to = vec![None; left.len()];
        if !left.is_empty() && !right.is_empty() {
            if left.len().max(right.len()) > MOST {
                return None;
            }
            let places: HashMap<u64, usize> = left
                .iter()
                .enumerate()
                .map(|(ix, key)| (*key, ix))
                .collect();
            let known: Vec<(usize, usize)> = right
                .iter()
                .enumerate()
                .filter_map(|(ix, key)| Some((ix, *places.get(key)?)))
                .collect();
            for (new, old) in in_order(&known) {
                came_from[new] = Some(same + old);
                went_to[old] = Some(same + new);
            }
        }
        let before = self.drawn.iter().map(|row| (row.key, row.clone()));
        Some(Shift {
            moving: Moving::at(0.),
            same,
            old_end,
            new_end,
            came_from,
            went_to,
            before: before.collect(),
            old_keys: old,
            height,
            room: self.room,
            was_scrolled: self.scrolled,
            slid: None,
        })
    }

    /// How high all of them are in this frame.
    pub fn high(&self, height: f32) -> f32 {
        let new = self.keys.len() as f32 * height;
        let Some(shift) = &self.shift else {
            return new;
        };
        let old = shift.old_keys.len() as f32 * height;
        new + (old - new).clamp(-shift.room, shift.room) * (1. - self.part)
    }

    /// Which row it is, wherever it goes.
    pub fn id(&self, row: usize) -> gpui::ElementId {
        let key = self.keys.get(row).map_or(row as u64, |key| *key);
        gpui::ElementId::NamedInteger("row".into(), key)
    }

    /// Where a row is in this frame, unless it is simply in its place.
    pub fn spot(&self, row: usize, scrolled: f32) -> Option<Spot> {
        let shift = self.shift.as_ref()?;
        let slid = shift.slid.unwrap_or(shift.was_scrolled - scrolled);
        if slid.abs() > shift.room {
            return None;
        }
        Some(shift.spot(&self.keys, row, slid, self.part))
    }
}

/// The longest run of rows that keep their order among themselves, from pairs
/// of a new place and an old one. The others are the ones that moved.
fn in_order(known: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut ends: Vec<usize> = Vec::new();
    let mut before = vec![None; known.len()];
    for (ix, (_, old)) in known.iter().enumerate() {
        let at = ends.partition_point(|end| known[*end].1 < *old);
        before[ix] = at.checked_sub(1).map(|at| ends[at]);
        if at == ends.len() {
            ends.push(ix);
        } else {
            ends[at] = ix;
        }
    }
    let mut run = Vec::with_capacity(ends.len());
    let mut next = ends.last().copied();
    while let Some(ix) = next {
        run.push(known[ix]);
        next = before[ix];
    }
    run.reverse();
    run
}

impl Shift {
    fn feel(&self) -> Feel {
        let (old, new) = (self.old_end - self.same, self.new_end - self.same);
        match (old, new) {
            (0, _) => motion::FOLDER,
            (1, 0) => motion::DELETE,
            (_, 0) => motion::FOLDER,
            _ => motion::MOVE,
        }
    }

    /// The old row that is this one now.
    fn old_of(&self, new: usize) -> Option<usize> {
        if new < self.same {
            Some(new)
        } else if new >= self.new_end {
            Some(new - self.new_end + self.old_end)
        } else {
            self.came_from[new - self.same]
        }
    }

    fn new_of(&self, old: usize) -> Option<usize> {
        if old < self.same {
            Some(old)
        } else if old >= self.old_end {
            Some(old - self.old_end + self.new_end)
        } else {
            self.went_to[old - self.same]
        }
    }

    fn start(&self, old: usize, slid: f32) -> f32 {
        let drawn = self.before.get(&self.old_keys[old]);
        // One that was only going has no place of its own to start from.
        let drawn = drawn.filter(|row| !row.gone);
        drawn.map_or(old as f32 * self.height, |row| row.top) + slid
    }

    /// Where a row that stays is by now. None goes further than the list is
    /// high: nobody sees where a folder of a thousand notes ends.
    fn top(&self, new: usize, old: usize, slid: f32, part: f32) -> f32 {
        let place = new as f32 * self.height;
        let away = (self.start(old, slid) - place).clamp(-self.room, self.room);
        place + away * (1. - part)
    }

    /// What is open to rows that come or go between two that stay. `count` of
    /// them have, or had, the room of `open` of their height.
    fn gap(&self, above: Option<f32>, below: Option<f32>, count: usize, open: f32) -> (f32, f32) {
        let from = above.map_or(0., |top| top + self.height);
        let all = count as f32 * self.height;
        let to = match below {
            Some(below) if all <= self.room => below,
            _ => from + all.min(self.room) * open,
        };
        (from, to)
    }

    fn spot(&self, keys: &[u64], row: usize, slid: f32, part: f32) -> Spot {
        let height = self.height;
        if let Some(old) = self.old_of(row) {
            return Spot {
                top: self.top(row, old, slid, part),
                shown: (0., height),
                strength: 1.,
            };
        }
        let stays = |row: usize| Some((row, self.old_of(row)?));
        let above = (0..row).rev().find_map(stays);
        let below = (row + 1..keys.len()).find_map(stays);
        let first = above.map_or(0, |(row, _)| row + 1);
        let last = below.map_or(keys.len(), |(row, _)| row);
        let top = |(new, old)| self.top(new, old, slid, part);
        let (from, to) = self.gap(above.map(top), below.map(top), last - first, part);
        // Called back before it was gone.
        let had = self.before.get(&keys[row]).map_or(0., |row| row.strength);
        let strength = between(had, 1., part);
        Spot::clip(row as f32 * height, height, from, to, strength)
    }

    /// The same for an old row that isn't in the new order, or not in its turn.
    fn going(&self, old: usize, had: f32, slid: f32, part: f32) -> Spot {
        let stays = |old: usize| Some((self.new_of(old)?, old));
        let above = (0..old).rev().find_map(stays);
        let below = (old + 1..self.old_keys.len()).find_map(stays);
        let first = above.map_or(0, |(_, old)| old + 1);
        let last = below.map_or(self.old_keys.len(), |(_, old)| old);
        let top = |(new, old)| self.top(new, old, slid, part);
        let (from, to) = self.gap(above.map(top), below.map(top), last - first, 1. - part);
        let strength = had * (1. - part);
        Spot::clip(self.start(old, slid), self.height, from, to, strength)
    }
}

impl Workspace {
    /// Before the list is drawn: sees what changed in it, and how far that is.
    pub(super) fn follow_rows(&mut self, window: &Window, cx: &App) {
        if self.rows.stale {
            let about = About {
                view: self.state.view,
                shown: self.state.shown.clone(),
                tree: !self.tree.is_empty(),
                found: self.is_found(),
            };
            let note = |ix: &usize| key("note", &self.notes[*ix].path.as_os_str());
            let tree = !self.tree.is_empty();
            let keys = if tree {
                let row = |branch: &sidebar::Branch| match branch {
                    sidebar::Branch::Folder { path, .. } => key("folder", &path.as_os_str()),
                    sidebar::Branch::Away { folder, second } => {
                        key("away", &(folder.as_os_str(), second))
                    }
                    sidebar::Branch::Note { ix, .. } => note(ix),
                };
                self.tree.iter().map(row).collect()
            } else {
                self.listed.iter().map(note).collect()
            };
            let height = sidebar::height(tree);
            self.rows
                .follow(about, keys, height, self.state.views(), cx);
        }
        let rows = &mut self.rows;
        rows.part = 1.;
        if let Some(shift) = &mut rows.shift {
            rows.part = shift.moving.now(window, cx);
            if !shift.moving.is_moving() {
                rows.shift = None;
            }
        }
        rows.turned = 1.;
        if let Some(turning) = &mut rows.turning {
            rows.turned = turning.moving.now(window, cx);
            if !turning.moving.is_moving() {
                rows.turning = None;
            }
        }
        let open = self.current().map(|path| key("note", &path.as_os_str()));
        let height = sidebar::height(!self.tree.is_empty());
        self.rows.follow_stroke(open, height, window, cx);
    }

    pub(super) fn scrolled(&self) -> f32 {
        if let Some(scrolled) = self.found_scrolled() {
            return scrolled;
        }
        f32::from(self.list.0.borrow().base_handle.offset().y)
    }

    /// Over the rows of the new order: those on their way out of it, or out of
    /// sight. Notes down what this frame shows, for the next change.
    pub(super) fn passing(
        &mut self,
        range: Range<usize>,
        room: f32,
        theme: Theme,
    ) -> Vec<AnyElement> {
        let scrolled = self.scrolled();
        let height = sidebar::height(!self.tree.is_empty());
        let this_year = crate::dates::this_year();
        let mut drawn = Vec::with_capacity(range.len());
        for row in range.clone() {
            let (Some(key), Some(face)) = (self.rows.keys.get(row), self.face(row, this_year))
            else {
                continue;
            };
            let spot = self.rows.spot(row, scrolled);
            drawn.push(Drawn {
                key: *key,
                top: spot.map_or(row as f32 * height, |spot| spot.top),
                strength: spot.map_or(1., |spot| spot.strength),
                gone: false,
                face,
            });
        }
        let marked = drawn.iter().any(|row| row.face.open);
        let stroked = self.rows.stroked();
        let mut passing = Vec::new();
        let rows = &mut self.rows;
        if let Some(shift) = &mut rows.shift {
            let slid = *shift.slid.get_or_insert(shift.was_scrolled - scrolled);
            if slid.abs() > shift.room {
                // Another part of the list altogether.
                rows.shift = None;
            } else {
                for (old, key) in shift.old_keys.iter().enumerate() {
                    let Some(row) = shift.before.get(key).filter(|row| !row.gone) else {
                        continue;
                    };
                    let spot = match shift.new_of(old) {
                        Some(new) if range.contains(&new) => continue,
                        Some(new) => {
                            let start = shift.start(old, slid);
                            let place = new as f32 * height;
                            let away = (place - start).clamp(-shift.room, shift.room);
                            Spot {
                                top: start + away * rows.part,
                                shown: (0., height),
                                strength: 1.,
                            }
                        }
                        None => shift.going(old, row.strength, slid, rows.part),
                    };
                    let mut face = row.face.clone();
                    // Only one note is open.
                    face.open &= !marked;
                    let element =
                        face.show(div().id(("gone", *key)).size_full(), stroked, None, theme);
                    passing.push(placed(spot, height, element));
                    if !drawn.iter().any(|it| it.key == *key) {
                        drawn.push(Drawn {
                            top: spot.top,
                            strength: spot.strength,
                            gone: shift.new_of(old).is_none(),
                            ..row.clone()
                        });
                    }
                }
            }
        }
        if let Some((away, strength)) = rows.stroke.now {
            let row = drawn.iter().find(|row| Some(row.key) == rows.stroke.key);
            let top = row.map_or(rows.stroke.top, |row| row.top);
            passing.push(
                div()
                    .absolute()
                    .left_0()
                    .top(px(top + away))
                    .opacity(strength)
                    .child(stroke(height, theme.accent))
                    .into_any_element(),
            );
        }
        rows.drawn = drawn;
        rows.scrolled = scrolled;
        rows.room = room;
        passing
    }
}

/// A row out of its place, and only the part of it that shows.
pub(super) fn placed(spot: Spot, height: f32, row: impl IntoElement) -> AnyElement {
    let (from, to) = spot.shown;
    div()
        .absolute()
        .left_0()
        .w_full()
        .top(px(spot.top + from))
        .h(px(to - from))
        .overflow_hidden()
        .when(spot.strength < 1., |el| el.opacity(spot.strength))
        .child(
            div()
                .absolute()
                .top(px(-from))
                .left_0()
                .w_full()
                .h(px(height))
                .child(row),
        )
        .into_any_element()
}

/// The same for a row that the list lays out itself, in its new place.
pub(super) fn moved(spot: Spot, row: usize, height: f32, el: AnyElement) -> AnyElement {
    let top = spot.top - row as f32 * height;
    div()
        .relative()
        .w_full()
        .h(px(height))
        .child(placed(Spot { top, ..spot }, height, el))
        .into_any_element()
}

pub(super) struct Passing {
    pub workspace: WeakEntity<Workspace>,
    pub theme: Theme,
}

impl UniformListDecoration for Passing {
    fn compute(
        &self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: gpui::Point<Pixels>,
        _: Pixels,
        _: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let Size { height, .. } = bounds.size;
        let passing = self
            .workspace
            .update(cx, |this, _| {
                this.passing(range, f32::from(height), self.theme)
            })
            .unwrap_or_default();
        div()
            .relative()
            .size_full()
            .children(passing)
            .into_any_element()
    }
}

/// Marks the open note, near the window's edge.
pub(super) fn stroke(row: f32, color: Hsla) -> gpui::Div {
    const HEIGHT: f32 = 27.;
    div()
        .absolute()
        .left(px(10.))
        .top(px(((row - HEIGHT) / 2.).round()))
        .w(px(STROKE))
        .h(px(HEIGHT))
        .bg(color)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: f32 = 50.;

    fn rows(keys: &[u64]) -> Rows {
        let face = Face {
            sign: None,
            title: "".into(),
            day: None,
            left: 0.,
            height: ROW,
            open: false,
            beside: 0.,
            away: false,
            lit: 0.,
        };
        let drawn = |(ix, key): (usize, &u64)| Drawn {
            key: *key,
            top: ix as f32 * ROW,
            strength: 1.,
            gone: false,
            face: face.clone(),
        };
        Rows {
            keys: keys.to_vec(),
            drawn: keys.iter().enumerate().map(drawn).collect(),
            room: 600.,
            ..Rows::default()
        }
    }

    fn change(from: &[u64], to: &[u64]) -> (Rows, Shift) {
        let mut rows = rows(from);
        rows.keys = to.to_vec();
        let shift = rows.shift_from(from.to_vec(), ROW).unwrap();
        (rows, shift)
    }

    #[test]
    fn rows_that_stay_start_where_they_were_and_end_in_their_place() {
        let (rows, shift) = change(&[1, 2, 3, 4], &[1, 3, 4]);
        for (row, was) in [(0, 0.), (1, 100.), (2, 150.)] {
            assert_eq!(shift.spot(&rows.keys, row, 0., 0.).top, was);
            let end = shift.spot(&rows.keys, row, 0., 1.);
            let place = Spot {
                top: row as f32 * ROW,
                shown: (0., ROW),
                strength: 1.,
            };
            assert_eq!(end, place);
        }
        // The one that goes is covered by the next.
        assert_eq!(shift.going(1, 1., 0., 0.).shown, (0., ROW));
        assert_eq!(shift.going(1, 1., 0., 0.5).shown, (0., ROW / 2.));
        assert_eq!(shift.going(1, 1., 0., 1.).shown, (0., 0.));
    }

    #[test]
    fn a_folder_opens_between_its_neighbours() {
        let (rows, shift) = change(&[1, 9], &[1, 2, 3, 9]);
        for part in [0., 0.3, 0.6, 1.] {
            let mut end = 0.;
            for row in 0..4 {
                let spot = shift.spot(&rows.keys, row, 0., part);
                let (from, to) = (spot.top + spot.shown.0, spot.top + spot.shown.1);
                if from < to {
                    // Nothing is over anything else.
                    assert!(from >= end - 0.001, "{part} {spot:?}");
                    end = to;
                }
            }
            assert!((end - (100. + 100. * part)).abs() < 0.001);
        }
    }

    #[test]
    fn the_one_that_moved_is_the_one_that_goes_and_comes() {
        let (_, shift) = change(&[1, 2, 3, 4], &[3, 1, 2, 4]);
        assert_eq!(shift.came_from, [None, Some(0), Some(1)]);
        assert_eq!(shift.went_to, [Some(1), Some(2), None]);
    }

    #[test]
    fn a_change_part_way_starts_from_what_is_seen() {
        let (mut rows, shift) = change(&[1, 2, 3], &[1, 3]);
        let half = shift.spot(&rows.keys, 1, 0., 0.5).top;
        assert_eq!(half, 75.);
        rows.drawn[2].top = half;
        rows.drawn[1].strength = 0.5;
        rows.drawn[1].gone = true;
        rows.keys = vec![1, 2, 3];
        let back = rows.shift_from(vec![1, 3], ROW).unwrap();
        assert_eq!(back.spot(&rows.keys, 2, 0., 0.).top, half);
        let two = back.spot(&rows.keys, 1, 0., 0.);
        assert_eq!((two.shown, two.strength), ((0., 25.), 0.5));
    }
}
