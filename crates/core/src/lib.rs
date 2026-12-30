//! The notanib engine: text, Markdown and files, with no user interface.
//!
//! Nothing in this crate may depend on GPUI. That boundary is what lets a
//! command-line tool or a mobile app reuse it later.

pub mod buffer;
pub mod case;
pub mod compare;
pub mod count;
pub mod diff;
pub mod fold;
pub mod folders;
pub mod format;
pub mod formatted;
pub mod glimpse;
pub mod history;
pub mod html;
mod insert;
pub mod keeper;
pub mod library;
pub mod links;
pub mod markdown;
pub mod motion;
pub mod note;
pub mod outline;
pub mod past;
pub mod quick_note;
pub mod recovery;
pub mod relink;
pub mod replace;
pub mod store;
pub mod table;
pub mod templates;
pub mod trash;
pub mod watch;
#[cfg(windows)]
mod windows;

pub use buffer::{Buffer, Edit, Merge, Selection};
pub use crop::Rope;
