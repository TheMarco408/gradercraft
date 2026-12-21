//! Turns an HTTP request into the facts `gradercraft_core::access` rules use.

use axum::http::{HeaderMap, Method};
use gradercraft_core::access::RequestFacts;
use std::net::SocketAddr;

pub fn request_facts(
    peer: Option<SocketAddr>,
    method: &Method,
    headers: &HeaderMap,
) -> RequestFacts {
    let text = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
    };
    RequestFacts {
        peer: peer.map(|addr| addr.ip().to_canonical()),
        host: text("host"),
        method: method.as_str().to_string(),
        sec_fetch_site: text("sec-fetch-site"),
        sec_fetch_mode: text("sec-fetch-mode"),
        sec_fetch_dest: text("sec-fetch-dest"),
        origin: text("origin"),
        forwarded: headers.contains_key("x-forwarded-for")
            || headers.contains_key("x-forwarded-proto"),
        // Filled in by the guard from the session (`session::identify`).
        signed_in: false,
        // Filled in by the guard from the owner cookie (`session::identify`).
        owner_cookie: false,
        // GraderCraft does not share courses with other accounts on this
        // computer; the field is part of the contract.
        shared_account: false,
    }
}
