// Asks the site a link belongs to for a way in: its server's address and a token for it.
use reqwest::Client;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub struct Pass {
    pub url: String,
    pub token: String,
}

pub enum Answer {
    Pass(Pass),
    /// The host has to let us in. We ask again with this ticket.
    Wait(String),
}

const AWAY: &str = "couldn't reach the server.";
const BROKEN: &str = "the server had a problem of its own.";
const FULL: &str = "this call is full. try again once someone leaves.";

/// `again` is the last token we had for this call, which says we were in it. `secret` says we
/// started it. With a `ticket` the server takes a while to answer: until the host did, or its
/// patience is over.
pub async fn ask(
    web: &Client,
    site: &str,
    room: &str,
    name: &str,
    again: Option<String>,
    secret: Option<&str>,
    ticket: Option<String>,
) -> Result<Answer, &'static str> {
    #[derive(Deserialize)]
    struct Ticket {
        ticket: String,
    }
    let strange = |e: reqwest::Error| {
        eprintln!("ask: {e:?}");
        "that isn't an aerogel server."
    };
    let body = json!({ "room": room, "name": name, "again": again, "host": secret, "wait": true, "ticket": ticket });
    let answer = match (post(web, site, "token", body).await, ticket) {
        // The line may be cut while we hang on. We keep our place for a while.
        (Err(AWAY | BROKEN), Some(ticket)) => return Ok(Answer::Wait(ticket)),
        (answer, _) => answer?,
    };
    if answer.status() == reqwest::StatusCode::ACCEPTED {
        return answer.json().await.map(|Ticket { ticket }| Answer::Wait(ticket)).map_err(strange);
    }
    let pass: Pass = answer.json().await.map_err(strange)?;
    // A site we reach over https must not send us on to somewhere that can be listened in on.
    if site.starts_with("https:") && !pass.url.starts_with("wss:") {
        eprintln!("ask: sent on to {}", pass.url);
        return Err("that server isn't set up safely.");
    }
    Ok(Answer::Pass(pass))
}

/// Who is in a call, for those not in it.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Crowd {
    pub here: usize,
    pub locked: bool,
    pub full: bool,
    /// The host has to let people in, so `here` isn't said to others.
    pub waits: bool,
    /// How many wait for that. Only said to the host.
    pub waiting: usize,
}

pub async fn crowd(web: &Client, site: &str, room: &str, secret: Option<String>) -> Result<Crowd, reqwest::Error> {
    let look = web.get(format!("{site}/api/room/{room}"));
    let look = match secret {
        Some(secret) => look.bearer_auth(secret),
        None => look,
    };
    look.send().await?.error_for_status()?.json().await
}

/// A call we started, or are a co-host of.
#[derive(Clone)]
pub struct Host {
    pub web: Client,
    pub site: String,
    pub room: String,
    /// What says so: our secret as `host`, or as `again` the token we came with.
    pub proof: (&'static str, String),
}

impl Host {
    async fn order(&self, mut order: Value) -> Result<reqwest::Response, &'static str> {
        order[self.proof.0] = json!(self.proof.1);
        order["room"] = json!(self.room);
        post(&self.web, &self.site, "host", order).await
    }

    pub async fn lock(&self, locked: bool) -> Result<(), &'static str> {
        self.order(json!({ "locked": locked })).await.map(drop)
    }

    /// Removes someone, and locks the call.
    pub async fn remove(&self, id: &str) -> Result<(), &'static str> {
        self.order(json!({ "remove": id })).await.map(drop)
    }

    /// Whether people wait to be let in.
    pub async fn hold(&self, on: bool) -> Result<(), &'static str> {
        self.order(json!({ "waits": on })).await.map(drop)
    }

    /// Says who may show their screen besides us: `anyone`, `hosts` for nobody, or someone's id.
    pub async fn show(&self, who: &str) -> Result<(), &'static str> {
        self.order(json!({ "show": who })).await.map(drop)
    }

    /// Ends what someone shows.
    pub async fn stop(&self, id: &str) -> Result<(), &'static str> {
        self.order(json!({ "stop": id })).await.map(drop)
    }

    /// Makes someone a co-host until they leave, or takes that back.
    pub async fn cohost(&self, id: &str, on: bool) -> Result<(), &'static str> {
        self.order(json!({ "cohost": id, "on": on })).await.map(drop)
    }

    /// Lets in someone who waits, or `all` of them. What went wrong is for the host.
    pub async fn admit(&self, id: &str) -> Result<(), &'static str> {
        self.order(json!({ "admit": id })).await.map(drop).map_err(|e| match e {
            FULL => "there isn't room for them.",
            _ => "couldn't let them in. try again.",
        })
    }

    pub async fn deny(&self, id: &str) -> Result<(), &'static str> {
        self.order(json!({ "deny": id })).await.map(drop)
    }

    /// Who waits, first come first: the id and the name of each.
    pub async fn queue(&self) -> Result<Vec<(String, String)>, &'static str> {
        #[derive(Deserialize)]
        struct Guest {
            id: String,
            name: String,
        }
        let queue: Vec<Guest> = self.order(json!({ "queue": true })).await?.json().await.map_err(|e| {
            eprintln!("ask: {e:?}");
            BROKEN
        })?;
        Ok(queue.into_iter().map(|guest| (guest.id, guest.name)).collect())
    }
}

async fn post(web: &Client, site: &str, route: &str, body: Value) -> Result<reqwest::Response, &'static str> {
    let answer = web
        .post(format!("{site}/api/{route}"))
        .json(&body)
        .send()
        .await
        .map_err(|e| {
            eprintln!("ask: {e:?}");
            AWAY
        })?;
    let status = answer.status();
    if status.is_success() {
        return Ok(answer);
    }
    eprintln!("ask: {route} {status}");
    Err(match status.as_u16() {
        403 => "you were removed from this call.",
        409 => FULL,
        410 => "the host said not now.",
        423 => "this call is locked. ask whoever started it to unlock it.",
        429 => "too many people at once. try again in a minute.",
        507 => "this server is full right now. try again in a while.",
        400..500 => "the server doesn't know this link.",
        _ => BROKEN,
    })
}
