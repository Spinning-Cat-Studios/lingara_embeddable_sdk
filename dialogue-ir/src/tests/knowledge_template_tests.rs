//! The committed `knowledge.v1` template against its `.sql` and the
//! validator's constants (ADR 18.12.26a §3): AC9. Schemas are compared, never
//! bytes, because a SQLite file records the library that wrote it.

use rusqlite::{Connection, OpenFlags};

use crate::knowledge::{Column, Table, check_tables};

fn knowledge_file(name: &str) -> String {
    format!("{}/knowledge/{name}", env!("CARGO_MANIFEST_DIR"))
}

/// `sqlite_master`, not its 3.33 alias, so an older library can run it too.
fn master(db: &Connection) -> Vec<(String, String, String, Option<String>)> {
    let mut query = db.prepare("SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY type, name").unwrap();
    query.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap().map(Result::unwrap).collect()
}

fn meta(db: &Connection) -> Vec<(String, String)> {
    let mut query = db.prepare("SELECT name, value FROM lingara_meta ORDER BY name").unwrap();
    query.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect()
}

/// Every table, as `PRAGMA table_info` reports it: what a reader hands over.
fn tables(db: &Connection) -> Vec<Table> {
    let names: Vec<String> = master(db).into_iter().filter(|(kind, ..)| kind == "table").map(|(_, name, ..)| name).collect();
    names
        .into_iter()
        .map(|name| {
            let mut info = db.prepare(&format!("PRAGMA table_info({name})")).unwrap();
            let column = |r: &rusqlite::Row<'_>| Ok(Column { name: r.get(1)?, decl_type: r.get(2)?, not_null: r.get(3)?, pk: r.get(5)? });
            let columns = info.query_map([], column).unwrap().map(Result::unwrap).collect();
            Table { name, columns }
        })
        .collect()
}

// 18.12.26a AC9
#[test]
fn template_schema_matches_the_sql() {
    let template = Connection::open_with_flags(knowledge_file("knowledge.v1.sqlite"), OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let fresh = Connection::open_in_memory().unwrap();
    fresh.execute_batch(&std::fs::read_to_string(knowledge_file("knowledge.v1.sql")).unwrap()).unwrap();
    assert_eq!(master(&template), master(&fresh));
    assert_eq!(meta(&template), meta(&fresh));
    assert_eq!(meta(&fresh), [("schema".to_string(), "knowledge.v1".to_string())]);
    for db in [&template, &fresh] {
        let schema_row = meta(db).into_iter().find(|(name, _)| name == "schema").map(|(_, value)| value);
        assert_eq!(check_tables(&tables(db), schema_row.as_deref()), Ok(()));
    }
}
