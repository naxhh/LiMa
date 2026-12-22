use base64::{Engine as _, engine::general_purpose};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct Cursor {
    pub updated_at: String,
    pub id: String,
    pub rank: Option<f64>,
    #[serde(default)]
    pub sort: Option<String>,
    #[serde(default)]
    pub sort_value: Option<serde_json::Value>,
}

pub fn decode_cursor(cursor: &str) -> Result<Cursor, String> {
    let bytes = general_purpose::STANDARD
        .decode(cursor)
        .map_err(|e| e.to_string())?;
    let cursor: Cursor =
        serde_json::from_slice(&bytes).map_err(|e: serde_json::Error| e.to_string())?;

    Ok(cursor)
}

pub fn encode_cursor(cursor: &Cursor) -> String {
    general_purpose::STANDARD.encode(serde_json::to_vec(&cursor).unwrap())
}
