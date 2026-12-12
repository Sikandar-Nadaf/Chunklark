#![cfg_attr(all(windows, feature = "desktop"), windows_subsystem = "windows")]
mod bridge;
#[cfg(all(windows, feature = "desktop"))]
mod desktop;
mod manager;

use anyhow::{Result, ensure};
use manager::Shared;
use serde_json::{Value, json};
use std::thread;
use tiny_http::{Header, Method, Request, Response, Server};

fn host() -> &'static str {
    static HOST: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    HOST.get_or_init(|| {
        let port = std::env::var("CHUNKLARK_PORT")
            .or_else(|_| std::env::var("FETCHLY_PORT"))
            .or_else(|_| std::env::var("DOWNLOADER_PORT"))
            .ok()
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(47821);
        format!("127.0.0.1:{port}")
    })
}

#[cfg(windows)]
fn browse(state: &Shared) -> Result<Value> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr::null_mut};
    use windows_sys::{
        Win32::{System::Com::*, UI::Shell::*},
        core::w,
    };
    // The request thread owns the dialog and balances its COM initialization.
    let mut path = vec![0u16; 32768];
    unsafe {
        ensure!(
            CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32) >= 0,
            "Cannot initialize folder picker"
        );
        let info = BROWSEINFOW {
            lpszTitle: w!("Choose a download folder"),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX,
            ..Default::default()
        };
        let item = SHBrowseForFolderW(&info);
        if item.is_null() {
            CoUninitialize();
            return Ok(json!({}));
        }
        let ok = SHGetPathFromIDListEx(item, path.as_mut_ptr(), path.len() as u32, 0);
        CoTaskMemFree(item.cast());
        CoUninitialize();
        ensure!(ok != 0, "Choose a filesystem folder");
    }
    let len = path.iter().position(|c| *c == 0).unwrap_or(path.len());
    state
        .lock()
        .unwrap()
        .add_folder(OsString::from_wide(&path[..len]).into())
}

#[cfg(not(windows))]
fn browse(_: &Shared) -> Result<Value> {
    anyhow::bail!("Folder selection requires Windows")
}

fn route(req: &mut Request, state: &Shared) -> Result<(&'static str, String)> {
    let header = |name| {
        req.headers()
            .iter()
            .find(|h| h.field.equiv(name))
            .map(|h| h.value.as_str())
    };
    ensure!(header("Host") == Some(host()), "Invalid host");
    if req.method() == &Method::Get {
        return Ok(match req.url() {
            "/" => (
                "text/html",
                include_str!("../../../web/index.html")
                    .replace("{{VERSION}}", env!("CARGO_PKG_VERSION")),
            ),
            "/app.js" => (
                "text/javascript",
                include_str!("../../../web/app.js").into(),
            ),
            "/app.css" => ("text/css", include_str!("../../../web/app.css").into()),
            "/health" => ("text/plain", "downloader-v1".into()),
            _ => anyhow::bail!("Unknown route"),
        });
    }
    if req.method() == &Method::Post && req.url().starts_with("/bridge/") {
        return Ok(("application/json", bridge::route(req)?.to_string()));
    }
    ensure!(
        req.method() == &Method::Post
            && req.url() == "/api"
            && header("Origin") == Some(format!("http://{}", host()).as_str())
            && header("Content-Type") == Some("application/json")
            && req.body_length().is_some_and(|n| n < 65536),
        "Invalid request"
    );
    let data: Value = serde_json::from_reader(req.as_reader())?;
    let result = if data["action"] == "browse" {
        browse(state)?
    } else {
        manager::handle(state, data)?
    };
    Ok(("application/json", result.to_string()))
}

fn serve(mut req: Request, state: &Shared) {
    let (status, mime, body) = match route(&mut req, state) {
        Ok((mime, body)) => (200, mime, body),
        Err(e) => (
            400,
            "application/json",
            json!({"error":e.to_string()}).to_string(),
        ),
    };
    let mut response = Response::from_string(body).with_status_code(status);
    for (key,value) in [
 ("Content-Type",format!("{mime}; charset=utf-8")),
 ("Cache-Control","no-store".into()),
 ("Referrer-Policy","no-referrer".into()),
 ("Content-Security-Policy","default-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'".into())
 ]{response.add_header(Header::from_bytes(key,value).unwrap());}
    let _ = req.respond(response);
}
#[cfg(all(windows, feature = "desktop"))]
fn main() {
    if let Err(error) = desktop::run() {
        desktop::alert(&error.to_string());
    }
}
#[cfg(not(all(windows, feature = "desktop")))]
fn main() -> Result<()> {
    let server = Server::http(host()).map_err(|e| anyhow::anyhow!("{e}"))?;
    listen(server, manager::Manager::load()?);
    Ok(())
}
fn listen(server: Server, state: Shared) {
    let server = std::sync::Arc::new(server);
    thread::spawn(bridge::expire);
    println!("Downloads at http://{}/", host());
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for req in server.incoming_requests() {
                    serve(req, &state)
                }
            });
        }
    });
}
