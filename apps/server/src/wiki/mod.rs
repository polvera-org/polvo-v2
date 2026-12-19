pub mod index;
pub mod links;

pub use index::{WikiIndexManager, compact_wiki_map};
pub use links::{ParsedLink, ParsedNote, RenamePatch, parse_markdown_note, preview_rename, resolve_links};
