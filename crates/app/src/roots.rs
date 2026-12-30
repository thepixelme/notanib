//! What the folders with notes are called where there may be several.

use notanib_core::folders;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The folders with notes, each with its name. Two that have the same say where
/// they are too.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Roots(Rc<[(PathBuf, String)]>);

impl Roots {
    pub fn new(all: &[PathBuf]) -> Self {
        let home = dirs::home_dir();
        let named = |folder: &PathBuf| {
            let name = folders::name(folder);
            let name = if folders::has_namesake(folder, all) {
                format!("{name}, {}", folders::place(folder, home.as_deref()))
            } else {
                name
            };
            (folder.clone(), name)
        };
        Self(all.iter().map(named).collect())
    }

    /// The one that a note or a folder is in.
    pub fn of(&self, path: &Path) -> Option<&(PathBuf, String)> {
        self.0.iter().find(|(root, _)| path.starts_with(root))
    }

    pub fn iter(&self) -> impl Iterator<Item = &(PathBuf, String)> {
        self.0.iter()
    }

    pub fn is_many(&self) -> bool {
        self.0.len() > 1
    }

    /// Where a folder is, among all of them. The only one goes without saying,
    /// so its own name is nothing then.
    pub fn says(&self, folder: &Path) -> String {
        let Some((root, name)) = self.of(folder) else {
            return String::new();
        };
        let inside = folder.strip_prefix(root).unwrap_or(folder);
        let inside = inside.to_string_lossy();
        match (self.is_many(), inside.is_empty()) {
            (false, _) => inside.into_owned(),
            (true, true) => name.clone(),
            (true, false) => format!("{name}/{inside}"),
        }
    }

    /// The same for the folder that a note is in.
    pub fn holding(&self, note: &Path) -> String {
        note.parent()
            .map_or_else(String::new, |folder| self.says(folder))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_says_as_much_as_it_has_to() {
        let roots = |all: &[&str]| Roots::new(&all.iter().map(PathBuf::from).collect::<Vec<_>>());
        let one = roots(&["/srv/Writing"]);
        assert_eq!(one.says(Path::new("/srv/Writing")), "");
        assert_eq!(one.says(Path::new("/srv/Writing/Stories")), "Stories");
        assert_eq!(one.holding(Path::new("/srv/Writing/a.md")), "");
        assert_eq!(one.says(Path::new("/srv")), "");
        let two = roots(&["/srv/Writing", "/srv/Recipes"]);
        assert_eq!(two.says(Path::new("/srv/Writing")), "Writing");
        assert_eq!(
            two.holding(Path::new("/srv/Recipes/Cakes/a.md")),
            "Recipes/Cakes"
        );
        let same = roots(&["/a/Notes", "/Volumes/Stick/Notes"]);
        assert_eq!(same.says(Path::new("/a/Notes/x")), "Notes, a/x");
        assert_eq!(same.says(Path::new("/Volumes/Stick/Notes")), "Notes, Stick");
    }
}
