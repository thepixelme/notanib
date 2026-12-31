//! Notes on disk. Every function here blocks, so call them off the UI thread.

use crop::Rope;
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

const EXTENSIONS: [&str; 3] = ["md", "markdown", "mdown"];
const BOM: &str = "\u{feff}";
/// A save takes far less, on any disk and in any synced folder.
const LEFTOVER_AFTER: Duration = Duration::from_secs(60 * 60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteEntry {
    pub path: PathBuf,
    pub title: String,
    /// The folder it is in, relative to the opened one. Empty at the top.
    pub folder: String,
    pub modified: SystemTime,
    /// When its file was made, which a save doesn't change.
    pub created: SystemTime,
    pub len: u64,
    /// A sync service has only its name here. Reading it would download it.
    pub elsewhere: bool,
}

pub fn is_note(path: &Path) -> bool {
    path.extension().and_then(OsStr::to_str).is_some_and(|ext| {
        EXTENSIONS
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
    })
}

pub fn title(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Finds every note under `root`, most recently changed first. Hidden entries
/// and linked folders are skipped, and so are subfolders that can't be read.
///
/// Also removes what a save leaves behind when the app is killed in the middle.
pub fn scan(root: &Path) -> io::Result<Vec<NoteEntry>> {
    slow::wait("list");
    let mut notes = Vec::new();
    let mut folders = vec![(root.to_owned(), fs::read_dir(root)?)];
    while let Some((folder, entries)) = folders.pop() {
        let relative = folder.strip_prefix(root).unwrap_or(Path::new(""));
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') {
                if is_leftover(&name, &entry) {
                    let _ = fs::remove_file(entry.path());
                }
                continue;
            }
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if let Ok(entries) = fs::read_dir(&path) {
                    folders.push((path, entries));
                }
            } else if is_note(&path)
                && let Ok(metadata) = fs::metadata(&path)
                && metadata.is_file()
            {
                notes.push(NoteEntry {
                    title: title(&path),
                    folder: with_slashes(relative),
                    modified: metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    created: created(&metadata),
                    len: metadata.len(),
                    elsewhere: is_elsewhere(&metadata),
                    path,
                });
            }
        }
    }
    sort(&mut notes);
    Ok(notes)
}

/// When a file was made. A disk that doesn't know says when it was changed.
fn created(metadata: &fs::Metadata) -> SystemTime {
    let created = metadata.created().or_else(|_| metadata.modified());
    created.unwrap_or(SystemTime::UNIX_EPOCH)
}

fn is_elsewhere(metadata: &fs::Metadata) -> bool {
    #[cfg(target_os = "macos")]
    {
        /// SF_DATALESS, from sys/stat.h.
        const DATALESS: u32 = 0x4000_0000;
        std::os::darwin::fs::MetadataExt::st_flags(metadata) & DATALESS != 0
    }
    #[cfg(windows)]
    {
        /// Offline, and to be fetched when it is opened or when it is read, from
        /// winnt.h.
        const AWAY: u32 = 0x1000 | 0x4_0000 | 0x40_0000;
        std::os::windows::fs::MetadataExt::file_attributes(metadata) & AWAY != 0
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = metadata;
        false
    }
}

/// A path inside a folder of notes, as `NoteEntry::folder` and links have it: with
/// the same strokes on every system, so that a link works on all of them.
pub fn with_slashes(path: &Path) -> String {
    let path = path.to_string_lossy();
    if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.into_owned()
    }
}

/// The order of the list: most recently changed first.
pub fn sort(notes: &mut [NoteEntry]) {
    notes.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| a.path.cmp(&b.path))
    });
}

/// Whether this is our own temporary file, from a save that never finished. A
/// new one may be a save in progress, here or on another computer that syncs.
fn is_leftover(name: &str, entry: &fs::DirEntry) -> bool {
    let ours = name
        .strip_prefix(".notanib-")
        .and_then(|name| name.strip_suffix(".tmp"))
        .and_then(|name| name.split_once('-'))
        .is_some_and(|(process, count)| {
            process.parse::<u32>().is_ok() && count.parse::<u64>().is_ok()
        });
    ours && entry.metadata().is_ok_and(|metadata| {
        let age = metadata
            .modified()
            .ok()
            .and_then(|at| at.elapsed().ok())
            .unwrap_or_default();
        metadata.is_file() && age > LEFTOVER_AFTER
    })
}

/// A note's text as last seen on disk. Cloning is cheap.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contents {
    pub text: Rope,
    /// The file started with a byte order mark, which saving puts back.
    pub bom: bool,
}

#[derive(Debug)]
pub enum LoadError {
    Io(io::Error),
    NotText,
}

