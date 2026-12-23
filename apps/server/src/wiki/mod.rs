pub mod index;
pub mod links;
mod notes;
pub mod qmd;
pub mod rename;

pub use index::{WikiIndexManager, compact_wiki_map};
pub use links::{
    ParsedLink, ParsedNote, RenamePatch, parse_markdown_note, preview_rename, resolve_links,
};
pub use rename::{apply_wiki_rename, normalize_wiki_rel};
