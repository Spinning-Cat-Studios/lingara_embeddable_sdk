//! The four tables a `knowledge.v1` file must hold, as constants, and the
//! check that holds a file to them (ADR 18.12.26a §5). The constants restate
//! `knowledge/knowledge.v1.sql`; `knowledge_template_tests` holds the two
//! together.

use crate::limits::KNOWLEDGE_SCHEMA;

/// One row of `PRAGMA table_info(<table>)`: what a reader hands over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    /// The declared type, as written (`TEXT`, `INTEGER`); compared case-insensitively.
    pub decl_type: String,
    pub not_null: bool,
    /// The column's position in the primary key, from 1; 0 when it is not in it.
    pub pk: u8,
}

/// A table and its columns, in declaration order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub name: String,
    pub columns: Vec<Column>,
}

/// Why a file is invalid (§5): the run proceeds as if the dialogue had no
/// `knowledge` member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KnowledgeFault {
    /// A must-have table is missing (`column: None`), or one of its columns is
    /// missing, extra, renamed, retyped, or has a changed `NOT NULL` or key.
    Table { table: String, column: Option<String> },
    /// `lingara_meta`'s `schema` row is absent or is not `knowledge.v1`.
    Version,
}

/// `(name, declared type, NOT NULL, primary-key position)`.
type Spec = (&'static str, &'static str, bool, u8);

const LINGARA_META: &[Spec] = &[("name", "TEXT", true, 1), ("value", "TEXT", true, 0)];
const NPC: &[Spec] = &[("dialogue", "TEXT", true, 1), ("npc", "TEXT", true, 2)];
const ENTRY: &[Spec] = &[("dialogue", "TEXT", true, 1), ("id", "TEXT", true, 2), ("fact", "TEXT", true, 0), ("body", "TEXT", true, 0)];
const NPC_KNOWS: &[Spec] =
    &[("dialogue", "TEXT", true, 1), ("npc", "TEXT", true, 2), ("entry", "TEXT", true, 3), ("rank", "INTEGER", true, 0)];

/// The must-have tables, in the order they are checked.
const TABLES: &[(&str, &[Spec])] = &[("lingara_meta", LINGARA_META), ("npc", NPC), ("entry", ENTRY), ("npc_knows", NPC_KNOWS)];

/// The four tables as `PRAGMA table_info` reports them for `knowledge.v1.sql`.
pub fn schema_tables() -> Vec<Table> {
    let column = |&(name, decl_type, not_null, pk): &Spec| Column { name: name.into(), decl_type: decl_type.into(), not_null, pk };
    TABLES.iter().map(|(name, specs)| Table { name: (*name).into(), columns: specs.iter().map(column).collect() }).collect()
}

/// Holds `tables` to the four must-have tables, ignoring every other table,
/// then `schema_row` (the `value` of `lingara_meta`'s `schema` row) to
/// `knowledge.v1`. The first fault wins.
pub fn check_tables(tables: &[Table], schema_row: Option<&str>) -> Result<(), KnowledgeFault> {
    for (name, specs) in TABLES {
        let found = tables.iter().find(|t| t.name.eq_ignore_ascii_case(name));
        let Some(table) = found else {
            return Err(KnowledgeFault::Table { table: (*name).into(), column: None });
        };
        check_columns(name, specs, &table.columns)?;
    }
    if schema_row == Some(KNOWLEDGE_SCHEMA) { Ok(()) } else { Err(KnowledgeFault::Version) }
}

/// Position by position: the first column that differs names the fault, and a
/// column only one side has (missing or appended) is named by its own name.
fn check_columns(table: &str, specs: &[Spec], columns: &[Column]) -> Result<(), KnowledgeFault> {
    let fault = |column: &str| KnowledgeFault::Table { table: table.into(), column: Some(column.into()) };
    for (i, &(name, decl_type, not_null, pk)) in specs.iter().enumerate() {
        let Some(column) = columns.get(i) else { return Err(fault(name)) };
        let same = column.name.eq_ignore_ascii_case(name)
            && column.decl_type.eq_ignore_ascii_case(decl_type)
            && column.not_null == not_null
            && column.pk == pk;
        if !same {
            return Err(fault(name));
        }
    }
    match columns.get(specs.len()) {
        Some(extra) => Err(fault(&extra.name)),
        None => Ok(()),
    }
}
