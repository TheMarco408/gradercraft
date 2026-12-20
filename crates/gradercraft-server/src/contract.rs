//! The API contract: GraderCraft's OpenAPI document, kept in
//! `contract/openapi.json`. The web app's types are generated from it, so a
//! route GraderCraft serves must match it.

use serde_json::Value;
use std::sync::OnceLock;

const CONTRACT: &str = include_str!("../../../contract/openapi.json");
const METHODS: &[&str] = &["get", "post", "put", "patch", "delete"];

/// The parsed contract.
pub fn document() -> &'static Value {
    static DOC: OnceLock<Value> = OnceLock::new();
    DOC.get_or_init(|| serde_json::from_str(CONTRACT).expect("contract/openapi.json is valid JSON"))
}

/// Every operation in the contract as `(METHOD, path)`, sorted.
pub fn operations() -> Vec<(String, String)> {
    let mut found = Vec::new();
    if let Some(paths) = document()["paths"].as_object() {
        for (path, item) in paths {
            for method in METHODS {
                if item.get(*method).is_some() {
                    found.push((method.to_uppercase(), path.clone()));
                }
            }
        }
    }
    found.sort();
    found
}

/// The contract operations GraderCraft does not serve yet.
pub fn missing() -> Vec<(String, String)> {
    operations()
        .into_iter()
        .filter(|(method, path)| !crate::ROUTES.iter().any(|(m, p)| m == method && p == path))
        .collect()
}
