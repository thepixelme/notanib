//! Writes the pages as a PDF, with krilla. This is the only file that knows of
//! it: something else that writes PDFs has to do what this file does, and
//! nothing outside it changes. See docs/PDF.md.

use super::{Book, Bytes, Drawing, Face, Faces, Kind, Letters, Link, Picture};
use gpui::{Bounds, FontId, Hsla, Pixels, Rgba, px};
use krilla::action::LinkAction;
use krilla::annotation::{Annotation, LinkAnnotation, Target};
use krilla::color::rgb;
use krilla::destination::XyzDestination;
use krilla::error::KrillaError;
use krilla::geom::{Path, PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::{Page, PageSettings};
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke};
use krilla::surface::Surface;
use krilla::tagging::{
    Artifact, ArtifactType, ContentTag, Identifier, ListNumbering, Node, SpanTag, TableHeaderScope,
    Tag, TagGroup, TagKind, TagTree,
};
use krilla::text::{Font, GlyphId, KrillaGlyph};
use krilla::{Data, Document, SerializeSettings};
use std::collections::HashMap;
use std::num::NonZeroU16;
use std::sync::Arc;

/// The whole file. This can take a while, and needs no window.
pub fn write(book: &Book, faces: &Faces) -> Result<Vec<u8>, String> {
    let mut fonts: HashMap<_, _> = faces
        .iter()
        .filter_map(|(id, face)| Some((*id, (open(face)?, face.clone()))))
        .collect();
    let mut images = HashMap::new();
    loop {
        let error = match write_with(book, &fonts, &mut images) {
            Ok(file) => return Ok(file),
            Err(error) => error,
        };
        // A page without some letters or a picture is better than none.
        let more = match &error {
            KrillaError::Font(bad, _) => {
                let before = fonts.len();
                fonts.retain(|_, (font, _)| font != bad);
                fonts.len() < before
            }
            KrillaError::Image(bad, ..) => {
                let found = images.values_mut();
                let mut found = found.filter(|image| image.as_ref() == Some(bad));
                found.next().map(|image| *image = None).is_some()
            }
            _ => false,
        };
        let error = format!("{error:?}");
        if !more {
            return Err(error);
        }
        log::error!("left out of a PDF: {error}");
    }
}

type Fonts = HashMap<FontId, (Font, Arc<Face>)>;
type Images = HashMap<usize, Option<Image>>;

fn write_with(book: &Book, fonts: &Fonts, images: &mut Images) -> Result<Vec<u8>, KrillaError> {
    let settings = SerializeSettings {
        enable_tagging: true,
        ..SerializeSettings::default()
    };
    let mut file = Document::new_with(settings);
    let mut writer = Writer {
        fonts,
        images,
        tree: Tree::new(book),
        book,
    };
    let (width, height) = (book.paper.width.into(), book.paper.height.into());
    for sheet in &book.sheets {
        let page = PageSettings::from_wh(width, height).unwrap_or_default();
        let mut page = file.start_page_with(page);
        let mut surface = page.surface();
        for ink in &sheet.inks {
            let tag = match (&ink.drawing, ink.part) {
                (_, None) => ContentTag::Artifact(Artifact::new(ArtifactType::Layout, None)),
                (Drawing::Letters(_), Some(_)) => ContentTag::Span(SpanTag::empty()),
                (_, Some(_)) => ContentTag::Other,
            };
            let id = surface.start_tagged(tag);
            writer.draw(&ink.drawing, &mut surface);
            surface.end_tagged();
            if let Some(part) = ink.part {
                writer.tree.add(part, id);
            }
        }
        surface.finish();
        for link in &sheet.links {
            writer.link(link, &mut page);
        }
        page.finish();
    }
    file.set_outline(outline(book));
    let title = Some(book.title.trim()).filter(|title| !title.is_empty());
    let metadata = Metadata::new().creator("notanib".to_owned());
    file.set_metadata(match title {
        Some(title) => metadata.title(title.to_owned()),
        None => metadata,
    });
    file.set_tag_tree(writer.tree.finish());
    file.finish()
}

