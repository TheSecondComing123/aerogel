// Asks the site a link belongs to for a way in: its server's address and a token for it.
use reqwest::Client;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub struct Pass {
    pub url: String,
    pub token: String,
}

/// `again` is the last token we had for this call, which says we were in it. `secret` says we
/// started it.
pub async fn ask(
    web: &Client,
    site: &str,
    room: &str,
    name: &str,
    again: Option<String>,
    secret: Option<&str>,
) -> Result<Pass, &'static str> {
    let body = json!({ "room": room, "name": name, "again": again, "host": secret });
    let answer = post(web, site, "token", body).await?;
    let pass: Pass = answer.json().await.map_err(|e| {
        eprintln!("ask: {e:?}");
        "that isn't an aerogel server."
    })?;
    // A site we reach over https must not send us on to somewhere that can be listened in on.
    if site.starts_with("https:") && !pass.url.starts_with("wss:") {
        eprintln!("ask: sent on to {}", pass.url);
        return Err("that server isn't set up safely.");
    }
    Ok(pass)
}

/// Who is in a call, for those not in it.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Crowd {
    pub here: usize,
    pub locked: bool,
    pub full: bool,
}

pub async fn crowd(web: &Client, site: &str, room: &str) -> Result<Crowd, reqwest::Error> {
    web.get(format!("{site}/api/room/{room}")).send().await?.error_for_status()?.json().await
}

/// Locks or unlocks a call we started.
pub async fn lock(web: &Client, site: &str, secret: &str, locked: bool) -> Result<(), &'static str> {
    post(web, site, "host", json!({ "host": secret, "locked": locked })).await.map(drop)
}

/// Removes someone from a call we started, and locks it.
pub async fn remove(web: &Client, site: &str, secret: &str, id: &str) -> Result<(), &'static str> {
    post(web, site, "host", json!({ "host": secret, "remove": id })).await.map(drop)
}

async fn post(web: &Client, site: &str, route: &str, body: Value) -> Result<reqwest::Response, &'static str> {
    let answer = web
        .post(format!("{site}/api/{route}"))
        .json(&body)
        .send()
        .await
        .map_err(|e| {
            eprintln!("ask: {e:?}");
            "couldn't reach the server."
        })?;
    let status = answer.status();
    if status.is_success() {
        return Ok(answer);
    }
    eprintln!("ask: {route} {status}");
    Err(match status.as_u16() {
        403 => "you were removed from this call.",
        409 => "this call is full. try again once someone leaves.",
        423 => "this call is locked. ask whoever started it to unlock it.",
        429 => "too many tries. wait a minute.",
        400..500 => "the server doesn't know this link.",
        _ => "the server had a problem of its own.",
    })
}
