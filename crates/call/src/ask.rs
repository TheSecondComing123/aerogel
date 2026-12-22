// Asks the site a link belongs to for a way in: its server's address and a token for it.
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Pass {
    pub url: String,
    pub token: String,
}

pub async fn ask(site: &str, room: &str, name: &str) -> Result<Pass, &'static str> {
    let answer = reqwest::Client::new()
        .post(format!("{site}/api/token"))
        .json(&serde_json::json!({ "room": room, "name": name }))
        .send()
        .await
        .map_err(|e| {
            eprintln!("ask: {e:?}");
            "couldn't reach the server."
        })?;
    let status = answer.status();
    if !status.is_success() {
        eprintln!("ask: {status}");
        return Err(match status.is_client_error() {
            true => "the server doesn't know this link.",
            false => "the server had a problem of its own.",
        });
    }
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
