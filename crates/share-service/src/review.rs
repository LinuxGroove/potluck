//! Automated first-pass reviews of creations in the review queue, by Lumo
//! over an OpenAI-compatible chat endpoint with a stored token. A version
//! waits for its review before a moderator may decide anything, and the
//! review suggests a verdict and an age rating; the moderator still decides.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::db;
use crate::market::App;
use crate::sql::{params, OptionalExtension};

/// The endpoint's answer, so far as we need it.
#[derive(Deserialize)]
struct ChatAnswer {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatMessage,
}

#[derive(Deserialize)]
struct ChatMessage {
    content: String,
}

/// A review stored for a version.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Review {
    /// 'approve', 'reject' or 'feedback'
    pub verdict: String,
    /// 'all_ages' or 'thirteen_up'
    pub rating: String,
    /// What it found, for the moderator and as feedback to the publisher.
    pub notes: String,
}

/// Why a version is in the queue, phrased for the model.
fn why_text(why: &str) -> &'static str {
    match why {
        "new_maker" => "a new maker's first share to Everyone",
        "update" => "a new version from a maker who isn't trusted yet",
        "reports" => "players reported it",
        "checks" => "the automatic checks warned about it",
        _ => "it waits for a person to look at it",
    }
}

fn known_verdict(v: &str) -> bool {
    v == "approve" || v == "reject" || v == "feedback"
}

fn known_rating(v: &str) -> bool {
    v == "all_ages" || v == "thirteen_up"
}

/// Reaches Lumo: an OpenAI-compatible chat completions endpoint and a token.
pub struct Lumo {
    http: reqwest::Client,
    url: String,
    token: String,
    model: String,
}

impl Lumo {
    pub fn from_app(app: &App) -> Option<Lumo> {
        let url = app.cfg.review.url.clone();
        let token = app.cfg.review.token.clone();
        if url.is_empty() || token.is_empty() {
            return None;
        }
        Some(Lumo { http: app.http.clone(), url, token, model: app.cfg.review.model.clone() })
    }

    /// Asks the model for a review of the version's code.
    pub async fn review(&self, code: &str, name: &str, kind: &str, why: &str, files: &[(String, String)]) -> Result<Review, String> {
        let mut prompt = String::new();
        let _ = writeln!(prompt, "You are a first-pass reviewer for Potluck, a family-friendly block game with a creation market. Review the creation below (code {code}, name {name:?}, kind {kind}) before a human moderator decides on it. It is in the queue because this is {why}.");
        let _ = writeln!(prompt, "Look for: security problems (anything its Luau code does beyond what the @potluck API allows, network tricks, tampering with save data, social-engineering strings aimed at players), profanity or sexual content, harassment or hate, scams and phishing (fake buttons, free-currency promises), and anything unsuitable for young players. Ordinary game code and playful mischief are fine.");
        let _ = writeln!(prompt, "Answer with JSON only: {{\"verdict\": \"approve\"|\"reject\"|\"feedback\", \"rating\": \"all_ages\"|\"thirteen_up\", \"notes\": \"...\"}}. \"approve\" means nothing wrong; \"feedback\" means problems the maker could fix (tell them what); \"reject\" means it must not be listed (say why). \"all_ages\" means suitable for the youngest players, \"thirteen_up\" means fine but not for them. Notes should be short and plain.");
        for (path, text) in files.iter().take(64) {
            let _ = writeln!(prompt, "\n----- {path} -----");
            // Keep the whole request inside reason: roughly 60k characters of code.
            if text.len() > 20_000 {
                let mut end = 20_000;
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                let _ = writeln!(prompt, "{}\n...(cut)", &text[..end]);
            } else {
                prompt.push_str(text);
            }
        }
        let answer = self
            .http
            .post(&self.url)
            .bearer_auth(&self.token)
            .json(&serde_json::json!({
                "messages": [{"role": "user", "content": prompt}],
                "temperature": 0,
                "model": self.model,
            }))
            .send()
            .await
            .map_err(|e| format!("couldn't reach Lumo ({e})"))?;
        let status = answer.status();
        let body = answer.text().await.map_err(|e| format!("reading Lumo's answer ({e})"))?;
        if !status.is_success() {
            return Err(format!("Lumo answered {}: {}", status.as_u16(), body.chars().take(200).collect::<String>()));
        }
        let parsed: ChatAnswer = serde_json::from_str(&body).map_err(|e| format!("Lumo's answer wasn't chat completions: {e}"))?;
        let content = parsed.choices.first().map(|c| c.message.content.clone()).unwrap_or_default();
        review_from(&content).ok_or_else(|| format!("Lumo's answer had no review in it: {}", content.chars().take(200).collect::<String>()))
    }
}

