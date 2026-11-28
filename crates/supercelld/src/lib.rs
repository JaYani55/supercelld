//! SupercellD prototype server.
//!
//! HTTP API (MCP-style surface for buyer agents and creators):
//!   POST /cells                create a KB cell (spins it up, activates CLEF)
//!   GET  /cells                list cells
//!   GET  /cells/:id            cell details + CLEF status
//!   POST /cells/:id/notes      write a .md note into the cell workspace
//!   GET  /cells/:id/notes      list notes in the cell workspace (reader)
//!   GET  /cells/:id/notes/:note  read one note's raw Markdown (reader)
//!   POST /cells/:id/publish    rebuild the graph from the notes workspace
//!   POST /cells/:id/query      CLEF adaptive retrieval + graph traversal
//!   GET  /cells/:id/health     cell health incl. CLEF activation
//!
//! Also usable as a library (the Tauri desktop shell embeds `serve`).

pub mod cell;
pub mod clef;

pub const DEFAULT_PORT: u16 = 8787;

use crate::cell::{project, Cell};
use crate::clef::{fallback_decision, decide, ClefClient, ClefMode};
use anyhow::Result;
use axum::{
    extract::{Path as AxumPath, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use tower_http::cors::{Any, CorsLayer};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Clone)]
pub struct AppState {
    data_dir: PathBuf,
    clef: Arc<ClefClient>,
    cells: Arc<RwLock<HashMap<String, Arc<Cell>>>>,
}

#[derive(serde::Deserialize)]
struct CreateCellReq {
    name: String,
}

#[derive(serde::Deserialize)]
struct PutNoteReq {
    path: String,
    content: String,
}

#[derive(serde::Deserialize)]
struct QueryReq {
    question: String,
}

/// Build the application router over the given state.
pub fn router(state: AppState) -> Router {
    // The Tauri webview loads the UI from a different origin (dev: localhost:5173,
    // prod: tauri://localhost) than the API (127.0.0.1:8787), so allow CORS.
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);
    Router::new()
        .route("/health", get(|| async { Json(serde_json::json!({"ok": true})) }))
        .route("/cells", post(create_cell).get(list_cells))
        .route("/cells/:id", get(get_cell))
        .route("/cells/:id/notes", post(put_note).get(list_notes))
        .route("/cells/:id/notes/:note", get(read_note).delete(delete_note))
        .route("/cells/:id/publish", post(publish_cell))
        .route("/cells/:id/query", post(query_cell))
        .route("/cells/:id/health", get(cell_health))
        .route("/cells/:id/logs", get(cell_logs))
        .layer(cors)
        .with_state(state)
}

/// Serve with settings from the environment
/// (`SUPERCELLD_DATA_DIR`, `SUPERCELLD_CLEF_URL`, `SUPERCELLD_CLEF_MODEL`,
/// `SUPERCELLD_PORT`). Used by the headless binary.
pub async fn serve_from_env() -> Result<()> {
    let data_dir = std::env::var("SUPERCELLD_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("supercelld-data"));
    let clef_base = std::env::var("SUPERCELLD_CLEF_URL")
        .unwrap_or_else(|_| clef::DEFAULT_CLEF_URL.to_string());
    let clef_model = std::env::var("SUPERCELLD_CLEF_MODEL")
        .unwrap_or_else(|_| clef::DEFAULT_CLEF_MODEL.to_string());
    let port: u16 = std::env::var("SUPERCELLD_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(DEFAULT_PORT);
    serve(data_dir, clef_base, clef_model, port).await
}

/// Serve with explicit settings. Embeddable (Tauri desktop shell uses this).
pub async fn serve(
    data_dir: PathBuf,
    clef_base: String,
    clef_model: String,
    port: u16,
) -> Result<()> {
    std::fs::create_dir_all(&data_dir)?;

    let state = load_state(data_dir, clef_base, clef_model).await?;
    let app = router(state);
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    println!("supercelld listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

/// Re-open existing cells on disk (spinning each up in the background) and
/// return the shared application state.
pub async fn load_state(
    data_dir: PathBuf,
    clef_base: String,
    clef_model: String,
) -> Result<AppState> {
    std::fs::create_dir_all(&data_dir)?;
    let clef = Arc::new(ClefClient::new(&clef_base, &clef_model));
    let mut cells = HashMap::new();

    if let Ok(entries) = std::fs::read_dir(&data_dir) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                if let Some(id) = entry.file_name().to_str().map(|s| s.to_string()) {
                    match Cell::open(&data_dir, &id, clef.clone()) {
                        Ok(cell) => {
                            let c = cell.clone();
                            tokio::spawn(async move { c.spin_up().await });
                            cells.insert(id, cell);
                        }
                        Err(e) => eprintln!("skipping {}: {e}", entry.path().display()),
                    }
                }
            }
        }
    }

    println!("CLEF: model {clef_model} via LM Studio at {clef_base}");
    Ok(AppState {
        data_dir,
        clef,
        cells: Arc::new(RwLock::new(cells)),
    })
}

pub(crate) fn slug(name: &str) -> anyhow::Result<String> {
    let s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let collapsed: Vec<&str> = s.split('-').filter(|p| !p.is_empty()).collect();
    let slug = collapsed.join("-");
    anyhow::ensure!(!slug.is_empty(), "cell name must contain letters or digits");
    Ok(format!("kb_{slug}"))
}

async fn create_cell(
    State(state): State<AppState>,
    Json(req): Json<CreateCellReq>,
) -> Result<(StatusCode, Json<serde_json::Value>), (StatusCode, String)> {
    let id = slug(&req.name).map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;

    let mut cells = state.cells.write().await;
    if cells.contains_key(&id) {
        return Err((StatusCode::CONFLICT, format!("cell '{id}' already exists")));
    }

    let cell = Cell::create(&state.data_dir, &req.name, state.clef.clone())
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    cell.add_log("cell_created", serde_json::json!({"name": req.name}))
        .await;
    cells.insert(id.clone(), cell.clone());
    drop(cells);

    // Spin up: graph rebuild + CLEF activation via LM Studio.
    cell.spin_up().await;
    let status = cell.clef_status.read().await.clone();

    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "id": cell.id,
            "name": cell.name,
            "workspace": cell.dir.display().to_string(),
            "notes_dir": cell.notes_dir().display().to_string(),
            "graph_db": cell.dir.join("graph.db").display().to_string(),
            "clef": status,
        })),
    ))
}