/// Whether letters of a typeface can go into a file.
pub fn accepts(face: &Face) -> bool {
    open(face).is_some()
}

fn open(face: &Face) -> Option<Font> {
    let data: Data = match &face.data {
        Bytes::Ours(data) => (*data).into(),
        Bytes::Read(data) => data.clone().into(),
    };
    let axes: Vec<_> = face
        .axes
        .iter()
        .map(|(name, value)| (krilla::text::Tag::new(name), *value))
        .collect();
    Font::new_variable(data, face.index, &axes)
}

struct Writer<'a> {
    book: &'a Book,
    fonts: &'a Fonts,
    images: &'a mut Images,
    tree: Tree<'a>,
}

impl Writer<'_> {
    fn draw(&mut self, drawing: &Drawing, surface: &mut Surface) {
        surface.set_fill(None);
        surface.set_stroke(None);
        match drawing {
            Drawing::Letters(letters) => self.letters(letters, surface),
            Drawing::Box {
                bounds,
                corner,
                fill: ground,
                edge,
            } => {
                let half = edge.map_or(px(0.), |(width, _)| width / 2.);
                // Its edge is drawn inside it, as it is on screen.
                let Some(path) = rounded(bounds.dilate(-half), *corner - half) else {
                    return;
                };
                surface.set_fill(ground.map(fill));
                surface.set_stroke(edge.map(|(width, color)| stroke(width, color)));
                surface.draw_path(&path);
            }
            Drawing::Stroke {
                points,
                width,
                color,
            } => {
                let mut path = PathBuilder::new();
                for (ix, at) in points.iter().enumerate() {
                    if ix == 0 {
                        path.move_to(at.x.into(), at.y.into());
                    } else {
                        path.line_to(at.x.into(), at.y.into());
                    }
                }
                if let Some(path) = path.finish() {
                    surface.set_stroke(Some(stroke(*width, *color)));
                    surface.draw_path(&path);
                }
            }
            Drawing::Picture {
                bounds,
                corner,
                picture,
            } => {
                let book = self.book;
                let read = || book.pictures.get(*picture).and_then(image);
                let image = self.images.entry(*picture).or_insert_with(read);
                let across = Size::from_wh(bounds.size.width.into(), bounds.size.height.into());
                let place = Transform::from_translate(bounds.left().into(), bounds.top().into());
                if let (Some(image), Some(across), Some(around)) =
                    (image, across, rounded(*bounds, *corner))
                {
                    surface.push_clip_path(&around, &FillRule::NonZero);
                    surface.push_transform(&place);
                    surface.draw_image(image.clone(), across);
                    surface.pop();
                    surface.pop();
                }
            }
        }
    }

    fn letters(&self, letters: &Letters, surface: &mut Surface) {
        let (Some((font, face)), Some(first)) =
            (self.fonts.get(&letters.font), letters.letters.first())
        else {
            log::error!("a typeface has no file, so some letters are left out");
            return;
        };
        let size = f32::from(letters.size);
        let all = &letters.letters;
        // Each letter goes where it is on screen, whatever the file of the
        // typeface says about how wide the one before it is.
        let glyphs: Vec<_> = all
            .iter()
            .enumerate()
            .map(|(ix, letter)| {
                let next = all.get(ix + 1).map_or(letter.at, |next| next.at);
                KrillaGlyph {
                    glyph_id: GlyphId::new(match face.instead.is_empty() {
                        true => letter.id,
                        // Its first shape says that there is none.
                        false => face.instead.get(&letter.id).copied().unwrap_or(0),
                    }),
                    text_range: letter.says.clone(),
                    x_advance: (next.x - letter.at.x) / px(size),
                    x_offset: 0.,
                    y_offset: (first.at.y - letter.at.y) / px(size),
                    y_advance: 0.,
                    location: None,
                }
            })
            .collect();
        surface.set_fill(Some(fill(letters.color)));
        surface.draw_glyphs(
            Point::from_xy(first.at.x.into(), first.at.y.into()),
            &glyphs,
            font.clone(),
            &letters.text,
            size,
            false,
        );
    }

    fn link(&mut self, link: &Link, page: &mut Page) {
        let Some(around) = rect(link.bounds) else {
            return;
        };
        let target = Target::Action(LinkAction::new(link.to.clone()).into());
        let link_to = LinkAnnotation::new(around, target);
        let annotation = Annotation::new_link(link_to, Some(link.to.clone()));
        match link.part {
            Some(part) => {
                let id = page.add_tagged_annotation(annotation);
                self.tree.add(part, id);
            }
            None => page.add_annotation(annotation),
        }
    }
}

