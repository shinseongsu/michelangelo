//! Typed view of the design file format, for code that wants fields by name. Every type keeps the
//! fields it does not know in `extra`, so reading and writing a file through these types never drops
//! data. Validation and export work on `serde_json::Value` instead (see the crate docs).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesignDoc {
    pub version: u32,
    pub nodes: Vec<DesignNode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages: Option<Vec<CanvasPage>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<Vec<Token>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    /// `reducedMotion`, `pageTransition`, `textLint`, and anything newer.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasPage {
    pub id: String,
    pub name: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A design value; `value` and `dark` are numbers for `number` tokens and strings otherwise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Token {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub value: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dark: Option<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub direction: String,
    pub gap: f64,
    pub padding: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub justify: Option<String>,
    /// `columns`, `wrap`, `rowGap`, the per-side paddings, and anything newer.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One layer. Motion, links, components, and media fields stay in `extra` with their JSON shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesignNode {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<Map<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<Layout>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<DesignNode>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl DesignDoc {
    /// Reads a document that `crate::parse_doc` accepted.
    pub fn from_value(value: Value) -> serde_json::Result<Self> {
        serde_json::from_value(value)
    }

    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}
