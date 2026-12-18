//! `dialogue.v3`'s `knowledge` member and the `knowledge.v1` database it
//! names (ADR 18.12.26a). The member is a reference to a file the game ships;
//! the file's schema is `dialogue-ir/knowledge/knowledge.v1.sql`.
//!
//! Nothing here opens a file: SQLite stays out of this crate. A reader (the
//! core, ADR 18.12.26h) runs the queries and hands the results to
//! [`check_tables`], [`check_rows`] and [`select`], so every reader agrees on
//! what a file means.

mod rows;
mod select;
mod tables;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::limits::{KNOWLEDGE_DATABASE_PATTERN, MAX_KNOWLEDGE_DATABASE_CHARS, MAX_KNOWLEDGE_ENTRIES};
use crate::path::member;
use crate::shape::{Member, object, one_of, string};
use crate::shape_v2::small;
use crate::{IrError, Rule};

pub use rows::{
    CheckedKnowledge, EntryRow, KnowledgeRows, KnowledgeScope, KnownEntry, KnowsRow, MAX_ROW_FAULTS, NpcRow, RowFault, check_rows,
};
pub use select::{Selected, select};
pub use tables::{Column, KnowledgeFault, Table, check_tables, schema_tables};

/// The top-level `knowledge` member (§2): which database the dialogue's NPCs
/// know their facts from, and how many facts it fills in one turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Knowledge {
    /// A file name, never a path: [`KNOWLEDGE_DATABASE_PATTERN`].
    pub database: String,
    /// 1 to [`MAX_KNOWLEDGE_ENTRIES`]: the most facts the database fills in one turn.
    pub max_entries: u8,
    /// Absent reads as `rank`; the normal form always writes it.
    #[serde(default)]
    pub order: KnowledgeOrder,
}

impl Knowledge {
    /// A reference with the default order.
    pub fn new(database: &str, max_entries: u8) -> Self {
        Knowledge { database: database.into(), max_entries, order: KnowledgeOrder::default() }
    }
}

/// Which keys a turn fills first when more have an entry than `max_entries` (§7).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeOrder {
    /// By the chosen entry's `rank`, ties in `may_disclose` order.
    #[default]
    Rank,
    /// In `may_disclose` order.
    Disclose,
}

const KNOWLEDGE: &[Member] =
    &[Member("database", true, string), Member("max_entries", true, small), Member("order", false, order)];

/// The member's shape walk: closed, `database` a string, `max_entries` an
/// integer, `order` one of its two words. The ranges are [`check_reference`]'s.
pub(crate) fn walk(value: &Value, path: &str) -> Result<(), IrError> {
    object(value, path, KNOWLEDGE, false)
}

fn order(value: &Value, path: &str) -> Result<(), IrError> {
    one_of(value, path, &["rank", "disclose"])
}

/// The reference's own rules (§2), on a typed document: the name pattern,
/// then the entry range. Absent is today, and passes.
pub(crate) fn check_reference(knowledge: Option<&Knowledge>) -> Result<(), IrError> {
    let Some(knowledge) = knowledge else { return Ok(()) };
    if !is_database_name(&knowledge.database) {
        let message = format!("\"{}\" must match {KNOWLEDGE_DATABASE_PATTERN}", knowledge.database);
        return Err(IrError::new(Rule::IdPattern, member("knowledge", "database"), message));
    }
    if knowledge.max_entries == 0 || usize::from(knowledge.max_entries) > MAX_KNOWLEDGE_ENTRIES {
        let message = format!("must be an integer from 1 to {MAX_KNOWLEDGE_ENTRIES}");
        return Err(IrError::new(Rule::NumberRange, member("knowledge", "max_entries"), message));
    }
    Ok(())
}

/// [`KNOWLEDGE_DATABASE_PATTERN`], written out so no regex is needed: 1 to
/// 64 bytes of `[a-z0-9._-]`, the first and last a letter or digit.
pub fn is_database_name(value: &str) -> bool {
    let bytes = value.as_bytes();
    let end = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    let inner = |b: &u8| end(b) || matches!(b, b'.' | b'_' | b'-');
    let (Some(first), Some(last)) = (bytes.first(), bytes.last()) else { return false };
    bytes.len() <= MAX_KNOWLEDGE_DATABASE_CHARS && end(first) && end(last) && bytes.iter().all(inner)
}
