//! The SQLite reader (ADR 18.12.26h §2), built only with the `knowledge`
//! feature. It opens the file immutable and read-only, so it takes no lock
//! and never creates, writes or journals anything (no `-shm`, no `-wal`), and
//! it names no table but the four `knowledge.v1` must hold.

use std::path::{Path, PathBuf};

use lingara_dialogue_ir::knowledge::{Column, EntryRow, KnowledgeRows, KnowsRow, NpcRow, Table, check_tables};
use lingara_dialogue_ir::limits::KNOWLEDGE_SCHEMA;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags, Row};

use super::{KnowledgeSource, RawKnowledge, SourceFault};
use crate::limits::KNOWLEDGE_ROWS_MAX;

/// The four tables, in the order `check_tables` reads them.
const TABLES: [&str; 4] = ["lingara_meta", "npc", "entry", "npc_knows"];

/// Reads files in one directory, by name.
pub(crate) struct SqliteSource {
    dir: PathBuf,
}

impl SqliteSource {
    pub(crate) fn new(dir: &str) -> Self {
        Self { dir: PathBuf::from(dir) }
    }
}

impl KnowledgeSource for SqliteSource {
    fn read(&self, database: &str, dialogue: &str) -> Result<RawKnowledge, SourceFault> {
        // `database` already matched C0's pattern, so it cannot leave `dir`.
        let path = self.dir.join(database);
        if !path.is_file() {
            return Err(SourceFault::Missing);
        }
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(uri(&path), flags).map_err(unreadable)?;
        read(&conn, dialogue)
    }
}

fn unreadable(error: rusqlite::Error) -> SourceFault {
    SourceFault::Unreadable(error.to_string())
}

/// `file:<path>?immutable=1`, the path's `%`, `?` and `#` escaped, and a
/// Windows path spelled `file:///C:/…` with forward slashes.
fn uri(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let escaped = text.replace('%', "%25").replace('?', "%3f").replace('#', "%23");
    let lead = if escaped.starts_with('/') { "" } else { "///" };
    format!("file:{lead}{escaped}?immutable=1")
}

/// The tables first; their rows only when the four tables are as C0 says,
/// so a renamed column is the check's `invalid`, not a failed query.
fn read(conn: &Connection, dialogue: &str) -> Result<RawKnowledge, SourceFault> {
    let mut tables = Vec::new();
    for name in TABLES {
        let columns = columns(conn, name).map_err(unreadable)?;
        if !columns.is_empty() {
            tables.push(Table { name: name.into(), columns });
        }
    }
    if check_tables(&tables, Some(KNOWLEDGE_SCHEMA)).is_err() {
        return Ok(RawKnowledge { tables, schema_row: None, rows: KnowledgeRows::default() });
    }
    let schema_row = schema_row(conn).map_err(unreadable)?;
    let rows = KnowledgeRows {
        npcs: rows(conn, "npc", "SELECT dialogue, npc FROM npc", dialogue, |r| Ok(NpcRow { dialogue: text(r, 0), npc: text(r, 1) }))?,
        entries: rows(conn, "entry", "SELECT dialogue, id, fact, body FROM entry", dialogue, |r| {
            Ok(EntryRow { dialogue: text(r, 0), id: text(r, 1), fact: text(r, 2), body: text(r, 3) })
        })?,
        knows: rows(conn, "npc_knows", "SELECT dialogue, npc, entry, rank FROM npc_knows", dialogue, |r| {
            Ok(KnowsRow { dialogue: text(r, 0), npc: text(r, 1), entry: text(r, 2), rank: integer(r, 3) })
        })?,
    };
    Ok(RawKnowledge { tables, schema_row, rows })
}

/// `PRAGMA table_info`, as C0's `Column`s; empty when the table is absent.
fn columns(conn: &Connection, table: &str) -> rusqlite::Result<Vec<Column>> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let read = |row: &Row<'_>| {
        let (not_null, pk): (i64, i64) = (row.get(3)?, row.get(5)?);
        Ok(Column { name: row.get(1)?, decl_type: row.get(2)?, not_null: not_null != 0, pk: u8::try_from(pk).unwrap_or(u8::MAX) })
    };
    stmt.query_map([], read)?.collect()
}

fn schema_row(conn: &Connection) -> rusqlite::Result<Option<String>> {
    let mut stmt = conn.prepare("SELECT value FROM lingara_meta WHERE name = 'schema'")?;
    let mut found = stmt.query([])?;
    Ok(match found.next()? {
        Some(row) => text(row, 0),
        None => None,
    })
}

/// One row table's rows for `dialogue`, refused past the bound rather than
/// truncated: which rows a cut kept would depend on SQLite's scan order.
fn rows<T>(conn: &Connection, table: &'static str, select: &str, dialogue: &str, map: impl FnMut(&Row<'_>) -> rusqlite::Result<T>) -> Result<Vec<T>, SourceFault> {
    let sql = format!("{select} WHERE dialogue = ?1 LIMIT {}", KNOWLEDGE_ROWS_MAX + 1);
    let mut stmt = conn.prepare(&sql).map_err(unreadable)?;
    let found: Vec<T> = stmt.query_map([dialogue], map).map_err(unreadable)?.collect::<rusqlite::Result<_>>().map_err(unreadable)?;
    if found.len() > KNOWLEDGE_ROWS_MAX {
        return Err(SourceFault::TooManyRows(table));
    }
    Ok(found)
}

/// A `TEXT` cell; NULL or any other storage class is `None` (C0 §5).
fn text(row: &Row<'_>, i: usize) -> Option<String> {
    match row.get_ref(i).ok()? {
        ValueRef::Text(bytes) => String::from_utf8(bytes.to_vec()).ok(),
        _ => None,
    }
}

/// An `INTEGER` cell; NULL or any other storage class is `None`.
fn integer(row: &Row<'_>, i: usize) -> Option<i64> {
    match row.get_ref(i).ok()? {
        ValueRef::Integer(n) => Some(n),
        _ => None,
    }
}