/// The parts, with what is in each in the order it was drawn.
struct Tree<'a> {
    book: &'a Book,
    inside: Vec<Vec<Child>>,
    top: Vec<Child>,
    known: Vec<bool>,
}

enum Child {
    Part(usize),
    Ink(Identifier),
}

impl<'a> Tree<'a> {
    fn new(book: &'a Book) -> Self {
        Self {
            book,
            inside: book.parts.iter().map(|_| Vec::new()).collect(),
            top: Vec::new(),
            known: vec![false; book.parts.len()],
        }
    }

    fn add(&mut self, part: usize, id: Identifier) {
        self.inside[part].push(Child::Ink(id));
        let mut part = part;
        while !std::mem::replace(&mut self.known[part], true) {
            match self.book.parts[part].inside {
                Some(outer) => {
                    self.inside[outer].push(Child::Part(part));
                    part = outer;
                }
                None => {
                    self.top.push(Child::Part(part));
                    return;
                }
            }
        }
    }

    fn finish(mut self) -> TagTree {
        let top = std::mem::take(&mut self.top);
        TagTree::from(self.nodes(top))
    }

    fn nodes(&mut self, children: Vec<Child>) -> Vec<Node> {
        let node = |child| match child {
            Child::Ink(id) => Node::Leaf(id),
            Child::Part(part) => {
                let inside = std::mem::take(&mut self.inside[part]);
                Node::Group(TagGroup {
                    tag: tag(&self.book.parts[part].kind),
                    children: self.nodes(inside),
                })
            }
        };
        children.into_iter().map(node).collect()
    }
}

fn tag(kind: &Kind) -> TagKind {
    match kind {
        Kind::Heading(level, text) => {
            let level = NonZeroU16::new(u16::from(*level)).unwrap_or(NonZeroU16::MIN);
            Tag::Hn(level, Some(text.clone())).into()
        }
        Kind::Words => Tag::P.into(),
        Kind::Quote => Tag::BlockQuote.into(),
        Kind::List { counted: true } => Tag::L(ListNumbering::Decimal).into(),
        Kind::List { counted: false } => Tag::L(ListNumbering::Disc).into(),
        Kind::Item => Tag::LI.into(),
        Kind::Marker => Tag::Lbl.into(),
        Kind::Body => Tag::LBody.into(),
        Kind::Code => Tag::Code.into(),
        Kind::Table => Tag::Table.into(),
        Kind::Row => Tag::TR.into(),
        Kind::Column => Tag::TH(TableHeaderScope::Column).into(),
        Kind::Cell => Tag::TD.into(),
        Kind::Picture(words) => Tag::Figure(words.clone()).into(),
        Kind::Footnote => Tag::Note.into(),
        Kind::Link => Tag::Link.into(),
    }
}

