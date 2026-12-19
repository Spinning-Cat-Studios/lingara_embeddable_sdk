//! The SQLite reader over real files (ADR 18.12.26h §2), built only with the
//! `knowledge` feature: C0's committed template, copied into a scratch
//! directory and filled with rows, then read the way a load reads it.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use lingara_dialogue_ir::knowledge::{EntryRow, KnowsRow, NpcRow, schema_tables};
use rusqlite::Connection;

use crate::config::EmbedConfig;
use crate::knowledge::{SourceFault, source};
use crate::limits::KNOWLEDGE_ROWS_MAX;

const DB: &str = "village.sqlite";

/// A fresh directory under the system's temp dir, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("lingara-knowledge-{tag}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn file(&self) -> PathBuf {
        self.0.join(DB)
    }

    /// C0's template, with `sql` run over it.
    fn template(&self, sql: &str) {
        let template = Path::new(env!("CARGO_MANIFEST_DIR")).join("../dialogue-ir/knowledge/knowledge.v1.sqlite");
        fs::copy(template, self.file()).unwrap();
        let conn = Connection::open(self.file()).unwrap();
        conn.execute_batch(sql).unwrap();
    }

    fn read(&self) -> Result<crate::knowledge::RawKnowledge, SourceFault> {
        let config = EmbedConfig { knowledge_dir: Some(self.0.to_str().unwrap().to_owned()), ..EmbedConfig::default() };
        source(&config).read(DB, "village")
    }

    /// Every name in the directory but the database's own.
    fn beside(&self) -> Vec<String> {
        let names = fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned());
        names.filter(|n| n != DB).collect()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const ROWS: &str = "
    INSERT INTO npc VALUES ('village', 'elena'), ('other', 'elena');
    INSERT INTO entry VALUES ('village', 'w1', 'well', 'full of water'), ('village', 'b1', 'well', x'00');
    INSERT INTO npc_knows VALUES ('village', 'elena', 'w1', 2), ('village', 'elena', 'b1', 'high');
";

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

fn reads_the_template_with_rows() {
    let scratch = Scratch::new("rows");
    scratch.template(ROWS);
    let raw = scratch.read().expect("a good file");
    assert_eq!(raw.tables, schema_tables(), "PRAGMA table_info is C0's shape");
    assert_eq!(raw.schema_row.as_deref(), Some("knowledge.v1"));
    assert_eq!(raw.rows.npcs, vec![NpcRow { dialogue: some("village"), npc: some("elena") }], "only this dialogue's rows");
    // In key order: `WHERE dialogue = ?1` walks the primary key's index.
    let entries = vec![
        EntryRow { dialogue: some("village"), id: some("b1"), fact: some("well"), body: None },
        EntryRow { dialogue: some("village"), id: some("w1"), fact: some("well"), body: some("full of water") },
    ];
    assert_eq!(raw.rows.entries, entries, "a BLOB in a TEXT column is None");
    let knows = vec![
        KnowsRow { dialogue: some("village"), npc: some("elena"), entry: some("b1"), rank: None },
        KnowsRow { dialogue: some("village"), npc: some("elena"), entry: some("w1"), rank: Some(2) },
    ];
    assert_eq!(raw.rows.knows, knows, "text in an INTEGER column is None");
}

fn missing_and_unreadable_files() {
    let scratch = Scratch::new("faults");
    assert_eq!(scratch.read(), Err(SourceFault::Missing));
    assert!(!scratch.file().exists(), "a missing file is not created");
    fs::write(scratch.file(), "not a database, just text that is long enough to be a header").unwrap();
    assert!(matches!(scratch.read(), Err(SourceFault::Unreadable(_))), "a file that is not SQLite");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        scratch.template(ROWS);
        fs::set_permissions(scratch.file(), fs::Permissions::from_mode(0o000)).unwrap();
        assert!(matches!(scratch.read(), Err(SourceFault::Unreadable(_))), "a file the process may not read");
        fs::set_permissions(scratch.file(), fs::Permissions::from_mode(0o644)).unwrap();
    }
}

fn too_many_rows() {
    let scratch = Scratch::new("many");
    let values: Vec<String> = (0..=KNOWLEDGE_ROWS_MAX).map(|i| format!("('village', 'e{i}', 'well', 'body')")).collect();
    scratch.template(&format!("INSERT INTO entry VALUES {};", values.join(",")));
    assert_eq!(scratch.read(), Err(SourceFault::TooManyRows("entry")), "4,097 rows is refused, never truncated");
}

fn a_write_lock_does_not_stop_a_read() {
    let scratch = Scratch::new("locked");
    scratch.template(ROWS);
    let writer = Connection::open(scratch.file()).unwrap();
    writer.execute_batch("BEGIN EXCLUSIVE; INSERT INTO npc VALUES ('village', 'tomas');").unwrap();
    assert!(scratch.read().is_ok(), "immutable takes no lock");
    writer.execute_batch("ROLLBACK;").unwrap();
}

#[cfg(unix)]
fn a_read_only_directory_reads_and_gains_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("ro");
    scratch.template(&format!("{ROWS} PRAGMA journal_mode=WAL;"));
    let _ = fs::remove_file(scratch.0.join(format!("{DB}-wal")));
    let _ = fs::remove_file(scratch.0.join(format!("{DB}-shm")));
    fs::set_permissions(&scratch.0, fs::Permissions::from_mode(0o555)).unwrap();
    let read = scratch.read();
    let beside = scratch.beside();
    fs::set_permissions(&scratch.0, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(read.map(|raw| raw.rows.npcs.len()), Ok(1), "a WAL-mode file in a read-only directory reads");
    assert!(beside.is_empty(), "no -shm, -wal or -journal: {beside:?}");
}

// 18.12.26h AC10
#[test]
fn the_reader_reads_and_never_writes() {
    reads_the_template_with_rows();
    missing_and_unreadable_files();
    too_many_rows();
    a_write_lock_does_not_stop_a_read();
    #[cfg(unix)]
    a_read_only_directory_reads_and_gains_nothing();
}

// 18.12.26h AC11
#[test]
fn developer_tables_are_never_read() {
    let scratch = Scratch::new("dev");
    scratch.template(&format!("{ROWS} CREATE TABLE quests (id TEXT); INSERT INTO quests VALUES ('q1');"));
    let before = fs::read(scratch.file()).unwrap();
    let raw = scratch.read().expect("a good file");
    assert_eq!(raw.tables.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["lingara_meta", "npc", "entry", "npc_knows"]);
    assert_eq!(fs::read(scratch.file()).unwrap(), before, "the file's bytes are unchanged");
    assert!(scratch.beside().is_empty(), "and nothing was created beside it");

    // The reader's SQL names the four tables and nothing else.
    let reader = include_str!("../knowledge/sqlite.rs");
    let named: Vec<&str> = reader.split("FROM ").skip(1).filter_map(|rest| rest.split([' ', '"']).next()).collect();
    assert!(!named.is_empty() && named.iter().all(|t| ["lingara_meta", "npc", "entry", "npc_knows"].contains(t)), "{named:?}");
}