/// Pulls the review out of the model's text, JSON alone or in a fence.
fn review_from(content: &str) -> Option<Review> {
    let trimmed = content.trim();
    let json = if trimmed.starts_with('{') {
        trimmed.to_string()
    } else {
        let start = trimmed.find("{\"verdict\"")?;
        let end = trimmed[start..].find('}')? + start;
        trimmed[start..=end].to_string()
    };
    let r: Review = serde_json::from_str(&json).ok()?;
    if !known_verdict(&r.verdict) || !known_rating(&r.rating) {
        return None;
    }
    Some(r)
}

/// Reviews every queued version that has no review yet. Failed reviews are
/// logged and tried again the next tick; they never decide anything.
pub async fn one(app: std::sync::Arc<App>) {
    let Some(lumo) = Lumo::from_app(&app) else {
        return;
    };
    // The oldest thing waiting, that no review covers.
    let job = {
        let db = app.db();
        db.query_row(
            "SELECT id, creation, version, why FROM queue WHERE open = 1 AND NOT EXISTS (SELECT 1 FROM ai_reviews a WHERE a.creation = queue.creation AND a.version = queue.version) ORDER BY created LIMIT 1",
            [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?)),
        )
        .optional()
        .ok()
        .flatten()
    };
    let Some((_id, cid, n, why)) = job else { return };
    let (code, name, kind) = match db::creation(&app.db(), cid) {
        Ok(Some(c)) => (c.code, c.name, c.kind),
        _ => return,
    };
    let files: Vec<(String, String)> = match app.version_files_of(cid, n).await {
        Ok(f) => f.into_iter().collect(),
        Err(e) => {
            eprintln!("potluck-share: the AI review of {code} v{n}: {}", e.message);
            return;
        }
    };
    match lumo.review(&code, &name, &kind, why_text(&why), &files).await {
        Ok(review) => {
            let db = app.db();
            let json = serde_json::to_string(&review).unwrap_or_default();
            let note = format!("{}: {}", if review.verdict == "approve" { "nothing wrong" } else { review.verdict.as_str() }, review.notes);
            if let Err(e) = db.execute(
                "INSERT INTO ai_reviews (creation, version, review, created) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (creation, version) DO UPDATE SET review = ?3, created = ?4",
                params![cid, n, json, db::now()],
            ) {
                eprintln!("potluck-share: the AI review of {code} v{n}: {e}");
            }
            let _ = db.execute("INSERT INTO log (at, actor, action, target, note) VALUES (?1, 'lumo', 'ai_review', ?2, ?3)", params![db::now(), code, note]);
        }
        Err(e) => eprintln!("potluck-share: the AI review of {code} v{n}: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_review_from_the_models_text() {
        let r = review_from("{\"verdict\": \"approve\", \"rating\": \"all_ages\", \"notes\": \"fine\"}").unwrap();
        assert_eq!((r.verdict.as_str(), r.rating.as_str()), ("approve", "all_ages"));
        let fenced = "Here is my review:\n```json\n{\"verdict\": \"feedback\", \"rating\": \"thirteen_up\", \"notes\": \"rename x\"}\n```";
        let r = review_from(fenced).unwrap();
        assert_eq!((r.verdict.as_str(), r.rating.as_str()), ("feedback", "thirteen_up"));
        assert!(review_from("{\"verdict\": \"maybe\"}").is_none());
        assert!(review_from("no json here").is_none());
    }
}
