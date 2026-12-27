//! Receives what Claude Code and Codex report about their sessions, over loopback HTTP.

pub mod claude;
pub mod codex;
pub mod describe;

use std::{net::Ipv4Addr, sync::Arc};

use axum::{
    extract::{DefaultBodyLimit, Path as UrlPath, State},
    http::{header::AUTHORIZATION, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use serde_json::{json, Value};
use tokio::net::TcpListener;

use crate::{
    agents::{Reply, Runtime, Session},
    error::AppResult,
};

pub const TOKEN: &str = "CREWISLE_HOOK_TOKEN";
pub const URL: &str = "CREWISLE_HOOK_URL";

/// A tool call can carry a whole file.
const MAX_BODY: usize = 64 * 1024 * 1024;
/// In seconds. Someone may answer a request much later.
const ANSWER_TIMEOUT: u32 = 24 * 60 * 60;

/// Starts the server on a free port and returns the port.
pub fn serve(runtime: Runtime) -> AppResult<u16> {
    let listener = tauri::async_runtime::block_on(TcpListener::bind((Ipv4Addr::LOCALHOST, 0)))?;
    let port = listener.local_addr()?.port();
    let routes = Router::new()
        .route("/hooks/{session}", post(receive))
        .route("/memory/{session}", post(use_tools))
        .route("/status/{session}", post(status))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .with_state(runtime);
    tauri::async_runtime::spawn(async move {
        if let Err(error) = axum::serve(listener, routes).await {
            eprintln!("The hook server stopped: {error}");
        }
    });
    Ok(port)
}

fn sender(runtime: &Runtime, session: &str, headers: &HeaderMap) -> Option<Arc<Session>> {
    let token = headers.get(AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ")?;
    runtime.authenticate(session, token)
}

async fn use_tools(
    State(runtime): State<Runtime>,
    UrlPath(session): UrlPath<String>,
    headers: HeaderMap,
    Json(message): Json<Value>,
) -> Response {
    let Some(session) = sender(&runtime, &session, &headers) else { return StatusCode::UNAUTHORIZED.into_response() };
    // One of them starts another agent, which takes a moment.
    match tauri::async_runtime::spawn_blocking(move || runtime.use_tools(&session, &message)).await {
        Ok(Some(reply)) => Json(reply).into_response(),
        Ok(None) => StatusCode::ACCEPTED.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn status(
    State(runtime): State<Runtime>,
    UrlPath(session): UrlPath<String>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> StatusCode {
    let Some(session) = sender(&runtime, &session, &headers) else { return StatusCode::UNAUTHORIZED };
    runtime.status(&session, &payload);
    StatusCode::OK
}

async fn receive(
    State(runtime): State<Runtime>,
    UrlPath(session): UrlPath<String>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let Some(session) = sender(&runtime, &session, &headers) else { return StatusCode::UNAUTHORIZED.into_response() };
    match runtime.report(&session, &payload) {
        Reply::Received => StatusCode::OK.into_response(),
        Reply::Context(text) => {
            let output = json!({ "hookEventName": payload["hook_event_name"], "additionalContext": text });
            Json(json!({ "hookSpecificOutput": output })).into_response()
        }
        Reply::Ask(why) => {
            let output = json!({
                "hookEventName": "PreToolUse",
                "permissionDecision": "ask",
                "permissionDecisionReason": format!("Crewisle asks first: {}", why.to_lowercase()),
            });
            Json(json!({ "hookSpecificOutput": output })).into_response()
        }
        Reply::Deny(why) => {
            let output = json!({ "hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": why });
            Json(json!({ "hookSpecificOutput": output })).into_response()
        }
        // `open` tells the runtime when this request ends, which it also does without an
        // answer here: the agent hangs up when the person rejects or interrupts in the terminal.
        Reply::Waiting { decision, open: _open } => match decision.await {
            Ok(approved) => answer(&payload["hook_event_name"], approved),
            Err(_) => StatusCode::OK.into_response(),
        },
        Reply::Allowed => answer(&payload["hook_event_name"], true),
    }
}

/// Says yes or no in the way of the hook that waited. Before a tool runs, yes is said by
/// saying nothing.
fn answer(event: &Value, approved: bool) -> Response {
    const NO: &str = "The user rejected this request.";
    let mut output = match (event == "PreToolUse", approved) {
        (true, true) => return StatusCode::OK.into_response(),
        (true, false) => json!({ "permissionDecision": "deny", "permissionDecisionReason": NO }),
        (false, true) => json!({ "decision": { "behavior": "allow" } }),
        (false, false) => json!({ "decision": { "behavior": "deny", "message": NO } }),
    };
    output["hookEventName"] = event.clone();
    Json(json!({ "hookSpecificOutput": output })).into_response()
}
