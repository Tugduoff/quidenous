use crate::common::{self, call_from_app, room_id};

use axum::{Router, http::StatusCode};
use quidenous_server::{
    AppState,
    accounts::{auth::user_for_token, issue_token},
    rooms::flow,
};
use serde_json::{Value, json};

const BEFORE_SAID: &str = "0.41.0";
const WITH_SAID: &str = "0.42.0";
const SAID: &str = "Le pire cadeau qu'on t'ait fait ?";

type Player = (String, i64);

async fn opens(app: &Router, token: &str, version: Option<&str>) {
    let (s, b) = call_from_app(app, "GET", "/group", Some(token), version, None).await;
    assert_eq!(s, StatusCode::OK, "{b}");
}

async fn queue_said(app: &Router, token: &str) {
    let body = json!({ "text": SAID, "kind": "said" });
    let (s, q) = call_from_app(app, "POST", "/questions", Some(token), None, Some(body)).await;
    assert_eq!(s, StatusCode::OK, "{q}");
}

async fn room_with_said_next(app: &Router) -> [Player; 3] {
    let players = [
        common::join(app, "Ana").await,
        common::join(app, "Bob").await,
        common::join(app, "Cyd").await,
    ];
    queue_said(app, &players[0].0).await;
    players
}

async fn everyone_votes(app: &Router, players: &[Player]) {
    for (token, _) in players {
        let body = json!({ "target_id": players[0].1 });
        let (s, b) = call_from_app(
            app,
            "POST",
            "/round/current/vote",
            Some(token),
            None,
            Some(body),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "{b}");
    }
}

async fn open_kind(app: &Router, token: &str) -> Value {
    let (s, round) = call_from_app(app, "GET", "/round/current", Some(token), None, None).await;
    assert_eq!(s, StatusCode::OK, "{round}");
    round["kind"].clone()
}

async fn empty_the_deck(state: &AppState) {
    sqlx::query(
        "DELETE FROM questions WHERE group_id IS NULL AND id NOT IN (SELECT question_id FROM rounds)",
    )
    .execute(&state.db)
    .await
    .unwrap();
}

#[tokio::test]
async fn a_said_question_waits_while_someone_is_on_an_older_app() {
    let (app, _) = common::setup().await;
    let players = room_with_said_next(&app).await;
    opens(&app, &players[0].0, Some(WITH_SAID)).await;
    opens(&app, &players[1].0, Some(BEFORE_SAID)).await;
    everyone_votes(&app, &players).await;
    assert_eq!(open_kind(&app, &players[0].0).await, "pick");

    opens(&app, &players[1].0, Some(WITH_SAID)).await;
    everyone_votes(&app, &players).await;
    assert_eq!(open_kind(&app, &players[0].0).await, "said");
}

#[tokio::test]
async fn an_unknown_version_does_not_hold_a_said_question_back() {
    let (app, _) = common::setup().await;
    let players = room_with_said_next(&app).await;
    opens(&app, &players[0].0, None).await;
    opens(&app, &players[1].0, Some("dev")).await;
    everyone_votes(&app, &players).await;
    assert_eq!(open_kind(&app, &players[0].0).await, "said");
}

#[tokio::test]
async fn a_request_without_a_version_keeps_the_known_one() {
    let (app, _) = common::setup().await;
    let players = room_with_said_next(&app).await;
    opens(&app, &players[1].0, Some(BEFORE_SAID)).await;
    opens(&app, &players[1].0, None).await;
    everyone_votes(&app, &players).await;
    assert_eq!(open_kind(&app, &players[0].0).await, "pick");
}

#[tokio::test]
async fn an_older_app_left_unused_does_not_count() {
    let (app, state) = common::setup().await;
    let players = room_with_said_next(&app).await;
    opens(&app, &players[1].0, Some(BEFORE_SAID)).await;
    sqlx::query(
        "UPDATE user_tokens SET last_used_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-15 days') \
         WHERE app_version IS NOT NULL",
    )
    .execute(&state.db)
    .await
    .unwrap();
    everyone_votes(&app, &players).await;
    assert_eq!(open_kind(&app, &players[0].0).await, "said");
}

async fn signs_in_again(state: &AppState, token: &str) -> String {
    let user = user_for_token(state, token).await.unwrap();
    issue_token(&state.db, user, None).await.unwrap()
}