/// What went wrong with a file, in words for someone who never saw an error code.
pub fn why(error: &io::Error) -> String {
    use io::ErrorKind::*;
    match error.kind() {
        PermissionDenied => "notanib isn't allowed to use that place".into(),
        ReadOnlyFilesystem => "nothing can be saved in that place".into(),
        NotFound => "it isn't there any more".into(),
        AlreadyExists => "there is something with that name already".into(),
        StorageFull | QuotaExceeded => "there is no room left on the disk".into(),
        TimedOut | NotConnected | HostUnreachable | NetworkUnreachable | NetworkDown => {
            "the place it is kept in doesn't answer".into()
        }
        _ => {
            let text = error.to_string();
            match text.split_once(" (os error") {
                Some((words, _)) => words.to_owned(),
                None => text,
            }
        }
    }
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => f.write_str(&why(error)),
            Self::NotText => write!(f, "it isn't a text file"),
        }
    }
}

pub fn load(path: &Path) -> Result<Contents, LoadError> {
    slow::wait("load");
    let bytes = fs::read(path).map_err(LoadError::Io)?;
    let text = String::from_utf8(bytes).map_err(|_| LoadError::NotText)?;
    Ok(match text.strip_prefix(BOM) {
        Some(rest) => Contents {
            text: Rope::from(rest),
            bom: true,
        },
        None => Contents {
            text: Rope::from(text),
            bom: false,
        },
    })
}

/// What a file that isn't ordinary text most likely says. Letters may be wrong,
/// but nothing is left out.
pub fn guess(path: &Path) -> io::Result<Rope> {
    let bytes = fs::read(path)?;
    let pairs = |from: fn([u8; 2]) -> u16| -> String {
        let letters = bytes[2..].as_chunks().0.iter().map(|pair| from(*pair));
        char::decode_utf16(letters)
            .map(|letter| letter.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    };
    Ok(Rope::from(match bytes[..] {
        [0xff, 0xfe, ..] => pairs(u16::from_le_bytes),
        [0xfe, 0xff, ..] => pairs(u16::from_be_bytes),
        // Each byte of Latin-1 is the letter with that number.
        _ => bytes.iter().map(|byte| char::from(*byte)).collect(),
    }))
}

#[derive(Debug)]
pub enum SaveError {
    Io(io::Error),
    /// The file no longer holds what the caller last saw. Nothing was written.
    Changed,
    /// The file is gone. Nothing was written.
    Missing,
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => f.write_str(&why(error)),
            Self::Changed => write!(f, "another program changed it"),
            Self::Missing => write!(f, "it was moved or deleted"),
        }
    }
}

/// Tells one written file from another without reading it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub modified: SystemTime,
    pub len: u64,
    #[cfg(unix)]
    id: u64,
}

impl Stamp {
    fn of(metadata: &fs::Metadata) -> io::Result<Self> {
        Ok(Self {
            modified: metadata.modified()?,
            len: metadata.len(),
            #[cfg(unix)]
            id: std::os::unix::fs::MetadataExt::ino(metadata),
        })
    }

    pub fn read(path: &Path) -> io::Result<Self> {
        Self::of(&fs::metadata(path)?)
    }
}

/// Replaces the file in one step, so a crash leaves the old text or the new
/// text and never a mixture.
///
/// With `expected`, the file must still hold exactly that. Without it, the file
/// is replaced or created whatever it holds.
pub fn save(path: &Path, new: &Contents, expected: Option<&Contents>) -> Result<Stamp, SaveError> {
    slow::wait("save");
    // Write through a link instead of replacing the link with a file.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let old = match fs::metadata(&target) {
        Ok(metadata) => Some(metadata),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(SaveError::Io(error)),
    };
    if old.as_ref().is_some_and(|m| m.permissions().readonly()) {
        return Err(SaveError::Io(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the file is read-only",
        )));
    }

    let temporary = Temporary::create(&target).map_err(|error| {
        // The whole folder is gone, and the note with it.
        if expected.is_some() && error.kind() == io::ErrorKind::NotFound {
            SaveError::Missing
        } else {
            SaveError::Io(error)
        }
    })?;
    temporary
        .fill(new, old.is_some().then_some(target.as_path()))
        .map_err(SaveError::Io)?;

    // Taken before the rename, which keeps it. Afterwards it could already be
    // another program's file.
    let stamp = temporary
        .file
        .metadata()
        .and_then(|metadata| Stamp::of(&metadata))
        .map_err(SaveError::Io)?;

    // Check as late as possible. Another program would have to write between
    // here and the rename for its change to be lost.
    if let Some(expected) = expected {
        check(&target, expected)?;
    }
    fs::rename(&temporary.path, &target).map_err(SaveError::Io)?;
    temporary.placed();
    sync_folder(&target);
    Ok(stamp)
}

/// Writes a file that isn't a note, in one step as well.
pub fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let temporary = Temporary::create(&target)?;
    (&temporary.file).write_all(bytes)?;
    to_disk(&temporary.file)?;
    fs::rename(&temporary.path, &target)?;
    temporary.placed();
    sync_folder(&target);
    Ok(())
}

fn check(path: &Path, expected: &Contents) -> Result<(), SaveError> {
    match load(path) {
        Ok(contents) if contents == *expected => Ok(()),
        Ok(_) | Err(LoadError::NotText) => Err(SaveError::Changed),
        Err(LoadError::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
            Err(SaveError::Missing)
        }
        Err(LoadError::Io(error)) => Err(SaveError::Io(error)),
    }
}

