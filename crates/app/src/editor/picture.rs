//! The pictures of a note: found beside it, read once they are on screen, and
//! let go of when they aren't.
//!
//! Only files are read. A picture on the web stays a name until someone opens it,
//! for notanib never uses the network, and a note can come from anyone.

use crate::motion::{self, Moving};
use futures::future::BoxFuture;
use gpui::{
    App, AppContext, Asset, Context, ImageAssetLoader, Pixels, RenderImage, Resource, Size, Window,
    px, size,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

/// Pictures that are off screen but not yet let go of. A photo takes as much
/// memory as a hundred thousand pages.
const SPARE: usize = 6;

/// A picture on its way into a note.
#[derive(Clone, Debug)]
pub enum PictureSource {
    File(PathBuf),
    /// From the clipboard, with how its file's name ends.
    Copied(Vec<u8>, &'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    /// On its way, with the size it had the last time.
    Coming(Option<Size<Pixels>>),
    Here(Size<Pixels>),
    Missing,
    OnTheWeb,
}

struct Kept {
    look: Look,
    image: Option<Arc<RenderImage>>,
    reading: bool,
    used: Cell<bool>,
    /// Frames since it was used last.
    idle: usize,
    /// From the height of a line to its own, and from paper to the picture.
    opens: Moving,
    opens_now: f32,
    shows: Moving,
    shows_now: f32,
}

#[derive(Default)]
pub struct Pictures {
    pub(super) around: Around,
    opening: bool,
    kept: RefCell<HashMap<String, Kept>>,
}

impl Pictures {
    /// Whether that is another one.
    fn set_folder(&mut self, folder: Option<PathBuf>, root: Option<PathBuf>) -> bool {
        let around = Around { folder, root };
        let other = self.around != around;
        self.around = around;
        other
    }

    /// What is known of the picture at an address, and how far it has opened. It
    /// will be read if it wasn't.
    pub fn look(&self, address: &str) -> (Look, f32) {
        if is_on_the_web(address) {
            return (Look::OnTheWeb, 1.);
        }
        let mut kept = self.kept.borrow_mut();
        let kept = kept.entry(address.to_owned()).or_insert_with(|| Kept {
            look: Look::Coming(None),
            image: None,
            reading: false,
            used: Cell::new(true),
            idle: 0,
            opens: Moving::at(0.),
            opens_now: 0.,
            shows: Moving::at(0.),
            shows_now: 0.,
        });
        kept.used.set(true);
        (kept.look.clone(), kept.opens_now)
    }

    /// Whether one of them is another size than in the last frame.
    pub fn is_opening(&self) -> bool {
        self.opening
    }

    /// The picture itself, and how much of it shows.
    pub fn image(&self, address: &str) -> Option<(Arc<RenderImage>, f32)> {
        let kept = self.kept.borrow();
        let kept = kept.get(address)?;
        Some((kept.image.clone()?, kept.shows_now))
    }

    /// A picture that has been read already.
    pub(super) fn put(&mut self, address: &str, image: Arc<RenderImage>, size: Size<Pixels>) {
        let kept = Kept {
            look: Look::Here(size),
            image: Some(image),
            reading: false,
            used: Cell::new(true),
            idle: 0,
            opens: Moving::at(1.),
            opens_now: 1.,
            shows: Moving::at(1.),
            shows_now: 1.,
        };
        self.kept.get_mut().insert(address.to_owned(), kept);
    }
}

/// The folder of a note, and the folder of notes that one is in.
#[derive(Clone, Default, PartialEq)]
pub(super) struct Around {
    folder: Option<PathBuf>,
    root: Option<PathBuf>,
}

impl Around {
    /// Where the file is. From the folder of the note, or from one that is around
    /// it: a note that was moved still says where its pictures were.
    ///
    /// It asks the disk, which may take long to answer, so not while drawing.
    pub fn find(&self, address: &str) -> Option<PathBuf> {
        let address = plain(address);
        let path = Path::new(address.strip_prefix("file://").unwrap_or(&address));
        if path.is_absolute() {
            return path.is_file().then(|| path.to_owned());
        }
        let folder = self.folder.as_ref()?;
        let there = folder.join(path);
        if there.is_file() {
            return Some(there);
        }
        let root = self.root.as_ref()?;
        let down: PathBuf = path
            .components()
            .filter(|part| matches!(part, Component::Normal(_)))
            .collect();
        folder
            .ancestors()
            .take_while(|folder| folder.starts_with(root))
            .map(|folder| folder.join(&down))
            .find(|path| path.is_file())
    }
}

impl super::Editor {
    pub fn set_folder(&mut self, folder: Option<PathBuf>, root: Option<PathBuf>, cx: &mut App) {
        if self.pictures.set_folder(folder, root) {
            self.drop_pictures(cx);
        }
    }

    /// The screen's memory keeps what was drawn until it is told not to.
    pub(super) fn drop_pictures(&mut self, cx: &mut App) {
        for kept in self.pictures.kept.get_mut().drain() {
            if let Some(image) = kept.1.image {
                cx.drop_image(image, None);
            }
        }
    }

    /// Those that weren't there may be by now.
    pub(super) fn look_again(&mut self) {
        let kept = self.pictures.kept.get_mut();
        kept.retain(|_, kept| kept.look != Look::Missing);
    }

    /// Where each picture is in the frame about to be drawn.
    pub(super) fn follow_pictures(&mut self, window: &Window, cx: &App) {
        self.pictures.opening = false;
        for kept in self.pictures.kept.get_mut().values_mut() {
            let before = std::mem::replace(&mut kept.opens_now, kept.opens.now(window, cx));
            self.pictures.opening |= before != kept.opens_now;
            kept.shows_now = kept.shows.now(window, cx);
        }
    }

    /// Reads those the frame had a place for, and lets go of others.
    pub(super) fn read_pictures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut wanted = Vec::new();
        let kept = self.pictures.kept.get_mut();
        for (address, kept) in kept.iter_mut() {
            kept.idle = if kept.used.take() { 0 } else { kept.idle + 1 };
            let coming = matches!(kept.look, Look::Coming(_));
            if kept.idle == 0 && coming && !kept.reading {
                kept.reading = true;
                wanted.push(address.clone());
            }
        }
        let mut idle: Vec<_> = kept
            .values_mut()
            .filter(|kept| kept.idle > 0 && kept.image.is_some())
            .collect();
        idle.sort_by_key(|kept| kept.idle);
        for kept in idle.into_iter().skip(SPARE) {
            if let Some(image) = kept.image.take() {
                cx.drop_image(image, Some(window));
            }
            kept.shows.jump(0.);
            if let Look::Here(size) = kept.look {
                kept.look = Look::Coming(Some(size));
            }
        }
        for address in wanted {
            let around = self.pictures.around.clone();
            let find = cx.background_spawn({
                let (around, address) = (around.clone(), address.clone());
                async move { around.find(&address) }
            });
            cx.spawn(async move |this, cx| {
                let file = find.await;
                let drawn = file.as_deref().is_some_and(is_drawn);
                let image = match file {
                    Some(file) => {
                        let read = cx.update(|cx| read(&file, cx));
                        cx.background_spawn(read).await.ok()
                    }
                    None => None,
                };
                this.update(cx, |this, cx| {
                    if this.pictures.around != around {
                        // The note was moved, and it is looked for from there.
                        return;
                    }
                    let Some(kept) = this.pictures.kept.get_mut().get_mut(&address) else {
                        return;
                    };
                    kept.reading = false;
                    kept.look = match &image {
                        Some(image) => Look::Here(own_size(image, drawn)),
                        None => Look::Missing,
                    };
                    kept.image = image;
                    kept.opens.go(1., motion::LIST, cx);
                    kept.shows.go(1., motion::LIST, cx);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }
}

/// Reads a picture and makes it ready for the screen.
pub(super) fn read(
    file: &Path,
    cx: &mut App,
) -> BoxFuture<'static, <ImageAssetLoader as Asset>::Output> {
    Box::pin(ImageAssetLoader::load(Resource::Path(file.into()), cx))
}

/// Whether a file says how to draw a picture. It is made at twice its size, to
/// be sharp.
pub(super) fn is_drawn(file: &Path) -> bool {
    let end = file.extension();
    end.is_some_and(|end| end.eq_ignore_ascii_case("svg"))
}

pub(super) fn own_size(image: &RenderImage, drawn: bool) -> Size<Pixels> {
    let scale = if drawn { 0.5 } else { 1. };
    image.size(0).map(|side| px(side.0 as f32 * scale))
}

pub fn is_on_the_web(address: &str) -> bool {
    let start = address.split_once(':').map_or("", |(start, _)| start);
    // One letter is a drive on Windows.
    start.len() > 1 && !start.eq_ignore_ascii_case("file") || address.starts_with("//")
}

/// An address without the codes that stand for spaces and the like.
fn plain(address: &str) -> String {
    let mut out = Vec::with_capacity(address.len());
    let mut rest = address.as_bytes();
    while let [byte, after @ ..] = rest {
        let code = (*byte == b'%')
            .then(|| after.get(..2))
            .flatten()
            .and_then(|code| std::str::from_utf8(code).ok())
            .and_then(|code| u8::from_str_radix(code, 16).ok());
        out.push(code.unwrap_or(*byte));
        rest = if code.is_some() { &after[2..] } else { after };
    }
    String::from_utf8(out).unwrap_or_else(|_| address.to_owned())
}

/// The size a picture is shown at: its own, or as much as there is room for.
pub fn fit(own: Size<Pixels>, room: Size<Pixels>) -> Size<Pixels> {
    let share = |own: Pixels, room: Pixels| if own > px(0.) { room / own } else { 1. };
    let scale = share(own.width, room.width)
        .min(share(own.height, room.height))
        .min(1.);
    size((own.width * scale).round(), (own.height * scale).round())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_found_after_its_note_was_moved() {
        let root = std::env::temp_dir().join(format!("notanib-pictures-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Pictures")).unwrap();
        std::fs::create_dir_all(root.join("Work/Deep")).unwrap();
        std::fs::write(root.join("Pictures/a b.png"), "").unwrap();
        let find = |folder: &str, address: &str| {
            let mut pictures = Pictures::default();
            pictures.set_folder(Some(root.join(folder)), Some(root.clone()));
            pictures.around.find(address)
        };
        let there = root.join("Pictures/a b.png");
        assert_eq!(find("", "Pictures/a%20b.png"), Some(there.clone()));
        assert_eq!(find("Work", "Pictures/a b.png"), Some(there.clone()));
        assert_eq!(find("", "../Pictures/a b.png"), Some(there.clone()));
        assert!(find("Work/Deep", "../../Pictures/a b.png").is_some());
        assert_eq!(find("", "c.png"), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn knows_what_is_on_the_web() {
        for address in ["https://a.b/c.png", "data:image/png;base64,", "//a.b/c.png"] {
            assert!(is_on_the_web(address));
        }
        for address in ["a.png", "/a/b.png", "C:\\a.png", "file:///a.png"] {
            assert!(!is_on_the_web(address));
        }
        assert_eq!(plain("a%20b%zz%e1%ba%bf"), "a b%zzế");
    }
}
