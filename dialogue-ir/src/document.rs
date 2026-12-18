//! Either kind of dialogue (ADR 3.11.26g §1): what [`load_document`] answers.
//! [`crate::from_json`] and [`crate::load`] keep answering a static graph and
//! refuse a procedural one by name.

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::ir::{DialogueIr, SCHEMA_V2, SCHEMA_V3};
use crate::procedural::ProceduralDialogue;
use crate::validate::{Strictness, validate_with};
use crate::{IrError, Rule, Warning, parse_json, shape, shape_v2, version};

/// A dialogue of either kind. Unboxed on purpose: a caller matches on it once
/// per load, and §1 publishes this shape.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum Document {
    Static(DialogueIr),
    Procedural(ProceduralDialogue),
}

impl Document {
    /// The canonical text of either kind, under the schema
    /// [`crate::version::write_schema`] chooses: a procedural document is
    /// `dialogue.v2`, or `dialogue.v3` with `knowledge` (ADR 18.12.26a §1).
    pub fn to_canonical_json(&self) -> String {
        match self {
            Document::Static(ir) => ir.to_canonical_json(),
            Document::Procedural(doc) => crate::canonical::to_string(&crate::canonical::procedural_normal_form(doc)),
        }
    }

    /// The document's own id.
    pub fn id(&self) -> &str {
        match self {
            Document::Static(ir) => &ir.id,
            Document::Procedural(doc) => &doc.id,
        }
    }
}

/// Reads either kind from an already-parsed value: the shape walk of the
/// schema it declares, then the types. A v1 document is opened as v2 (§2); a
/// v2 or v3 one is walked as v2, the walk told which (ADR 18.12.26a §1).
pub fn document_from_value(value: &Value) -> Result<Document, IrError> {
    let schema = value.get("schema").and_then(Value::as_str);
    if schema == Some(SCHEMA_V3) && value.get("kind").and_then(Value::as_str) == Some("adaptive") {
        return Err(adaptive_refusal());
    }
    let Some(read_as) = schema.filter(|s| *s == SCHEMA_V2 || *s == SCHEMA_V3) else {
        shape::walk(value)?;
        return Ok(Document::Static(version::read_v1(typed(value.clone())?)));
    };
    let procedural = shape_v2::walk(value, read_as)?;
    // `kind` is not a field: the variant carries it, and the canonical writer
    // writes it back.
    let mut body = value.clone();
    body.as_object_mut().map(|map| map.remove("kind"));
    if procedural { Ok(Document::Procedural(typed(body)?)) } else { Ok(Document::Static(typed(body)?)) }
}

/// An adaptive document is not a [`Document`] (ADR 18.12.26b §3), so it is
/// refused by name, as `from_value` refuses a procedural one;
/// [`crate::load_adaptive`] reads it.
fn adaptive_refusal() -> IrError {
    IrError::new(Rule::KindMismatch, "kind", "is an adaptive dialogue: use load_adaptive")
}

/// The walk has held every member to the type this deserialise reads, so a
/// failure here is a gap in the walk, still reported rather than panicked.
pub(crate) fn typed<T: DeserializeOwned>(value: Value) -> Result<T, IrError> {
    serde_json::from_value(value).map_err(|err| IrError::new(Rule::Bound, "", err.to_string()))
}

/// Reads and validates either kind: a document ready to run or to plan, and
/// its warnings.
pub fn load_document(text: &str) -> Result<(Document, Vec<Warning>), IrError> {
    let doc = document_from_value(&parse_json(text)?)?;
    let warnings = validate_with(&doc, Strictness::Load)?;
    Ok((doc, warnings))
}
