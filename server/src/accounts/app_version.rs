use axum::http::HeaderMap;

use super::auth::hash_token;
use crate::{AppState, platform::config::parse_version};

const PART_MAX: u64 = 999;

pub(crate) const fn sortable((major, minor, patch): (u64, u64, u64)) -> i64 {
    let mut parts = [major, minor, patch];
    let mut i = 0;
    while i < parts.len() {
        if parts[i] > PART_MAX {
            parts[i] = PART_MAX;
        }
        i += 1;
    }
    (parts[0] * 1_000_000 + parts[1] * 1_000 + parts[2]) as i64
}

pub(crate) fn sent(headers: &HeaderMap) -> Option<(u64, u64, u64)> {
    headers
        .get("x-app-version")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_version)
}

pub(crate) fn sent_sortable(headers: &HeaderMap) -> Option<i64> {
    sent(headers).map(sortable)
}

pub(crate) async fn remember(state: &AppState, token: &str, headers: &HeaderMap) {
    let Some(version) = sent_sortable(headers) else {
        return;
    };
    let hash = hash_token(token);
    if !is_news(state, &hash, version) {
        return;
    }
    if let Err(e) = sqlx::query("UPDATE user_tokens SET app_version = ? WHERE token_hash = ?")
        .bind(version)
        .bind(hash)
        .execute(&state.db)
        .await
    {
        tracing::debug!(error = %e, "app version not recorded");
    }
}

fn is_news(state: &AppState, hash: &str, version: i64) -> bool {
    let mut seen = state
        .auth
        .app_versions
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if seen.len() > 10_000 {
        seen.clear();
    }
    seen.insert(hash.to_owned(), version) != Some(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_sort_like_releases() {
        let ordered = [
            (0, 9, 1),
            (0, 41, 0),
            (0, 41, 12),
            (0, 42, 0),
            (0, u64::MAX, 0),
            (1, 0, 0),
        ];
        assert!(ordered.map(sortable).is_sorted_by(|a, b| a < b));
    }
}
