//! The seam a dialogue's knowledge file is read through (ADR 18.12.26h §1).
//! No SQLite here: [`source`] answers the SQLite reader when the build has
//! the `knowledge` feature and the kit gave a directory, else [`NoReader`].
//! The check and the selection are `lingara-dialogue-ir`'s (C0), never
//! copied; a reader only hands over what the file holds.

#[cfg(feature = "knowledge")]
mod sqlite;

use std::sync::Arc;

use lingara_dialogue_ir::knowledge::{KnowledgeRows, Table};

use crate::config::EmbedConfig;

/// Reads one dialogue's half of a knowledge file, once per load: opened,
/// read and closed inside the call, so nothing holds a handle.
pub(crate) trait KnowledgeSource: Send + Sync {
    /// The four tables' columns, the `lingara_meta` schema row, and `dialogue`'s rows of `database`.
    fn read(&self, database: &str, dialogue: &str) -> Result<RawKnowledge, SourceFault>;
}

/// What a file holds, unchecked: C0's `check_tables` and `check_rows` decide.
// Built only by the SQLite reader and the tests' fake, so a build without
// the feature never constructs it.
#[cfg_attr(not(feature = "knowledge"), allow(dead_code))]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RawKnowledge {
    pub tables: Vec<Table>,
    pub schema_row: Option<String>,
    pub rows: KnowledgeRows,
}

/// Why nothing was read. The first three are the event's own outcomes; the
/// last two are `invalid`, their text its `detail`.
// `Missing`, `Unreadable` and `TooManyRows` come only from the SQLite reader
// (or the tests' fake), so a build without the feature never constructs them.
#[cfg_attr(not(feature = "knowledge"), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SourceFault {
    /// The kit set no `knowledge_dir`.
    NoDirectory,
    /// A directory is set, but this build has no `knowledge` feature.
    Unsupported,
    /// No file of that name in the directory.
    Missing,
    /// An open or query error, as SQLite said it.
    Unreadable(String),
    /// A row table past `KNOWLEDGE_ROWS_MAX` for the dialogue.
    TooManyRows(&'static str),
}

/// The source with nothing to read from: no directory, or no reader built.
pub(crate) struct NoReader {
    directory: bool,
}

impl KnowledgeSource for NoReader {
    fn read(&self, _database: &str, _dialogue: &str) -> Result<RawKnowledge, SourceFault> {
        Err(if self.directory { SourceFault::Unsupported } else { SourceFault::NoDirectory })
    }
}

/// The source a handle reads through, built once at `launch`.
pub(crate) fn source(config: &EmbedConfig) -> Arc<dyn KnowledgeSource> {
    #[cfg(feature = "knowledge")]
    if let Some(dir) = &config.knowledge_dir {
        return Arc::new(sqlite::SqliteSource::new(dir));
    }
    Arc::new(NoReader { directory: config.knowledge_dir.is_some() })
}
