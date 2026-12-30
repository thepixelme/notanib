//! Pages on paper: what is on each, down to every letter's place.
//!
//! `editor/print.rs` sets a note into these pages, [`paint`] draws one on screen
//! and [`write`] puts them all in a file. So what is seen before saving is what
//! is saved.
//!
//! Everything is measured in points, 72 to an inch, from the top left corner.
//! Nothing here knows what the file is written with: only `pdf.rs` does. See
//! docs/PDF.md for what another way would take.

mod faces;
mod paint;
mod pdf;
#[cfg(all(test, target_os = "macos"))]
pub mod tests;

use gpui::{Bounds, FontId, Hsla, Pixels, Point, RenderImage, SharedString, Size, px, size};
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

pub use faces::{can_print, faces};
pub use paint::paint;
pub use pdf::write;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Paper {
    #[default]
    Letter,
    A4,
}

impl Paper {
    pub const ALL: [Self; 2] = [Self::Letter, Self::A4];

    pub fn name(self) -> &'static str {
        match self {
            Self::Letter => "US Letter",
            Self::A4 => "A4",
        }
    }

    pub fn measures(self) -> &'static str {
        match self {
            Self::Letter => "8.5 \u{d7} 11 in",
            Self::A4 => "210 \u{d7} 297 mm",
        }
    }

    pub fn size(self) -> Size<Pixels> {
        match self {
            Self::Letter => size(px(612.), px(792.)),
            Self::A4 => size(px(595.28), px(841.89)),
        }
    }
}

/// All the pages, and what they are made of.
#[derive(Clone, Default)]
pub struct Book {
    pub title: String,
    pub paper: Size<Pixels>,
    pub sheets: Vec<Arc<Sheet>>,
    pub headings: Vec<Heading>,
    /// What the ink is part of, for who hears the pages instead of seeing them.
    pub parts: Arc<Vec<Part>>,
    pub pictures: Arc<Vec<Picture>>,
}

#[derive(Default)]
pub struct Sheet {
    pub inks: Vec<Ink>,
    pub links: Vec<Link>,
}

/// A heading, for the list of them that a reader shows beside the pages.
#[derive(Clone, Debug, PartialEq)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    pub sheet: usize,
    pub top: Pixels,
}

/// Something on a page.
#[derive(Clone)]
pub struct Ink {
    /// Which of the parts it is in. None for what only decorates.
    pub part: Option<usize>,
    pub drawing: Drawing,
}

#[derive(Clone)]
pub enum Drawing {
    Letters(Letters),
    Box {
        bounds: Bounds<Pixels>,
        corner: Pixels,
        fill: Option<Hsla>,
        edge: Option<(Pixels, Hsla)>,
    },
    /// A line through some points.
    Stroke {
        points: Vec<Point<Pixels>>,
        width: Pixels,
        color: Hsla,
    },
    Picture {
        bounds: Bounds<Pixels>,
        corner: Pixels,
        /// Which of the book's.
        picture: usize,
    },
}

/// Letters beside each other that are alike in everything.
#[derive(Clone)]
pub struct Letters {
    pub font: FontId,
    pub size: Pixels,
    pub color: Hsla,
    /// They are pictures, with colours of their own.
    pub emoji: bool,
    /// The text they are from. There can be more in it than these.
    pub text: SharedString,
    pub letters: Vec<Letter>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Letter {
    /// The number of its shape in the font.
    pub id: u32,
    /// Where it stands on its line.
    pub at: Point<Pixels>,
    /// What it stands for, in bytes of the text.
    pub says: Range<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub bounds: Bounds<Pixels>,
    pub to: String,
    pub part: Option<usize>,
}

/// A part of the text, and what it is in.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub kind: Kind,
    pub inside: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Heading(u8, String),
    Words,
    Quote,
    List {
        counted: bool,
    },
    Item,
    /// The number or the bullet of an item.
    Marker,
    /// What an item says.
    Body,
    Code,
    Table,
    Row,
    /// The name of a column.
    Column,
    Cell,
    /// And what it shows, in words.
    Picture(Option<String>),
    Footnote,
    Link,
}

/// A picture as it goes into the file, and as it is drawn on screen.
#[derive(Clone)]
pub struct Picture {
    /// Its file, if that can go in as it is.
    pub file: Option<PathBuf>,
    pub image: Arc<RenderImage>,
}

/// The files of the typefaces.
pub type Faces = HashMap<FontId, Arc<Face>>;

pub struct Face {
    pub data: Bytes,
    /// Which one, in a file with several.
    pub index: u32,
    /// How a typeface that can be drawn in many ways is to be drawn.
    pub axes: Vec<([u8; 4], f32)>,
    /// If it stands in for another: which of its letters is which of that one's.
    pub instead: HashMap<u32, u32>,
}

#[derive(Clone)]
pub enum Bytes {
    Ours(&'static [u8]),
    #[cfg_attr(
        not(target_os = "macos"),
        expect(dead_code, reason = "only a Mac has it yet")
    )]
    Read(Arc<Vec<u8>>),
}