/// The headings, each in the one above it that is larger.
fn outline(book: &Book) -> Outline {
    fn close(open: &mut Vec<(u8, OutlineNode)>, all: &mut Outline) {
        if let Some((_, node)) = open.pop() {
            match open.last_mut() {
                Some((_, outer)) => outer.push_child(node),
                None => all.push_child(node),
            }
        }
    }
    let mut all = Outline::new();
    let mut open: Vec<(u8, OutlineNode)> = Vec::new();
    for heading in &book.headings {
        while open
            .last()
            .is_some_and(|(level, _)| *level >= heading.level)
        {
            close(&mut open, &mut all);
        }
        let at = XyzDestination::new(heading.sheet, Point::from_xy(0., heading.top.into()));
        open.push((heading.level, OutlineNode::new(heading.text.clone(), at)));
    }
    while !open.is_empty() {
        close(&mut open, &mut all);
    }
    all
}

/// The file as it is, if it can go in. If not, what was made of it for the
/// screen.
fn image(picture: &Picture) -> Option<Image> {
    let file = picture
        .file
        .as_ref()
        .and_then(|path| std::fs::read(path).ok());
    let there = file.and_then(|bytes| {
        let read = match bytes.as_slice() {
            [0x89, b'P', b'N', b'G', ..] => Image::from_png,
            [0xff, 0xd8, ..] => Image::from_jpeg,
            [b'G', b'I', b'F', ..] => Image::from_gif,
            [b'R', b'I', b'F', b'F', ..] => Image::from_webp,
            _ => return None,
        };
        read(bytes.into(), true).ok()
    });
    let size = picture.image.size(0);
    let (width, height) = (size.width.0 as u32, size.height.0 as u32);
    // One that was taken lying down is turned on screen, but not by the file.
    there
        .filter(|image| image.size() == (width, height))
        .or_else(|| {
            let mut bytes = picture.image.as_bytes(0)?.to_vec();
            for pixel in bytes.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            Some(Image::from_rgba8(bytes, width, height))
        })
}

fn rect(bounds: Bounds<Pixels>) -> Option<Rect> {
    Rect::from_ltrb(
        bounds.left().into(),
        bounds.top().into(),
        bounds.right().into(),
        bounds.bottom().into(),
    )
}

fn rounded(bounds: Bounds<Pixels>, corner: Pixels) -> Option<Path> {
    let mut path = PathBuilder::new();
    let most = bounds.size.width.min(bounds.size.height) / 2.;
    let corner = f32::from(corner.min(most));
    if corner <= 0. {
        path.push_rect(rect(bounds)?);
        return path.finish();
    }
    let (left, top) = (f32::from(bounds.left()), f32::from(bounds.top()));
    let (right, bottom) = (f32::from(bounds.right()), f32::from(bounds.bottom()));
    // How far along a side the curve that comes nearest to a circle is pulled.
    let pull = corner * (1. - 0.5523);
    path.move_to(left + corner, top);
    path.line_to(right - corner, top);
    path.cubic_to(right - pull, top, right, top + pull, right, top + corner);
    path.line_to(right, bottom - corner);
    path.cubic_to(
        right,
        bottom - pull,
        right - pull,
        bottom,
        right - corner,
        bottom,
    );
    path.line_to(left + corner, bottom);
    path.cubic_to(
        left + pull,
        bottom,
        left,
        bottom - pull,
        left,
        bottom - corner,
    );
    path.line_to(left, top + corner);
    path.cubic_to(left, top + pull, left + pull, top, left + corner, top);
    path.close();
    path.finish()
}

/// Paper is white, so a thin colour is a lighter one.
fn color(color: Hsla) -> rgb::Color {
    let color = Rgba::from(color);
    let part = |part: f32| ((1. - (1. - part) * color.a) * 255.).round() as u8;
    rgb::Color::new(part(color.r), part(color.g), part(color.b))
}

fn fill(ink: Hsla) -> Fill {
    Fill {
        paint: color(ink).into(),
        ..Fill::default()
    }
}

fn stroke(width: Pixels, ink: Hsla) -> Stroke {
    Stroke {
        paint: color(ink).into(),
        width: width.into(),
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}