#[tokio::test]
async fn only_the_app_someone_used_last_counts() {
    let (app, state) = common::setup().await;
    let players = room_with_said_next(&app).await;
    let bob = &players[1].0;
    opens(&app, bob, Some(BEFORE_SAID)).await;
    let reinstalled = signs_in_again(&state, bob).await;
    opens(&app, &reinstalled, Some(WITH_SAID)).await;
    everyone_votes(
        &app,
        &[
            players[0].clone(),
            (reinstalled, players[1].1),
            players[2].clone(),
        ],
    )
    .await;
    assert_eq!(open_kind(&app, &players[0].0).await, "said");
}

#[tokio::test]
async fn an_older_app_that_left_the_room_does_not_count() {
    let (app, _) = common::setup().await;
    let players = room_with_said_next(&app).await;
    let (dan, _) = common::join(&app, "Dan").await;
    opens(&app, &dan, Some(BEFORE_SAID)).await;
    let room = room_id(&app, &dan).await;
    let leave = format!("/rooms/{room}/leave");
    let (s, b) = call_from_app(&app, "POST", &leave, Some(&dan), None, None).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    everyone_votes(&app, &players).await;
    assert_eq!(open_kind(&app, &players[0].0).await, "said");
}

#[tokio::test]
async fn a_room_with_only_said_questions_left_restarts_once_everyone_updated() {
    let (app, state) = common::setup().await;
    let players = room_with_said_next(&app).await;
    empty_the_deck(&state).await;
    opens(&app, &players[1].0, Some(BEFORE_SAID)).await;
    everyone_votes(&app, &players).await;
    assert_eq!(open_kind(&app, &players[0].0).await, Value::Null);
    assert_eq!(flow::reopen_said(&state).await.unwrap(), 0);

    opens(&app, &players[1].0, Some(WITH_SAID)).await;
    assert_eq!(flow::reopen_said(&state).await.unwrap(), 1);
    assert_eq!(open_kind(&app, &players[0].0).await, "said");
    assert_eq!(flow::reopen_said(&state).await.unwrap(), 0);
}

#[tokio::test]
async fn joining_from_an_older_app_counts_from_the_first_request() {
    let (app, state) = common::setup().await;
    let players = [
        common::join(&app, "Ana").await,
        common::join(&app, "Bob").await,
    ];
    queue_said(&app, &players[0].0).await;
    empty_the_deck(&state).await;
    everyone_votes(&app, &players).await;
    let body = json!({ "code": "code-1", "name": "Cyd" });
    let (s, b) = call_from_app(&app, "POST", "/join", None, Some(BEFORE_SAID), Some(body)).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(open_kind(&app, &players[0].0).await, Value::Null);
}

async fn party_first_kind(guest_version: Option<&str>) -> Value {
    let (app, state) = common::setup().await;
    let (host, _) = common::join(&app, "Hôte").await;
    let room = room_id(&app, &host).await;
    let (s, party) = call_from_app(
        &app,
        "POST",
        "/parties",
        Some(&host),
        Some(WITH_SAID),
        Some(json!({})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{party}");
    let id = party["id"].as_i64().unwrap();
    assert_ne!(id, room);
    for (name, version) in [("Léa", Some(WITH_SAID)), ("Max", guest_version)] {
        let body = json!({ "code": party["code"], "name": name, "color": "#5BC8FF" });
        let (s, b) = call_from_app(&app, "POST", "/parties/join", None, version, Some(body)).await;
        assert_eq!(s, StatusCode::OK, "{b}");
    }
    sqlx::query("INSERT INTO questions (group_id, text, kind) VALUES (?, ?, 'said')")
        .bind(id)
        .bind(SAID)
        .execute(&state.db)
        .await
        .unwrap();
    let start = format!("/parties/{id}/start");
    let (s, b) = call_from_app(&app, "POST", &start, Some(&host), Some(WITH_SAID), None).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    b["round"]["kind"].clone()
}

#[tokio::test]
async fn a_party_guest_on_an_older_app_keeps_said_questions_out() {
    assert_eq!(party_first_kind(Some(BEFORE_SAID)).await, "pick");
    assert_eq!(party_first_kind(Some(WITH_SAID)).await, "said");
    assert_eq!(party_first_kind(None).await, "said");
}
