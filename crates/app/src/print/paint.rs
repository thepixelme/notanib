//! A page on the screen, at any size.

use super::{Book, Drawing, Letters, Sheet};
use gpui::{
    Bounds, ContentMask, Corners, GlyphId, PathBuilder, Pixels, Point, Window, fill, point, px,
    size,
};

/// Draws what is on a page over paper that is already there.
pub fn paint(book: &Book, sheet: &Sheet, paper: Bounds<Pixels>, window: &mut Window) {
    let scale = paper.size.width / book.paper.width;
    let at = |place: Point<Pixels>| paper.origin + point(place.x * scale, place.y * scale);
    let place = |bounds: Bounds<Pixels>| {
        let across = size(bounds.size.width * scale, bounds.size.height * scale);
        Bounds::new(at(bounds.origin), across)
    };
    let seen = window.content_mask().bounds;
    for ink in &sheet.inks {
        match &ink.drawing {
            Drawing::Letters(letters) => paint_letters(letters, scale, seen, at, window),
            Drawing::Box {
                bounds,
                corner,
                fill: ground,
                edge,
            } => {
                let mut bounds = place(*bounds);
                // A thin line is still a line on a page drawn small.
                let least = px(1.) / window.scale_factor();
                bounds.size.width = bounds.size.width.max(least);
                bounds.size.height = bounds.size.height.max(least);
                let ground = ground.unwrap_or(gpui::transparent_black());
                let mut quad = fill(bounds, ground).corner_radii(*corner * scale);
                if let Some((width, color)) = edge {
                    quad = quad.border_widths(*width * scale).border_color(*color);
                }
                window.paint_quad(quad);
            }
            Drawing::Stroke {
                points,
                width,
                color,
            } => {
                let mut path = PathBuilder::stroke(*width * scale);
                for (ix, place) in points.iter().enumerate() {
                    if ix == 0 {
                        path.move_to(at(*place));
                    } else {
                        path.line_to(at(*place));
                    }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, *color);
                }
            }
            Drawing::Picture {
                bounds,
                corner,
                picture,
            } => {
                let Some(picture) = book.pictures.get(*picture) else {
                    continue;
                };
                let bounds = place(*bounds);
                if !bounds.intersects(&seen) {
                    continue;
                }
                let corners = Corners::all(*corner * scale);
                let image = picture.image.clone();
                let painted = window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    window.paint_image(bounds, bounds, corners, image, 0, false)
                });
                if let Err(error) = painted {
                    log::error!("couldn't draw a picture: {error}");
                }
            }
        }
    }
}

fn paint_letters(
    letters: &Letters,
    scale: f32,
    seen: Bounds<Pixels>,
    at: impl Fn(Point<Pixels>) -> Point<Pixels>,
    window: &mut Window,
) {
    let size = letters.size * scale;
    let Some(first) = letters.letters.first() else {
        return;
    };
    // They are all on one line.
    let y = at(first.at).y;
    if y < seen.top() - size || y > seen.bottom() + size * 2. {
        return;
    }
    for letter in &letters.letters {
        let id = GlyphId(letter.id);
        let place = at(letter.at);
        let painted = if letters.emoji {
            window.paint_emoji(place, letters.font, id, size)
        } else {
            window.paint_glyph(place, letters.font, id, size, letters.color)
        };
        if let Err(error) = painted {
            log::error!("couldn't draw a letter: {error}");
            return;
        }
    }
}
