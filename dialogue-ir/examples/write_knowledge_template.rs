//! Writes `knowledge/knowledge.v1.sqlite` from `knowledge/knowledge.v1.sql`
//! (ADR 18.12.26a §3). Run it after changing the `.sql`, and commit both:
//!
//!     cargo run -p lingara-dialogue-ir --example write_knowledge_template
//!
//! The bytes differ between machines (a SQLite file records the library that
//! wrote it), so `knowledge_template_tests` compares schemas, never bytes.

use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("knowledge");
    let sql = std::fs::read_to_string(dir.join("knowledge.v1.sql"))?;
    let template = dir.join("knowledge.v1.sqlite");
    // A new file, never one opened over the old: no stale page survives.
    if template.exists() {
        std::fs::remove_file(&template)?;
    }
    let db = rusqlite::Connection::open(&template)?;
    db.execute_batch(&sql)?;
    db.execute_batch("VACUUM;")?;
    println!("wrote {}", template.display());
    Ok(())
}
