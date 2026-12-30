//! Putting pictures into a note. A note says where its pictures are, so each is
//! copied into a folder beside the notes, where nothing else will move it.

use super::*;
use crate::editor::PictureSource;
use std::fs;
use std::io::{self, Write};

/// In the opened folder. Notes that move about in there still find it.
const FOLDER: &str = "Pictures";

/// What can be drawn.
const KINDS: [&str; 10] = [
    "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "tif", "tiff", "ico",
];

pub fn is_picture(path: &Path) -> bool {
    let end = path.extension().and_then(|end| end.to_str());
    end.is_some_and(|end| KINDS.iter().any(|kind| end.eq_ignore_ascii_case(kind)))
}

impl Workspace {
    pub(super) fn insert_picture(
        &mut self,
        _: &InsertPicture,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.note.is_none() {
            return;
        }
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Insert".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let paths = match answer.await {
                Ok(Ok(Some(paths))) => paths,
                Ok(Err(error)) => {
                    log::error!("the picture prompt failed: {error}");
                    return;
                }
                _ => return,
            };
            let pictures = paths.into_iter().map(PictureSource::File).collect();
            this.update(cx, |this, cx| {
                if let Some(editor) = this.note.as_ref().map(|note| note.editor.clone()) {
                    this.take_pictures(pictures, &editor, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Copies pictures to where they stay, then puts them in the open note.
    pub(super) fn take_pictures(
        &mut self,
        pictures: Vec<PictureSource>,
        editor: &Entity<Editor>,
        cx: &mut Context<Self>,
    ) {
        let mut shown = self.notes_shown();
        let Some(note) = shown.find(|note| note.editors().any(|it| it == editor)) else {
            return;
        };
        let into = editor.downgrade();
        let path = note.path.clone();
        let Some(beside) = path.parent().map(Path::to_owned) else {
            return;
        };
        let root = self.folder.clone();
        let root = root.filter(|root| beside.starts_with(root));
        let root = root.unwrap_or_else(|| beside.clone());
        let keep = cx.background_spawn(async move {
            let kept = pictures.into_iter().map(|picture| {
                let (file, name) = keep(picture, &root)?;
                Ok((name, address(&beside, &file)))
            });
            kept.collect::<Vec<Result<_, String>>>()
        });
        cx.spawn(async move |this, cx| {
            let kept = keep.await;
            this.update(cx, |this, cx| {
                for picture in kept {
                    match picture {
                        Ok((name, address)) => {
                            let mut shown = this.notes_shown();
                            let Some(note) = shown.find(|it| it.path == path) else {
                                return;
                            };
                            // On the page it was for, if the note is on two.
                            let page = note.editors().find(|it| into == **it);
                            page.unwrap_or(&note.editor).update(cx, |editor, cx| {
                                editor.insert_picture(&name, &address, cx);
                            });
                        }
                        Err(why) => this.say(why),
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// Where a picture stays, and what to call it. One that is among the notes
/// already stays where it is.
fn keep(picture: PictureSource, root: &Path) -> Result<(PathBuf, String), String> {
    let (bytes, name, end) = match picture {
        PictureSource::File(path) => {
            let name = path.file_stem().unwrap_or_default();
            let name = name.to_string_lossy().into_owned();
            if !is_picture(&path) {
                let file = path.file_name().unwrap_or_default().to_string_lossy();
                return Err(format!(
                    "Can't show \u{201c}{file}\u{201d}. notanib shows PNG, JPEG, GIF, WebP, \
                     SVG, TIFF and BMP pictures."
                ));
            }
            if path.starts_with(root) {
                return Ok((path, name));
            }
            let end = path.extension().unwrap_or_default();
            let end = end.to_string_lossy().into_owned();
            let bytes = fs::read(&path).map_err(|error| {
                format!("Can't read \u{201c}{name}\u{201d}: {}.", store::why(&error))
            })?;
            (bytes, name, end)
        }
        PictureSource::Copied(bytes, end) => (bytes, "Picture".to_owned(), end.to_owned()),
    };
    let folder = root.join(FOLDER);
    let file = put(&folder, &bytes, &name, &end).map_err(|error| {
        format!(
            "Can't keep a copy of \u{201c}{name}\u{201d}: {}.",
            store::why(&error)
        )
    })?;
    Ok((file, name))
}

/// Writes a new file, and never over another.
fn put(folder: &Path, bytes: &[u8], name: &str, end: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let mut count = 1;
    loop {
        let path = folder.join(match count {
            1 => format!("{name}.{end}"),
            _ => format!("{name} {count}.{end}"),
        });
        let new = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path);
        match new {
            Ok(mut file) => {
                let written = file.write_all(bytes).and_then(|()| file.sync_all());
                if let Err(error) = written {
                    // Half a picture is of no use to anyone.
                    let _ = fs::remove_file(&path);
                    return Err(error);
                }
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                // The same one again.
                if fs::read(&path).is_ok_and(|there| there == bytes) {
                    return Ok(path);
                }
                count += 1;
            }
            Err(error) => return Err(error),
        }
    }
}

/// How a note in a folder writes where a file is.
fn address(from: &Path, file: &Path) -> String {
    let mut from = from.components().peekable();
    let mut to = file.components().peekable();
    while from.peek().is_some() && from.peek() == to.peek() {
        from.next();
        to.next();
    }
    let up = from.map(|_| "..".to_owned());
    let down = to.map(|part| part.as_os_str().to_string_lossy().into_owned());
    let path = up.chain(down).collect::<Vec<_>>().join("/");
    // These mean something in an address.
    path.replace('%', "%25")
        .replace('#', "%23")
        .replace('?', "%3F")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_where_a_file_is() {
        let address = |from: &str, file: &str| address(Path::new(from), Path::new(file));
        assert_eq!(address("/n", "/n/Pictures/a.png"), "Pictures/a.png");
        assert_eq!(
            address("/n/A/B", "/n/Pictures/a.png"),
            "../../Pictures/a.png"
        );
        assert_eq!(address("/n/A", "/n/A/50% #1.png"), "50%25 %231.png");
    }

    #[test]
    fn keeps_a_picture_and_writes_over_none() {
        let root = std::env::temp_dir().join(format!("notanib-keep-{}", std::process::id()));
        let put = |bytes: &[u8]| {
            let picture = PictureSource::Copied(bytes.to_vec(), "png");
            let (file, _) = keep(picture, &root).unwrap();
            file.strip_prefix(&root).unwrap().to_owned()
        };
        assert_eq!(put(b"one"), Path::new("Pictures/Picture.png"));
        assert_eq!(put(b"two"), Path::new("Pictures/Picture 2.png"));
        assert_eq!(put(b"one"), Path::new("Pictures/Picture.png"));
        let inside = root.join("Pictures/Picture.png");
        let (file, name) = keep(PictureSource::File(inside.clone()), &root).unwrap();
        assert_eq!((file, name.as_str()), (inside, "Picture"));
        assert!(keep(PictureSource::File("/a/b.txt".into()), &root).is_err());
        fs::remove_dir_all(&root).unwrap();
    }
}
