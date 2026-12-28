//! The notanib engine: text, Markdown and files, with no user interface.
//!
//! Nothing in this crate may depend on GPUI. That boundary is what lets a
//! command-line tool or a mobile app reuse it later.

pub mod buffer;
pub mod markdown;
pub mod motion;
pub mod note;
pub mod recovery;
pub mod store;
pub mod watch;

pub use buffer::{Buffer, Edit, Merge, Selection};
pub use crop::Rope;
