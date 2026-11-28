//! A KB cell: one knowledge base with its local Markdown workspace and
//! SQLite graph database. Cells are the single source of truth; publishing
//! commits the whole graph in a single transaction.

use crate::clef::{ClefClient, ClefMode};
use anyhow::{Context, Result};
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};

pub struct Cell {
    pub id: String,
    pub name: String,
    /// Workspace root: contains `notes/` (.md files) and `graph.db`.
    pub dir: PathBuf,
    /// SQLite graph database connection (nodes, edges, chunks, FTS5, Topic Index).
    pub conn: Mutex<Connection>,
    pub clef: Arc<ClefClient>,
    /// Clef activation status, refreshed at spin-up.
    pub clef_status: RwLock<ClefStatus>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ClefStatus {
    pub active: bool,
    pub mode: Option<ClefMode>,
    pub detail: String,
}

/// A parsed Markdown note with YAML frontmatter.
#[derive(Debug, Clone)]
pub struct Note {
    /// Path stem, e.g. "rust-ownership" for `notes/rust-ownership.md`.
    pub path: String,
    pub title: String,
    /// Topic strings; also the Topic Index keys.
    pub topics: Vec<String>,
    /// Body without frontmatter.
    pub content: String,
    /// `[[wikilink]]` targets extracted from the full text.
    pub links: Vec<String>,
}

impl Cell {
    /// Create a new cell: workspace directory + empty graph database.
    pub fn create(data_dir: &Path, name: &str, clef: Arc<ClefClient>) -> Result<Arc<Cell>> {
        let id = crate::slug(name)?;
        let dir = data_dir.join(&id);
        if dir.exists() {
            anyhow::bail!("cell '{}' already exists", id);
        }
        std::fs::create_dir_all(dir.join("notes"))
            .with_context(|| format!("creating workspace {}", dir.display()))?;

        let conn = Connection::open(dir.join("graph.db"))?;
        init_schema(&conn)?;

        Ok(Arc::new(Cell {
            id,
            name: name.to_string(),
            dir,
            conn: Mutex::new(conn),
            clef,
            clef_status: RwLock::new(ClefStatus {
                active: false,
                mode: None,
                detail: "spinning up".into(),
            }),
        }))
    }

    /// Open an existing cell from disk and rebuild its graph from the notes
    /// workspace (the workspace is the durable source of truth).
    pub fn open(data_dir: &Path, id: &str, clef: Arc<ClefClient>) -> Result<Arc<Cell>> {
        let dir = data_dir.join(id);
        anyhow::ensure!(dir.exists(), "cell '{}' not found", id);
        let conn = Connection::open(dir.join("graph.db"))
            .with_context(|| format!("opening graph.db for '{}'", id))?;
        init_schema(&conn)?;

        Ok(Arc::new(Cell {
            id: id.to_string(),
            name: id.to_string(),
            dir,
            conn: Mutex::new(conn),
            clef,
            clef_status: RwLock::new(ClefStatus {
                active: false,
                mode: None,
                detail: "spinning up".into(),
            }),
        }))
    }

    /// Path of the notes workspace.
    pub fn notes_dir(&self) -> PathBuf {
        self.dir.join("notes")
    }

    /// Write one note into the workspace, then commit the graph atomically
    /// (single transaction) so the KB is live immediately.
    pub async fn put_note(&self, path: &str, content: &str) -> Result<Note> {
        let stem = path.trim().trim_end_matches(".md");
        anyhow::ensure!(!stem.is_empty(), "note path must not be empty");
        let file = self.notes_dir().join(format!("{}.md", stem));
        std::fs::create_dir_all(
            file.parent()
                .ok_or_else(|| anyhow::anyhow!("invalid note path"))?,
        )?;
        std::fs::write(&file, content)
            .with_context(|| format!("writing note {}", file.display()))?;

        let note = parse_note(stem, content)?;
        self.commit_graph().await?;
        Ok(note)
    }