async fn list_cells(State(state): State<AppState>) -> Json<serde_json::Value> {
    let cells = state.cells.read().await;
    let list: Vec<serde_json::Value> = cells
        .values()
        .map(|c| serde_json::json!({"id": c.id, "name": c.name}))
        .collect();
    Json(serde_json::json!({ "cells": list }))
}

async fn get_cell(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cell = find_cell(&state, &id).await?;
    let topics = cell.topics().await;
    let status = cell.clef_status.read().await.clone();
    Ok(Json(serde_json::json!({
        "id": cell.id,
        "name": cell.name,
        "workspace": cell.dir.display().to_string(),
        "topics": topics,
        "clef": status,
    })))
}

async fn list_notes(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cell = find_cell(&state, &id).await?;
    let notes = cell
        .list_notes()
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({ "cell": cell.id, "notes": notes })))
}

async fn read_note(
    State(state): State<AppState>,
    AxumPath((id, note)): AxumPath<(String, String)>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cell = find_cell(&state, &id).await?;
    let (meta, raw) = cell
        .read_note(&note)
        .await
        .map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))?;
    Ok(Json(serde_json::json!({
        "meta": meta,
        "raw": raw,
    })))
}

async fn delete_note(
    State(state): State<AppState>,
    AxumPath((id, note)): AxumPath<(String, String)>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cell = find_cell(&state, &id).await?;
    cell.delete_note(&note)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({ "deleted": note })))
}

async fn put_note(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<PutNoteReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cell = find_cell(&state, &id).await?;
    let note = cell
        .put_note(&req.path, &req.content)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let topics = cell.topics().await;
    let warning = if note.topics.is_empty() {
        Some(format!(
            "note has no frontmatter topics — it is only indexed under its title '{}'; add topics: [..] to make it retrievable by subject",
            note.title
        ))
    } else {
        None
    };
    Ok(Json(serde_json::json!({
        "written": note.path,
        "title": note.title,
        "topics": note.topics,
        "links": note.links,
        "topic_index": topics,
        "warning": warning,
    })))
}

async fn publish_cell(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cell = find_cell(&state, &id).await?;
    let n = cell
        .commit_graph()
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let topics = cell.topics().await;
    Ok(Json(serde_json::json!({
        "published": true,
        "nodes": n,
        "topic_index": topics,
    })))
}

async fn query_cell(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<QueryReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cell = find_cell(&state, &id).await?;
    let topics = cell.topics().await;
    if topics.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("cell '{}' has an empty Topic Index — publish notes first", id),
        ));
    }
    cell.add_log("query_received", serde_json::json!({"question": req.question}))
        .await;

    // CLEF adaptive retrieval: local decision model, heuristic fallback.
    let (decision, mode, raw, confidence) = match state.clef.classify(&req.question, &topics).await
    {
        Ok((ranked, raw)) => {
            let conf = ranked.confidence;
            let d = decide(&ranked);
            (d, ClefMode::LmStudio, raw, Some(conf))
        }
        Err(_) => {
            let d = fallback_decision(&req.question, &topics);
            let raw = serde_json::to_string(&d).unwrap();
            (d, ClefMode::Fallback, raw, None)
        }
    };
    cell.add_log(
        "clef_decision",
        serde_json::json!({
            "mode": mode,
            "entry_notes": decision.entry_notes,
            "depth": decision.depth,
            "max_nodes": decision.max_nodes,
            "confidence": confidence,
        }),
    )
    .await;

    let nodes = cell
        .traverse(&decision.entry_notes, decision.depth, decision.max_nodes)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    cell.add_log(
        "query_completed",
        serde_json::json!({"results": nodes.len(), "max_hop": nodes.iter().map(|n| n.hop).max()}),
    )
    .await;

    Ok(Json(serde_json::json!({
        "cell": cell.id,
        "clef": {
            "mode": mode,
            "model": state.clef.model,
            "decision": decision,
            "raw": raw,
        },
        "results": project(nodes),
    })))
}

async fn cell_health(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cell = find_cell(&state, &id).await?;
    let status = cell.clef_status.read().await.clone();
    let topics = cell.topics().await;
    Ok(Json(serde_json::json!({
        "id": cell.id,
        "status": "running",
        "clef": status,
        "topic_index": topics,
    })))
}

async fn find_cell(state: &AppState, id: &str) -> Result<Arc<Cell>, (StatusCode, String)> {
    state
        .cells
        .read()
        .await
        .get(id)
        .cloned()
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("cell '{id}' not found")))
}

/// Processing-logs bundle: every action recorded inside this cell,
/// newest first.
async fn cell_logs(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let cell = find_cell(&state, &id).await?;
    let logs = cell.logs().await;
    Ok(Json(serde_json::json!({
        "cell": cell.id,
        "bundle": "processing-logs",
        "logs": logs,
    })))
}
