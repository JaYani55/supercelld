//! CLEF — the classifier/decision model client.
//!
//! CLEF is a single small decision model (Cloudflare clef-flash) served
//! locally through LM Studio. Decision models are exposed at
//! `POST /v1/decisions` (NOT /v1/chat/completions) with this contract:
//!
//! ```json
//! {
//!   "model": "cloudflare_clef-flash",
//!   "input": [{"role": "user", "content": "..."}],
//!   "questions": [{"type": "choice", "instructions": "...",
//!                  "choices": [{"value": "a"}, {"value": "b"}]}]
//! }
//! ```
//!
//! The reply carries a probability distribution over choices, which is what
//! drives adaptive retrieval: high confidence = narrow lookup (depth 0),
//! low confidence = broad question (depth up to 3, multiple entry notes).

use anyhow::{anyhow, Context, Result};
use serde::Deserialize;
use serde_json::json;

pub const DEFAULT_CLEF_URL: &str = "http://127.0.0.1:1234";
pub const DEFAULT_CLEF_MODEL: &str = "cloudflare_clef-flash";

/// Adaptive retrieval decision produced by CLEF (or the heuristic fallback).
#[derive(Debug, Clone, serde::Serialize)]
pub struct ClefDecision {
    /// Topic strings (matching the Topic Index) to start traversal from.
    pub entry_notes: Vec<String>,
    /// Graph traversal depth: 0 = narrow lookup, 1–3 = progressively broader.
    pub depth: u32,
    /// Hard cap on returned nodes.
    pub max_nodes: u32,
}

/// How the last decision was produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClefMode {
    /// Decided by the local LM Studio model.
    LmStudio,
    /// LM Studio unreachable/malformed; keyword heuristic used.
    Fallback,
}

pub struct ClefClient {
    http: reqwest::Client,
    pub base_url: String,
    pub model: String,
}

#[derive(Deserialize)]
struct DecisionResponse {
    answers: Vec<Answer>,
}

#[derive(Deserialize)]
struct Answer {
    choice: Option<String>,
    #[serde(default)]
    probabilities: Vec<Probability>,
    confidence: Option<f64>,
}

#[derive(Deserialize)]
struct Probability {
    value: String,
    probability: f64,
}

#[derive(Deserialize)]
struct ModelsResponse {
    data: Vec<ModelsEntry>,
}

#[derive(Deserialize)]
struct ModelsEntry {
    id: String,
}

/// Ordered topic candidates with the probability CLEF assigned each.
pub struct RankedTopics {
    pub chosen: String,
    pub ranked: Vec<(String, f64)>,
    pub confidence: f64,
}

impl ClefClient {
    pub fn new(base_url: &str, model: &str) -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(120))
                .build()
                .expect("reqwest client"),
            base_url: base_url.trim_end_matches('/').to_string(),
            model: model.to_string(),
        }
    }

    /// Check that LM Studio is reachable and the CLEF model is in the catalog.
    pub async fn check_model(&self) -> Result<bool> {
        let url = format!("{}/v1/models", self.base_url);
        let resp: ModelsResponse = self
            .http
            .get(&url)
            .send()
            .await
            .context("CLEF: cannot reach LM Studio")?
            .error_for_status()
            .context("CLEF: LM Studio returned an error for /v1/models")?
            .json()
            .await
            .context("CLEF: malformed /v1/models response")?;
        Ok(resp.data.iter().any(|m| m.id.starts_with(&self.model)))
    }

    /// Activate (warm up) CLEF: send a minimal decision probe so LM Studio
    /// loads the model into memory.
    pub async fn warm_up(&self) -> Result<()> {
        let url = format!("{}/v1/decisions", self.base_url);
        let body = json!({
            "model": self.model,
            "input": [{"role": "user", "content": "warm up"}],
            "questions": [{
                "type": "choice",
                "instructions": "Reply with READY.",
                "choices": [{"value": "READY"}, {"value": "NOT_READY"}]
            }]
        });
        self.http
            .post(&url)
            .json(&body)
            .send()
            .await
            .context("CLEF: warm-up request failed")?
            .error_for_status()
            .context("CLEF: warm-up request returned an error")?;
        Ok(())
    }

    /// Ask CLEF to plan retrieval for a question against a Topic Index.
    /// Returns the ranked topic probabilities plus the raw model output.
    pub async fn classify(
        &self,
        question: &str,
        topics: &[String],
    ) -> Result<(RankedTopics, String)> {
        anyhow::ensure!(!topics.is_empty(), "CLEF: Topic Index is empty");

        let url = format!("{}/v1/decisions", self.base_url);
        let body = json!({
            "model": self.model,
            // NOTE: the /v1/decisions input only accepts chat messages, and
            // `system` role is rejected — put context in the user message.
            "input": [
                {"role": "user", "content": format!(
                    "Adaptive retrieval planner question. Topic Index: {}.\n\nQUESTION: {}",
                    topics.join(", "),
                    question
                )}
            ],
            "questions": [{
                "type": "choice",
                "instructions": "Pick the topic from the Topic Index that best answers the question. If none clearly fits, pick the closest one.",
                "choices": topics.iter().map(|t| json!({"value": t})).collect::<Vec<_>>()
            }]
        });

        let resp: DecisionResponse = self
            .http
            .post(&url)
            .json(&body)
            .send()
            .await
            .context("CLEF: classify request failed")?
            .error_for_status()
            .context("CLEF: classify request returned an error")?
            .json()
            .await
            .context("CLEF: malformed classify response")?;

        let answer = resp
            .answers
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("CLEF: empty answers"))?;
        let chosen = answer
            .choice
            .ok_or_else(|| anyhow!("CLEF: no choice made"))?;
        let confidence = answer.confidence.unwrap_or(0.0);

        let mut ranked: Vec<(String, f64)> = answer
            .probabilities
            .into_iter()
            .map(|p| (p.value, p.probability))
            .collect();
        if ranked.is_empty() {
            ranked.push((chosen.clone(), 1.0));
        } else {
            ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        }

        Ok((
            RankedTopics {
                chosen: chosen.clone(),
                ranked,
                confidence,
            },
            format!("chosen={chosen} confidence={confidence}"),
        ))
    }
}