    /// Read every .md file in the workspace and rebuild nodes, edges,
    /// chunks, FTS5 and the Topic Index in one transaction.
    pub async fn commit_graph(&self) -> Result<usize> {
        let notes = self.read_notes()?;
        let n = notes.len();
        let conn = self.conn.lock().await;
        conn.execute_batch("BEGIN")?;
        let result = (|| -> Result<()> {
            // Children first: FTS5 is external-content (no separate delete
            // needed since chunks rows are renumbered), then edges, then nodes.
            conn.execute("DELETE FROM chunks", [])?;
            conn.execute("DELETE FROM edges", [])?;
            conn.execute("DELETE FROM nodes", [])?;
            conn.execute("DELETE FROM topic_index", [])?;

            for note in &notes {
                conn.execute(
                    "INSERT INTO nodes (path, title, content, summary, topics) VALUES (?1, ?2, ?3, ?4, ?5)",
                    rusqlite::params![
                        note.path,
                        note.title,
                        note.content,
                        summarize(&note.content),
                        serde_json::to_string(&note.topics)?
                    ],
                )?;

                // chunks + FTS5
                for (idx, chunk) in chunk_text(&note.content).iter().enumerate() {
                    conn.execute(
                        "INSERT INTO chunks (node_id, idx, text) VALUES ((SELECT id FROM nodes WHERE path = ?1), ?2, ?3)",
                        rusqlite::params![note.path, idx as i64, chunk],
                    )?;
                    conn.execute(
                        "INSERT INTO chunks_fts (rowid, text) VALUES ((SELECT id FROM chunks WHERE node_id = (SELECT id FROM nodes WHERE path = ?1) AND idx = ?2), ?3)",
                        rusqlite::params![note.path, idx as i64, chunk],
                    )?;
                }

                // Topic Index: one row per topic, entry note = the note itself.
                for topic in &note.topics {
                    conn.execute(
                        "INSERT OR REPLACE INTO topic_index (topic, entry_path) VALUES (?1, ?2)",
                        rusqlite::params![topic, note.path],
                    )?;
                }
            }

            // Edges: resolved wikilinks (case-insensitive title match).
            for note in &notes {
                for link in &note.links {
                    conn.execute(
                        "INSERT OR IGNORE INTO edges (src, dst)
                         SELECT src.id, dst.id FROM nodes src, nodes dst
                         WHERE src.path = ?1 AND lower(dst.title) = lower(?2)",
                        rusqlite::params![note.path, link],
                    )?;
                }
            }
            Ok(())
        })();

        match result {
            Ok(()) => {
                conn.execute_batch("COMMIT")?;
                Ok(n)
            }
            Err(e) => {
                let _ = conn.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }

    fn read_notes(&self) -> Result<Vec<Note>> {
        let mut notes = Vec::new();
        let notes_dir = self.notes_dir();
        collect_md_files(&notes_dir, &notes_dir, &mut notes)?;
        Ok(notes)
    }

    /// List topics currently in the Topic Index.
    pub async fn topics(&self) -> Vec<String> {
        let conn = self.conn.lock().await;
        let mut stmt = match conn.prepare("SELECT topic FROM topic_index ORDER BY topic") {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        stmt.query_map([], |r| r.get::<_, String>(0))
            .ok()
            .map(|rows| rows.filter_map(|r| r.ok()).collect())
            .unwrap_or_default()
    }

    /// Bounded graph traversal from the entry notes returned by CLEF.
    /// `entry_notes` are Topic Index keys; unresolved entries are ignored.
    pub async fn traverse(
        &self,
        entry_notes: &[String],
        depth: u32,
        max_nodes: u32,
    ) -> Result<Vec<QueryNode>> {
        let conn = self.conn.lock().await;
        conn.execute_batch("BEGIN")?;
        let _ = conn.execute("DELETE FROM temp.entry_nodes", []);
        let _ = conn.execute("CREATE TEMP TABLE IF NOT EXISTS entry_nodes (path TEXT)", []);

        for entry in entry_notes {
            // Accept topic strings and note paths/titles alike.
            let _ = conn.execute(
                "INSERT OR IGNORE INTO entry_nodes (path)
                 SELECT entry_path FROM topic_index WHERE topic = ?1
                 UNION SELECT ?2 FROM nodes WHERE path = ?2 OR lower(title) = lower(?2)",
                rusqlite::params![entry, entry],
            );
        }

        let sql = "
            WITH RECURSIVE walk(node_id, hop) AS (
                SELECT n.id, 0 FROM nodes n
                WHERE n.path IN (SELECT path FROM entry_nodes)
                UNION
                SELECT e.dst, w.hop + 1 FROM walk w
                JOIN edges e ON e.src = w.node_id
                WHERE w.hop < ?1
            )
            SELECT n.path, n.title, n.content, n.summary, MIN(w.hop) AS hop
            FROM walk w JOIN nodes n ON n.id = w.node_id
            GROUP BY n.id
            ORDER BY hop, n.title
            LIMIT ?2";
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map(
            rusqlite::params![depth as i64, max_nodes as i64],
            |r| {
                Ok(QueryNode {
                    path: r.get(0)?,
                    title: r.get(1)?,
                    content: r.get(2)?,
                    summary: r.get(3)?,
                    hop: r.get::<_, i64>(4)? as u32,
                })
            },
        )?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        conn.execute_batch("ROLLBACK")?; // discard temp table changes
        Ok(out)
    }

    /// Spin up the cell: rebuild the graph and activate the local CLEF
    /// classifier via LM Studio.
    pub async fn spin_up(&self) {
        // Rebuild graph from the durable notes workspace.
        if let Err(e) = self.commit_graph().await {
            *self.clef_status.write().await = ClefStatus {
                active: false,
                mode: None,
                detail: format!("graph rebuild failed: {e}"),
            };
            return;
        }

        // Activate CLEF.
        let detail = match self.clef.check_model().await {
            Ok(true) => match self.clef.warm_up().await {
                Ok(()) => {
                    ClefStatus {
                        active: true,
                        mode: Some(ClefMode::LmStudio),
                        detail: format!("CLEF active via LM Studio ({})", self.clef.model),
                    }
                }
                Err(e) => ClefStatus {
                    active: false,
                    mode: None,
                    detail: format!("CLEF warm-up failed: {e}"),
                },
            },
            Ok(false) => ClefStatus {
                active: false,
                mode: None,
                detail: format!("CLEF model '{}' not loaded in LM Studio", self.clef.model),
            },
            Err(e) => ClefStatus {
                active: false,
                mode: None,
                detail: format!("LM Studio unreachable: {e}"),
            },
        };
        *self.clef_status.write().await = detail;
    }
}

#[derive(Debug, serde::Serialize)]
pub struct QueryNode {
    pub path: String,
    pub title: String,
    pub content: String,
    pub summary: String,
    pub hop: u32,
}

/// Query result projection: full markdown for primary nodes, summaries for deeper hops.
pub fn project(nodes: Vec<QueryNode>) -> Vec<serde_json::Value> {
    nodes
        .into_iter()
        .map(|n| {
            if n.hop == 0 {
                serde_json::json!({ "path": n.path, "title": n.title, "hop": n.hop, "content": n.content })
            } else {
                serde_json::json!({ "path": n.path, "title": n.title, "hop": n.hop, "summary": n.summary })
            }
        })
        .collect()
}

fn init_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS nodes (
            id INTEGER PRIMARY KEY,
            path TEXT NOT NULL UNIQUE,
            title TEXT NOT NULL,
            content TEXT NOT NULL,
            summary TEXT NOT NULL,
            topics TEXT NOT NULL DEFAULT '[]'
        );
        CREATE TABLE IF NOT EXISTS edges (
            src INTEGER NOT NULL REFERENCES nodes(id),
            dst INTEGER NOT NULL REFERENCES nodes(id),
            UNIQUE(src, dst)
        );
        CREATE TABLE IF NOT EXISTS chunks (
            id INTEGER PRIMARY KEY,
            node_id INTEGER NOT NULL REFERENCES nodes(id),
            idx INTEGER NOT NULL,
            text TEXT NOT NULL
        );
        CREATE VIRTUAL TABLE IF NOT EXISTS chunks_fts USING fts5(text, content='chunks', content_rowid='id');
        CREATE TABLE IF NOT EXISTS topic_index (
            topic TEXT PRIMARY KEY,
            entry_path TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS edges_src ON edges(src);
        CREATE INDEX IF NOT EXISTS edges_dst ON edges(dst);",
    )?;
    Ok(())
}

/// Parse a Markdown note: optional YAML frontmatter with `title` and
/// `topics`, plus `[[wikilinks]]` anywhere in the text.
pub fn parse_note(path: &str, raw: &str) -> Result<Note> {
    let mut title = path.to_string();
    let mut topics = Vec::new();
    let mut content = raw.to_string();

    let trimmed = raw.trim_start();
    if let Some(rest) = trimmed.strip_prefix("---") {
        if let Some(end) = rest.find("\n---") {
            let fm = &rest[..end];
            content = rest[end + 4..].trim_start().to_string();
            for line in fm.lines() {
                let line = line.trim();
                if let Some(v) = line.strip_prefix("title:") {
                    title = v.trim().trim_matches('"').trim_matches('\'').to_string();
                } else if let Some(v) = line.strip_prefix("topics:") {
                    let v = v.trim();
                    let list = v
                        .trim_start_matches('[')
                        .trim_end_matches(']');
                    topics = list
                        .split(',')
                        .map(|t| t.trim().trim_matches('"').trim_matches('\'').to_string())
                        .filter(|t| !t.is_empty())
                        .collect();
                }
            }
        }
    }

    let links = extract_wikilinks(raw);
    Ok(Note {
        path: path.to_string(),
        title,
        topics,
        content,
        links,
    })
}

fn extract_wikilinks(text: &str) -> Vec<String> {
    let mut links = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("[[") {
        rest = &rest[i + 2..];
        if let Some(j) = rest.find("]]") {
            let inner = &rest[..j];
            // Support [[Title|alias]] — link target is before the pipe.
            let target = inner.split('|').next().unwrap_or("").trim().to_string();
            if !target.is_empty() {
                links.push(target);
            }
            rest = &rest[j + 2..];
        } else {
            break;
        }
    }
    links
}

fn summarize(content: &str) -> String {
    let flat: String = content.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut end = 200;
    while !flat.is_char_boundary(end) {
        end -= 1;
    }
    if flat.len() <= 200 {
        flat
    } else {
        format!("{}…", &flat[..end])
    }
}

fn chunk_text(content: &str) -> Vec<String> {
    const CHUNK: usize = 500;
    let words: Vec<&str> = content.split_whitespace().collect();
    let mut chunks = Vec::new();
    let mut cur = String::new();
    for w in words {
        if cur.len() + w.len() + 1 > CHUNK && !cur.is_empty() {
            chunks.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(w);
    }
    if !cur.is_empty() {
        chunks.push(cur);
    }
    chunks
}

fn collect_md_files(root: &Path, dir: &Path, out: &mut Vec<Note>) -> Result<()> {
    let entries = std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))?;
    for entry in entries {
        let entry = entry?;
        let p = entry.path();
        if p.is_dir() {
            collect_md_files(root, &p, out)?;
        } else if p.extension().is_some_and(|e| e == "md") {
            let rel = p
                .strip_prefix(root)?
                .with_extension("")
                .to_string_lossy()
                .replace('\\', "/");
            let raw = std::fs::read_to_string(&p)?;
            out.push(parse_note(&rel, &raw)?);
        }
    }
    Ok(())
}
