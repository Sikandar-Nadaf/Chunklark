//! Temporary handoff from the extension. The URL fragment is a one-use
//! ticket, distinct from the random key the worker uses to service requests.
use anyhow::{Context as _, Result, ensure};
use chunklark::context::{Context, Headers};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, mpsc},
    time::{Duration, Instant},
};
use tiny_http::Request;

struct Pending {
    url: String,
    limit: usize,
    sent: bool,
    reply: mpsc::Sender<Option<Vec<u8>>>,
}
struct Entry {
    ticket: String,
    items: Value,
    headers: Vec<Headers>,
    seen: Instant,
    next: u64,
    owner: std::sync::Weak<()>,
    requests: HashMap<u64, Pending>,
}
static ENTRIES: LazyLock<Mutex<HashMap<String, Entry>>> = LazyLock::new(Default::default);

pub fn choices(ticket: &str) -> Result<Value> {
    let entries = ENTRIES.lock().unwrap();
    let entry = entries
        .values()
        .find(|v| !ticket.is_empty() && v.ticket == ticket)
        .context("Expired browser session")?;
    Ok(entry.items.clone())
}

pub fn take(ticket: &str, url: &str) -> Context {
    let mut entries = ENTRIES.lock().unwrap();
    let Some((key, entry)) = entries
        .iter_mut()
        .find(|(_, v)| v.ticket == ticket && !ticket.is_empty())
    else {
        return Context::default();
    };
    let Some(index) = entry
        .items
        .as_array()
        .and_then(|list| list.iter().position(|item| item[0] == url))
    else {
        return Context::default();
    };
    let headers = entry.headers[index].clone();
    entry.ticket.clear();
    entry.items = Value::Null;
    entry.headers.clear();
    let owner = Arc::new(());
    entry.owner = Arc::downgrade(&owner);
    let key = key.clone();
    Context {
        headers,
        relay: Some(Arc::new(move |url, limit| {
            let _keep = &owner;
            let (tx, rx) = mpsc::channel();
            let id = {
                let mut entries = ENTRIES.lock().unwrap();
                let session = entries.get_mut(&key)?;
                if session.seen.elapsed() > Duration::from_secs(5) {
                    return None;
                }
                session.next += 1;
                let id = session.next;
                session.requests.insert(
                    id,
                    Pending {
                        url: url.to_string(),
                        limit,
                        sent: false,
                        reply: tx,
                    },
                );
                id
            };
            let result = rx.recv_timeout(Duration::from_secs(32)).ok().flatten();
            if let Some(entry) = ENTRIES.lock().unwrap().get_mut(&key) {
                entry.requests.remove(&id);
            }
            result
        })),
    }
}

pub fn route(req: &mut Request) -> Result<Value> {
    let header = |name| {
        req.headers()
            .iter()
            .find(|h| h.field.equiv(name))
            .map(|h| h.value.as_str().to_owned())
    };
    ensure!(
        header("Origin").is_some_and(|s| s.starts_with("chrome-extension://")),
        "Extension required"
    );
    let key = header("X-Bridge").context("Missing key")?;
    ensure!(key.len() == 36, "Invalid key");
    let size = req.body_length().context("Missing length")?;
    if req.url() == "/bridge/start" {
        ensure!(size <= 512 * 1024, "Too many sources");
        let data: Value = serde_json::from_reader(req.as_reader())?;
        let ticket = data["ticket"]
            .as_str()
            .context("Missing ticket")?
            .to_owned();
        let headers: Vec<Headers> = serde_json::from_value(data["headers"].clone())?;
        ensure!(
            ticket.len() == 36
                && data["items"]
                    .as_array()
                    .is_some_and(|v| v.len() == headers.len()),
            "Invalid transfer"
        );
        let mut entries = ENTRIES.lock().unwrap();
        entries.retain(|_, v| v.seen.elapsed() < Duration::from_secs(120));
        ensure!(entries.len() < 64, "Too many browser sessions");
        entries.insert(
            key,
            Entry {
                ticket,
                items: data["items"].clone(),
                headers,
                seen: Instant::now(),
                next: 0,
                owner: Default::default(),
                requests: HashMap::new(),
            },
        );
        return Ok(json!({}));
    }
    if req.url() == "/bridge/reply" {
        let id = header("X-Request")
            .context("Missing request")?
            .parse::<u64>()?;
        let request = ENTRIES
            .lock()
            .unwrap()
            .get_mut(&key)
            .and_then(|s| s.requests.remove(&id))
            .context("Expired request")?;
        ensure!(size <= request.limit, "Response too large");
        let mut bytes = Vec::new();
        req.as_reader().read_to_end(&mut bytes)?;
        let _ = request
            .reply
            .send((bytes.len() == size && size != 0).then_some(bytes));
        return Ok(json!({}));
    }
    ensure!(req.url() == "/bridge/poll", "Unknown route");
    let mut entries = ENTRIES.lock().unwrap();
    if entries
        .get(&key)
        .is_some_and(|entry| entry.ticket.is_empty() && entry.owner.strong_count() == 0)
    {
        entries.remove(&key);
        return Ok(json!({"finished":true}));
    }
    let entry = entries.get_mut(&key).context("Expired session")?;
    entry.seen = Instant::now();
    let tasks: Vec<_> = entry
        .requests
        .iter_mut()
        .filter(|(_, p)| !p.sent)
        .map(|(id, p)| {
            p.sent = true;
            json!({"id":id,"url":p.url,"limit":p.limit})
        })
        .collect();
    Ok(json!({"tasks":tasks,"started":entry.ticket.is_empty()}))
}
pub fn expire() {
    loop {
        std::thread::sleep(Duration::from_secs(30));
        ENTRIES
            .lock()
            .unwrap()
            .retain(|_, e| e.seen.elapsed() < Duration::from_secs(90));
    }
}
