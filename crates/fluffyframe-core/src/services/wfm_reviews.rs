//! Reviews on warframe.market profiles (v1: `/profile/{name}/reviews`,
//! `/profile/{name}/review`). The site keeps one review per author and
//! profile: a profile's reviews, read signed in, include the user's own.

use reqwest::Method;
use serde_json::{Value, json};

use super::wfm_client::{self, Api, StatusError};

/// `review_type` of a positive review (-1 is a report).
const POSITIVE: i64 = 1;

/// What [`review_positive`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Sent,
    /// The user had reviewed (or reported) this profile already: nothing sent.
    AlreadyReviewed,
    /// warframe.market has no profile by this name (404): nothing sent.
    NoProfile,
}

/// Leaves a positive review with `text` on `ingame_name`'s profile, unless
/// the signed-in user already left one there or there is no such profile.
pub fn review_positive(ingame_name: &str, text: &str) -> crate::Result<Outcome> {
    let reviews = match wfm_client::request(Api::V1, Method::GET, &format!("/profile/{ingame_name}/reviews"), None, true) {
        Err(e) if is_not_found(&e) => return Ok(Outcome::NoProfile),
        result => result?,
    };
    if has_own_review(&reviews) {
        return Ok(Outcome::AlreadyReviewed);
    }
    let body = json!({ "text": text, "review_type": POSITIVE });
    wfm_client::request(Api::V1, Method::POST, &format!("/profile/{ingame_name}/review"), Some(&body), true)?;
    Ok(Outcome::Sent)
}

fn is_not_found(e: &anyhow::Error) -> bool {
    e.downcast_ref::<StatusError>().is_some_and(|e| e.status == reqwest::StatusCode::NOT_FOUND)
}

/// Whether a reviews listing holds the signed-in user's own review.
fn has_own_review(reviews: &Value) -> bool {
    reviews.pointer("/payload/own_review").is_some_and(|r| !r.is_null())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_own_review() {
        let listing = |own: Value| json!({ "payload": { "reviews": [], "total_review_count": 0, "own_review": own } });
        assert!(!has_own_review(&listing(Value::Null)));
        assert!(has_own_review(&listing(json!({ "id": "a", "review_type": 1, "text": "gj", "hidden": false }))));
        assert!(!has_own_review(&json!({ "payload": { "reviews": [] } })));
    }

    #[test]
    fn tells_a_missing_profile() {
        let status = |status| anyhow::Error::from(StatusError { status, path: "/profile/x/reviews".into(), body: String::new() });
        assert!(is_not_found(&status(reqwest::StatusCode::NOT_FOUND)));
        assert!(!is_not_found(&status(reqwest::StatusCode::INTERNAL_SERVER_ERROR)));
        assert!(!is_not_found(&anyhow::anyhow!("timed out")));
    }
}