/// A file beside the target, removed unless it becomes the target.
struct Temporary {
    path: PathBuf,
    file: File,
    placed: bool,
}

impl Temporary {
    fn create(target: &Path) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let folder = target.parent().unwrap_or(Path::new("."));
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = folder.join(format!(".notanib-{}-{id}.tmp", std::process::id()));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => {
                    return Ok(Self {
                        path,
                        file,
                        placed: false,
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }

    /// It has become the target. Only closes it, which has to happen: a system
    /// lets a program have so many files open, 256 on a Mac.
    fn placed(mut self) {
        self.placed = true;
    }

    fn fill(&self, new: &Contents, original: Option<&Path>) -> io::Result<()> {
        let mut writer = BufWriter::new(&self.file);
        if new.bom {
            writer.write_all(BOM.as_bytes())?;
        }
        for chunk in new.text.chunks() {
            writer.write_all(chunk.as_bytes())?;
        }
        writer.flush()?;
        drop(writer);
        if let Some(original) = original {
            self.keep_metadata(original)?;
        }
        to_disk(&self.file)
    }

    /// A rename swaps in a new file, so carry over what belongs to the note:
    /// its permissions, extended attributes (Finder tags) and creation date.
    fn keep_metadata(&self, original: &Path) -> io::Result<()> {
        let metadata = fs::metadata(original)?;
        #[cfg(unix)]
        {
            use xattr::FileExt;
            for name in xattr::list(original).into_iter().flatten() {
                if let Ok(Some(value)) = xattr::get(original, &name) {
                    // Some system attributes refuse to be set. The note's text
                    // matters more than they do.
                    let _ = self.file.set_xattr(&name, &value);
                }
            }
            self.file.set_permissions(metadata.permissions())?;
        }
        #[cfg(target_os = "macos")]
        if let Ok(created) = metadata.created() {
            use std::os::darwin::fs::FileTimesExt;
            let _ = self
                .file
                .set_times(fs::FileTimes::new().set_created(created));
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::{FileTimesExt, MetadataExt};
            // Not every disk has all of these. The note's text matters more.
            if let Ok(created) = metadata.created() {
                let times = fs::FileTimes::new().set_created(created);
                let _ = self.file.set_times(times);
            }
            let _ = crate::windows::copy_access(original, &self.path);
            let _ = crate::windows::set_attributes(&self.path, metadata.file_attributes());
        }
        Ok(())
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        if !self.placed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Waits until it is on the disk itself, where a power cut leaves it.
fn to_disk(file: &File) -> io::Result<()> {
    file.sync_all()?;
    #[cfg(all(test, unix))]
    tests::is_on_disk(file);
    Ok(())
}

/// Makes the rename itself survive a power cut, where the platform allows it.
fn sync_folder(path: &Path) {
    #[cfg(unix)]
    if let Some(folder) = path.parent()
        && let Ok(folder) = File::open(folder)
    {
        let _ = to_disk(&folder);
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Creates an empty note with a name nothing else in the folder has.
pub fn create(folder: &Path) -> io::Result<PathBuf> {
    slow::wait("create");
    unused_name(folder, UNNAMED, "md", |path| {
        OpenOptions::new().write(true).create_new(true).open(path)?;
        Ok(())
    })
}

/// Creates a note that isn't empty, with this name or the next free one.
/// `text` is told the title it got.
pub fn create_with(
    folder: &Path,
    name: &str,
    text: impl Fn(&str) -> String,
) -> io::Result<PathBuf> {
    slow::wait("create");
    unused_name(folder, name, "md", |path| {
        create_only(path, &text(&title(path)))
    })
}

/// Writes a new file in one step, so that it is never seen half written. Fails
/// if there is one.
pub(crate) fn create_only(path: &Path, text: &str) -> io::Result<()> {
    // Spares the writing. The rename is what makes sure.
    if fs::symlink_metadata(path).is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let contents = Contents {
        text: Rope::from(text),
        bom: false,
    };
    let temporary = Temporary::create(path)?;
    temporary.fill(&contents, None)?;
    rename_without_replacing(&temporary.path, path)?;
    temporary.placed();
    sync_folder(path);
    Ok(())
}

/// Saves `contents` beside `path` under a new name, for keeping both versions.
pub fn save_beside(path: &Path, contents: &Contents) -> io::Result<PathBuf> {
    slow::wait("save beside");
    let folder = path.parent().unwrap_or(Path::new("."));
    let ext = path.extension().and_then(OsStr::to_str).unwrap_or("md");
    let name = format!("{} (my version)", title(path));
    unused_name(folder, &name, ext, |path| {
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        if contents.bom {
            file.write_all(BOM.as_bytes())?;
        }
        for chunk in contents.text.chunks() {
            file.write_all(chunk.as_bytes())?;
        }
        to_disk(&file)
    })
}

fn unused_name(
    folder: &Path,
    name: &str,
    ext: &str,
    create: impl Fn(&Path) -> io::Result<()>,
) -> io::Result<PathBuf> {
    let mut number = 1;
    loop {
        let path = folder.join(if number == 1 {
            format!("{name}.{ext}")
        } else {
            format!("{name} {number}.{ext}")
        });
        match create(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(error),
        }
    }
}

/// What a note is called until someone gives it a name.
const UNNAMED: &str = "Untitled";

/// Whether a title is only the one that a new note gets.
pub fn is_unnamed(title: &str) -> bool {
    let rest = title.strip_prefix(UNNAMED);
    rest.is_some_and(|rest| {
        let number = rest.strip_prefix(' ');
        rest.is_empty() || number.is_some_and(|it| it.parse::<u32>().is_ok())
    })
}

/// Gives a note a new title, keeping its folder and extension. Never replaces
/// another file.
pub fn rename(path: &Path, title: &str) -> io::Result<PathBuf> {
    slow::wait("rename");
    let title = title.trim();
    check_title(title).map_err(|message| io::Error::new(io::ErrorKind::InvalidInput, message))?;
    let mut name = title.to_owned();
    if let Some(ext) = path.extension() {
        name.push('.');
        name.push_str(&ext.to_string_lossy());
    }
    let target = path.with_file_name(name);
    if target == path {
        return Ok(target);
    }
    // On a disk that ignores case, "note" and "Note" are the same file, and
    // changing only the case is still a rename. A link and the file it leads to
    // are the same file too, but have a name each: there the link would take the
    // place of the words.
    let same_file = match (fs::canonicalize(path), fs::canonicalize(&target)) {
        (Ok(a), Ok(b)) => a == b && !has_name_of_its_own(&target),
        _ => false,
    };
    if same_file {
        fs::rename(path, &target)?;
    } else {
        rename_without_replacing(path, &target)?;
    }
    Ok(target)
}

/// Whether the folder lists a file by exactly this name. When that can't be
/// known it says yes, and nothing is replaced.
fn has_name_of_its_own(path: &Path) -> bool {
    let entries = path.parent().map(fs::read_dir);
    let Some(Ok(entries)) = entries else {
        return true;
    };
    for entry in entries {
        match entry {
            Ok(entry) if Some(entry.file_name().as_os_str()) != path.file_name() => {}
            _ => return true,
        }
    }
    false
}

/// Moves a note to a folder inside `root`, made if it isn't there, and given
/// as in `NoteEntry::folder`. Never replaces another file.
pub fn move_to(path: &Path, root: &Path, folder: &str) -> io::Result<PathBuf> {
    slow::wait("move");
    let invalid = |message: &str| io::Error::new(io::ErrorKind::InvalidInput, message);
    let mut target = root.to_owned();
    for name in folder.split('/').filter(|name| !name.is_empty()) {
        check_title(name).map_err(|_| invalid("that can't be a folder's name"))?;
        // Windows leaves these out, and the folder would be another one.
        if cfg!(windows) && name.ends_with(['.', ' ']) {
            return Err(invalid("a folder's name can't end with a dot or a space"));
        }
        target.push(name);
    }
    if fs::symlink_metadata(path)?.is_symlink() {
        // A link can say where its file is from here, and would lose it.
        return Err(invalid("it is a link to a file somewhere else"));
    }
    let name = path.file_name().ok_or_else(|| invalid("it has no name"))?;
    if path.parent() == Some(&target) {
        return Ok(path.to_owned());
    }
    if !root.is_dir() {
        // It would be made where a disk that is away belongs.
        return Err(io::ErrorKind::NotFound.into());
    }
    fs::create_dir_all(&target)?;
    target.push(name);
    match rename_without_replacing(path, &target) {
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            carry(path, &target, || {})?;
        }
        done => done?,
    }
    sync_folder(&target);
    sync_folder(path);
    Ok(target)
}

/// Moves a file to another disk. It is there as a whole before it is gone here,
/// and it is only gone here if nobody wrote in it meanwhile.
///
/// `meanwhile` is for tests: what others do while the copy is made.
fn carry(from: &Path, to: &Path, meanwhile: impl FnOnce()) -> io::Result<()> {
    if fs::symlink_metadata(to).is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let before = Stamp::read(from)?;
    let temporary = Temporary::create(to)?;
    io::copy(&mut File::open(from)?, &mut &temporary.file)?;
    temporary.keep_metadata(from)?;
    let times = fs::FileTimes::new().set_modified(before.modified);
    let _ = temporary.file.set_times(times);
    to_disk(&temporary.file)?;
    meanwhile();
    if Stamp::read(from)? != before {
        return Err(io::Error::other("another program is writing in it"));
    }
    rename_without_replacing(&temporary.path, to)?;
    temporary.placed();
    // They are two disks. Its new name has to be on the one before it goes from
    // the other, or a power cut leaves it on neither.
    sync_folder(to);
    fs::remove_file(from).inspect_err(|_| {
        // Two of it would be worse than one in the old place.
        let _ = fs::remove_file(to);
    })
}

/// Takes a note back out of the trash. Never replaces another file.
pub fn put_back(trashed: &Path, path: &Path) -> io::Result<()> {
    slow::wait("put back");
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    rename_without_replacing(trashed, path)?;
    #[cfg(windows)]
    crate::trash::taken_out(trashed);
    sync_folder(path);
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn rename_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        // Some file systems don't support the flag.
        Err(rustix::io::Errno::INVAL | rustix::io::Errno::NOTSUP | rustix::io::Errno::NOSYS) => {
            rename_after_checking(from, to)
        }
        Err(error) => Err(error.into()),
    }
}

#[cfg(windows)]
use crate::windows::rename_without_replacing;

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn rename_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    rename_after_checking(from, to)
}

#[cfg(any(test, not(windows)))]
fn rename_after_checking(from: &Path, to: &Path) -> io::Result<()> {
    if fs::symlink_metadata(to).is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(from, to)
}

/// Whether a new note can have this title.
pub fn can_be_called(title: &str) -> bool {
    check_title(title).is_ok()
}

fn check_title(title: &str) -> Result<(), &'static str> {
    if title.is_empty() {
        return Err("a note needs a name");
    }
    if title.starts_with('.') {
        return Err("a name can't start with a dot, which would hide the note");
    }
    let forbidden: &[char] = if cfg!(windows) {
        &['/', '\\', ':', '*', '?', '"', '<', '>', '|']
    } else {
        &['/', ':']
    };
    if title.contains(forbidden) || title.contains(char::is_control) {
        return Err("the name has a character that file names can't use");
    }
    if cfg!(windows) && is_a_device(title) {
        return Err("Windows keeps that name for itself");
    }
    Ok(())
}

/// Whether Windows takes a name for a part of the computer, whatever ending it
/// has: `con.md` is the keyboard and the screen.
fn is_a_device(name: &str) -> bool {
    let name = name.split('.').next().unwrap_or_default().trim_end();
    let name = name.to_ascii_uppercase();
    let numbered = name
        .strip_prefix("COM")
        .or_else(|| name.strip_prefix("LPT"));
    matches!(
        name.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || numbered.is_some_and(|number| {
        let mut letters = number.chars();
        letters
            .next()
            .is_some_and(|it| matches!(it, '1'..='9' | '¹' | '²' | '³'))
            && letters.next().is_none()
    })
}

/// Pretends the disk is slow, to find out what waits for it. Only in builds
/// with the `slow-disk` feature, and for `NOTANIB_SLOW_DISK` milliseconds.
pub(crate) mod slow {
    #[cfg(feature = "slow-disk")]
    pub fn wait(what: &str) {
        let slow = std::env::var("NOTANIB_SLOW_DISK").ok();
        if let Some(ms) = slow.and_then(|ms| ms.parse().ok()) {
            if std::thread::current().name() == Some("main") {
                println!("main thread waits: {what}");
            }
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
    }

    #[cfg(not(feature = "slow-disk"))]
    pub fn wait(_: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contents(text: &str) -> Contents {
        Contents {
            text: Rope::from(text),
            bom: false,
        }
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[cfg(unix)]
    thread_local! {
        /// The files and folders that reached the disk, in order, and how long
        /// each was then.
        static ON_DISK: std::cell::RefCell<Vec<(u64, u64)>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    #[cfg(unix)]
    pub(super) fn is_on_disk(file: &File) {
        use std::os::unix::fs::MetadataExt;
        let it = file.metadata().unwrap();
        ON_DISK.with_borrow_mut(|all| all.push((it.ino(), it.len())));
    }

    /// Nobody can cut the power in a test. What can be checked is that the words
    /// are on the disk before they have the note's name, and then the name.
    #[cfg(unix)]
    #[test]
    fn a_power_cut_after_a_save_finds_the_words_and_the_name() {
        use std::os::unix::fs::MetadataExt;
        let dir = tempfile::tempdir().unwrap();
        let there = tempfile::tempdir().unwrap();
        let (path, new) = (dir.path().join("a.md"), dir.path().join("b.md"));
        let words = contents("all of the words");
        let check = |path: &Path| {
            let (file, folder) = (fs::metadata(path), fs::metadata(path.parent().unwrap()));
            let (file, folder) = (file.unwrap(), folder.unwrap());
            let all = ON_DISK.take();
            let words = all.iter().position(|it| *it == (file.ino(), file.len()));
            let name = all.iter().rposition(|it| it.0 == folder.ino());
            assert!(words.is_some() && words < name, "{all:?}");
        };
        save(&path, &words, None).unwrap();
        check(&path);
        create_only(&new, "all of the words").unwrap();
        check(&new);
        put(&new, b"other words").unwrap();
        check(&new);
        let far = there.path().join("a.md");
        carry(&path, &far, || {}).unwrap();
        check(&far);
        let beside = save_beside(&far, &words).unwrap();
        let ino = fs::metadata(beside).unwrap().ino();
        assert!(ON_DISK.take().iter().any(|it| it.0 == ino));
    }

    #[test]
    fn a_name_that_is_taken_is_refused_on_every_disk() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a.md"), dir.path().join("b.md"));
        fs::write(&from, "mine").unwrap();
        fs::write(&to, "theirs").unwrap();
        for rename in [rename_without_replacing, rename_after_checking] {
            let error = rename(&from, &to).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
            assert_eq!(fs::read_to_string(&from).unwrap(), "mine");
            assert_eq!(fs::read_to_string(&to).unwrap(), "theirs");
        }
    }

    /// Looking first and renaming then isn't enough: one can come between.
    #[cfg(any(target_os = "macos", target_os = "linux", windows))]
    #[test]
    fn of_notes_that_want_one_name_at_once_none_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("one.md");
        for _ in 0..200 {
            let start = std::sync::Barrier::new(4);
            std::thread::scope(|scope| {
                for number in 0..4 {
                    let (from, to) = (dir.path().join(format!("{number}.md")), &to);
                    fs::write(&from, number.to_string()).unwrap();
                    let start = &start;
                    scope.spawn(move || {
                        start.wait();
                        let _ = rename_without_replacing(&from, to);
                    });
                }
            });
            assert_eq!(names(dir.path()).len(), 4);
            fs::remove_file(&to).unwrap();
        }
    }

    #[test]
    fn another_file_is_put_in_one_step() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.pdf");
        put(&path, b"one").unwrap();
        put(&path, b"\xfftwo").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"\xfftwo");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
        assert!(put(&folder.path().join("gone/a.pdf"), b"one").is_err());
    }

    #[test]
    fn a_note_goes_to_another_disk_whole() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a.md"), dir.path().join("b.md"));
        fs::write(&from, "\u{feff}one\r\n").unwrap();
        let old = SystemTime::now() - Duration::from_secs(5000);
        File::options()
            .write(true)
            .open(&from)
            .unwrap()
            .set_modified(old)
            .unwrap();
        fs::write(&to, "another").unwrap();
        let taken = carry(&from, &to, || {}).unwrap_err();
        assert_eq!(taken.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(names(dir.path()), ["a.md", "b.md"]);
        fs::remove_file(&to).unwrap();
        let write = || fs::write(&from, "last words of another program").unwrap();
        assert!(carry(&from, &to, write).is_err());
        assert_eq!(names(dir.path()), ["a.md"]);
        assert_eq!(fs::read(&from).unwrap(), b"last words of another program");
        let write = || fs::write(&from, "LAST words of another program").unwrap();
        assert!(carry(&from, &to, write).is_err());
        assert_eq!(names(dir.path()), ["a.md"]);
        assert_eq!(fs::read(&from).unwrap(), b"LAST words of another program");
        fs::write(&from, "\u{feff}one\r\n").unwrap();
        let file = File::options().write(true).open(&from).unwrap();
        file.set_modified(old).unwrap();
        carry(&from, &to, || {}).unwrap();
        assert_eq!(names(dir.path()), ["b.md"]);
        assert_eq!(fs::read(&to).unwrap(), "\u{feff}one\r\n".as_bytes());
        assert_eq!(fs::metadata(&to).unwrap().modified().unwrap(), old);
        // Never makes the folder that a disk belongs in.
        let away = dir.path().join("away");
        assert!(move_to(&to, &away, "in").is_err());
        assert!(to.exists() && !away.exists());
    }

    #[test]
    fn a_note_without_a_name_is_known() {
        for title in ["Untitled", "Untitled 2", "Untitled 14"] {
            assert!(is_unnamed(title));
        }
        for title in ["untitled", "Untitled story", "Untitled2", "Notes", ""] {
            assert!(!is_unnamed(title));
        }
    }

    #[test]
    fn round_trips_every_byte() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.md");
        for text in [
            "",
            "a\r\nb\nc\r",
            "\u{feff}tiếng Việt\n",
            "no break at end",
            "\0",
        ] {
            fs::write(&path, text).unwrap();
            let loaded = load(&path).unwrap();
            save(&path, &loaded, Some(&loaded)).unwrap();
            assert_eq!(fs::read(&path).unwrap(), text.as_bytes());
        }
        assert_eq!(names(dir.path()), ["a.md"]);
    }

    #[test]
    fn refuses_to_open_other_encodings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.md");
        fs::write(&path, [0xff, 0xfe, 0x41]).unwrap();
        assert!(matches!(load(&path), Err(LoadError::NotText)));
    }

    #[test]
    fn never_overwrites_a_change_it_has_not_seen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.md");
        fs::write(&path, "theirs").unwrap();
        let result = save(&path, &contents("mine"), Some(&contents("base")));
        assert!(matches!(result, Err(SaveError::Changed)));
        assert_eq!(fs::read_to_string(&path).unwrap(), "theirs");
        // Nor one that isn't ordinary text any more.
        let other = b"\xff\xfet\0h\0e\0m\0";
        fs::write(&path, other).unwrap();
        let result = save(&path, &contents("mine"), Some(&contents("base")));
        assert!(matches!(result, Err(SaveError::Changed)));
        assert_eq!(fs::read(&path).unwrap(), other);

        fs::remove_file(&path).unwrap();
        let result = save(&path, &contents("mine"), Some(&contents("theirs")));
        assert!(matches!(result, Err(SaveError::Missing)));
        assert!(names(dir.path()).is_empty());

        save(&path, &contents("mine"), None).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "mine");
    }

    #[cfg(unix)]
    #[test]
    fn keeps_permissions_links_and_attributes() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real.md");
        let link = dir.path().join("link.md");
        fs::write(&real, "old").unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
        symlink(&real, &link).unwrap();
        let tagged = xattr::set(&real, "user.notanib", b"tag").is_ok();
        let created = fs::metadata(&real).unwrap().created();

        save(&link, &contents("new"), None).unwrap();

        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&real).unwrap(), "new");
        let metadata = fs::metadata(&real).unwrap();
        assert_eq!(metadata.permissions().mode() & 0o777, 0o640);
        if tagged {
            assert_eq!(xattr::get(&real, "user.notanib").unwrap().unwrap(), b"tag");
        }
        if cfg!(target_os = "macos") {
            assert_eq!(metadata.created().unwrap(), created.unwrap());
        }
    }

    #[cfg(unix)]
    #[test]
    fn respects_a_read_only_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.md");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        assert!(matches!(
            save(&path, &contents("new"), None),
            Err(SaveError::Io(_))
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");
        assert_eq!(names(dir.path()), ["a.md"]);
    }

    #[cfg(windows)]
    #[test]
    fn a_save_keeps_what_belongs_to_the_file() {
        use std::os::windows::fs::{FileTimesExt, MetadataExt};
        use std::process::Command;
        const HIDDEN: u32 = 2;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.md");
        fs::write(&path, "old").unwrap();
        let access = |more: &[&str]| {
            let out = Command::new("icacls").arg(&path).args(more).output();
            let out = out.unwrap();
            assert!(out.status.success(), "{out:?}");
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        let usual = access(&[]);
        // Only the one who runs this may read it, whatever its folder says.
        let me = std::env::var("USERNAME").unwrap();
        access(&["/inheritance:r", "/grant:r", &format!("{me}:F")]);
        // Where a new file inherits nothing, the system and the administrators
        // have rights of their own, which the line above leaves.
        access(&["/remove:g", "*S-1-5-18", "*S-1-5-32-544"]);
        let private = access(&[]);
        assert_ne!(private, usual, "the test would notice");
        let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let file = OpenOptions::new().write(true).open(&path).unwrap();
        file.set_times(fs::FileTimes::new().set_created(long_ago))
            .unwrap();
        drop(file);
        let attributes = fs::metadata(&path).unwrap().file_attributes();
        crate::windows::set_attributes(&path, attributes | HIDDEN).unwrap();

        save(&path, &contents("new"), Some(&contents("old"))).unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        let now = fs::metadata(&path).unwrap();
        assert_eq!(now.created().unwrap(), long_ago);
        assert_ne!(now.file_attributes() & HIDDEN, 0);
        assert_eq!(access(&[]), private);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_kept_only_in_the_cloud_is_known() {
        use std::process::Command;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.md");
        fs::write(&path, "words").unwrap();
        assert!(!scan(dir.path()).unwrap()[0].elsewhere);
        let marked = Command::new("attrib").arg("+O").arg(&path).status();
        assert!(marked.unwrap().success());
        assert!(scan(dir.path()).unwrap()[0].elsewhere);
    }

    #[cfg(windows)]
    #[test]
    fn names_that_windows_would_change_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = create(dir.path()).unwrap();
        for bad in ["CON", "nul", "Aux.old", "com1", "LPT9", "a\\b", "a?"] {
            assert!(rename(&path, bad).is_err(), "{bad:?}");
            assert!(move_to(&path, dir.path(), bad).is_err(), "{bad:?}");
        }
        for bad in ["work.", "work "] {
            assert!(move_to(&path, dir.path(), bad).is_err(), "{bad:?}");
        }
        for good in ["Console", "COM", "COM10", "etc.", "Aux armes"] {
            assert!(can_be_called(good), "{good:?}");
        }
        assert_eq!(names(dir.path()), ["Untitled.md"]);
    }

    #[test]
    fn folders_have_the_same_strokes_everywhere() {
        let dir = tempfile::tempdir().unwrap();
        let deep = dir.path().join("work").join("ideas");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("a.md"), "words").unwrap();
        let found = scan(dir.path()).unwrap().remove(0);
        assert_eq!(found.folder, "work/ideas");
        // What the list says is what a move takes.
        assert_eq!(
            move_to(&found.path, dir.path(), &found.folder).unwrap(),
            found.path
        );
    }

    #[test]
    fn creates_and_renames_without_replacing() {
        let dir = tempfile::tempdir().unwrap();
        let first = create(dir.path()).unwrap();
        let second = create(dir.path()).unwrap();
        assert_eq!(names(dir.path()), ["Untitled 2.md", "Untitled.md"]);

        let error = rename(&second, "Untitled").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        let renamed = rename(&first, " Bút máy ").unwrap();
        assert_eq!(renamed, dir.path().join("Bút máy.md"));
        let recased = rename(&second, "untitled 2").unwrap();
        assert!(recased.exists());
        for bad in ["", "  ", ".hidden", "a/b", "a\nb"] {
            assert!(rename(&renamed, bad).is_err(), "{bad:?}");
        }
        assert_eq!(names(dir.path()), ["Bút máy.md", "untitled 2.md"]);
    }

    #[test]
    fn moves_without_replacing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("a.md"), "top").unwrap();
        let moved = move_to(&root.join("a.md"), root, "work/ideas").unwrap();
        assert_eq!(moved, root.join("work/ideas/a.md"));
        assert_eq!(fs::read_to_string(&moved).unwrap(), "top");
        assert_eq!(move_to(&moved, root, "work/ideas").unwrap(), moved);

        fs::write(root.join("a.md"), "another").unwrap();
        let error = move_to(&moved, root, "").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(root.join("a.md")).unwrap(), "another");
        assert_eq!(fs::read_to_string(&moved).unwrap(), "top");
        for bad in ["..", "a/../../b", ".hidden", "a:b"] {
            assert!(move_to(&moved, root, bad).is_err(), "{bad:?}");
        }
        assert!(moved.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_not_moved_away_from_its_file() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("real.txt"), "words").unwrap();
        let link = dir.path().join("link.md");
        std::os::unix::fs::symlink("real.txt", &link).unwrap();
        assert!(move_to(&link, dir.path(), "work").is_err());
        assert_eq!(fs::read_to_string(&link).unwrap(), "words");
    }

    #[test]
    #[cfg(unix)]
    fn renaming_a_link_never_replaces_the_note_it_leads_to() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let (real, link) = (dir.path().join("real.md"), dir.path().join("link.md"));
        fs::write(&real, "all my words").unwrap();
        symlink("real.md", &link).unwrap();

        for (from, title) in [(&link, "real"), (&real, "link")] {
            let error = rename(from, title).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        }
        assert!(!fs::symlink_metadata(&real).unwrap().is_symlink());
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&link).unwrap(), "all my words");

        // Its own name in capitals is still a rename.
        let capitals = rename(&link, "Link").unwrap();
        assert_eq!(fs::read_to_string(capitals).unwrap(), "all my words");
        let capitals = rename(&real, "Real").unwrap();
        assert_eq!(fs::read_to_string(capitals).unwrap(), "all my words");
    }

    #[test]
    fn puts_back_without_replacing() {
        let dir = tempfile::tempdir().unwrap();
        let (trashed, path) = (dir.path().join("t.md"), dir.path().join("gone/a.md"));
        fs::write(&trashed, "mine").unwrap();
        put_back(&trashed, &path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "mine");
        fs::write(&trashed, "again").unwrap();
        assert!(put_back(&trashed, &path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "mine");
        assert_eq!(fs::read_to_string(&trashed).unwrap(), "again");
    }

    #[test]
    fn keeps_both_versions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.md");
        fs::write(&path, "theirs").unwrap();
        save_beside(&path, &contents("mine")).unwrap();
        save_beside(&path, &contents("mine again")).unwrap();
        assert_eq!(
            names(dir.path()),
            ["a (my version) 2.md", "a (my version).md", "a.md"]
        );
        let marked = Contents {
            bom: true,
            ..contents("mine")
        };
        let beside = save_beside(&path, &marked).unwrap();
        assert_eq!(load(&beside).unwrap(), marked);
    }

    #[test]
    fn scans_notes_only() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("journal/deep")).unwrap();
        fs::create_dir_all(dir.path().join(".git")).unwrap();
        for name in [
            "a.md",
            "b.MARKDOWN",
            "c.txt",
            ".d.md",
            ".git/e.md",
            "journal/deep/f.md",
        ] {
            fs::write(dir.path().join(name), "").unwrap();
        }
        let mut found: Vec<_> = scan(dir.path())
            .unwrap()
            .into_iter()
            .map(|n| n.title)
            .collect();
        found.sort();
        assert_eq!(found, ["a", "b", "f"]);
        assert!(scan(&dir.path().join("missing")).is_err());
    }

    #[test]
    fn a_scan_removes_only_what_a_killed_save_left_long_ago() {
        let dir = tempfile::tempdir().unwrap();
        let old = SystemTime::now() - LEFTOVER_AFTER - Duration::from_secs(1);
        let file = |name: &str, modified: Option<SystemTime>| {
            let path = dir.path().join(name);
            let file = File::create(&path).unwrap();
            if let Some(modified) = modified {
                file.set_modified(modified).unwrap();
            }
            path
        };
        let leftover = file(".notanib-123-0.tmp", Some(old));
        let kept = [
            file(".notanib-123-1.tmp", None),
            file(".notanib-notes.tmp", Some(old)),
            file(".notanib-123-0.tmp.md", Some(old)),
            file(".other-123-0.tmp", Some(old)),
            file("notanib-123-0.tmp", Some(old)),
            file("note.md", Some(old)),
        ];
        assert_eq!(scan(dir.path()).unwrap().len(), 1);
        assert!(!leftover.exists());
        assert!(kept.iter().all(|path| path.exists()));
    }
}