/// Map CLEF's confidence distribution to an adaptive retrieval decision:
/// narrow confident lookups stay shallow with few entry notes; uncertain
/// broad questions fan out across the top topics and traverse deeper.
pub fn decide(ranked: &RankedTopics) -> ClefDecision {
    let confidence = ranked.confidence.clamp(0.0, 1.0);
    let (k, depth, max_nodes) = if confidence >= 0.85 {
        (1, 0, 5)
    } else if confidence >= 0.6 {
        (2, 1, 8)
    } else if confidence >= 0.4 {
        (2, 2, 12)
    } else {
        (3, 3, 16)
    };
    let entry_notes: Vec<String> = ranked
        .ranked
        .iter()
        .take(k)
        .map(|(t, _)| t.clone())
        .collect();
    ClefDecision {
        entry_notes,
        depth,
        max_nodes,
    }
}

/// Keyword-heuristic fallback used when LM Studio is unreachable or the
/// model replies with garbage. Matches question words against topics.
pub fn fallback_decision(question: &str, topics: &[String]) -> ClefDecision {
    let q = question.to_lowercase();
    let matched: Vec<String> = topics
        .iter()
        .filter(|t| q.contains(t.to_lowercase().as_str()))
        .cloned()
        .collect();

    let empty = matched.is_empty();
    let depth = match matched.len() {
        0 => 3, // broad question: traverse deep
        1 => 1,
        _ => 2,
    };
    let entry_notes = if empty {
        topics.iter().take(3).cloned().collect()
    } else {
        matched
    };

    ClefDecision {
        entry_notes,
        depth,
        max_nodes: if empty { 12 } else { 8 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confident_lookup_is_narrow() {
        let ranked = RankedTopics {
            chosen: "rust".into(),
            ranked: vec![("rust".into(), 0.98), ("kv".into(), 0.02)],
            confidence: 0.96,
        };
        let d = decide(&ranked);
        assert_eq!(d.entry_notes, vec!["rust"]);
        assert_eq!(d.depth, 0);
        assert_eq!(d.max_nodes, 5);
    }

    #[test]
    fn uncertain_question_fans_out() {
        let ranked = RankedTopics {
            chosen: "kv".into(),
            ranked: vec![("kv".into(), 0.3), ("queues".into(), 0.25), ("rust".into(), 0.2)],
            confidence: 0.2,
        };
        let d = decide(&ranked);
        assert_eq!(d.entry_notes.len(), 3);
        assert_eq!(d.depth, 3);
        assert_eq!(d.max_nodes, 16);
    }

    #[test]
    fn fallback_matches_topics() {
        let d = fallback_decision("explain rust ownership", &["rust".into(), "kv".into()]);
        assert_eq!(d.entry_notes, vec!["rust"]);
        assert_eq!(d.depth, 1);
    }
}
