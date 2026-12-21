//! Microsoft OAuth 2.0 authorization-code flow with PKCE (S256): the system
//! browser signs the user in and Microsoft redirects to a one-shot listener
//! on localhost. No client secret is involved (public client).

use std::time::Duration;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

use crate::{
    endpoints::Endpoints,
    error::{Error, Result},
    msa::{MsTokens, SCOPE},
};

const TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// A sign-in waiting for the browser: open `url`, then call `finish`.
pub struct BrowserLogin {
    pub url: String,
    listener: TcpListener,
    redirect_uri: String,
    verifier: String,
    state: String,
}

fn random_token() -> Result<String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|e| Error::BrowserLogin(format!("no secure random source: {e}")))?;
    Ok(URL_SAFE_NO_PAD.encode(b))
}

pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn pct(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn hex_nibble(c: u8) -> Option<u8> {
    (c as char).to_digit(16).map(|d| d as u8)
}

fn unpct(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len()
                && let (Some(hi), Some(lo)) = (hex_nibble(b[i + 1]), hex_nibble(b[i + 2])) =>
            {
                out.push(hi << 4 | lo);
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Binds the callback listener on a free loopback port and builds the URL.
pub async fn begin(ep: &Endpoints, client_id: &str) -> Result<BrowserLogin> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|e| Error::BrowserLogin(format!("cannot listen on localhost: {e}")))?;
    let port = listener.local_addr().map_err(|e| Error::BrowserLogin(e.to_string()))?.port();
    // Microsoft matches `localhost` redirect URIs of public clients on any port.
    let redirect_uri = format!("http://localhost:{port}");
    let verifier = random_token()?;
    let state = random_token()?;
    let url = format!(
        "{}?client_id={}&response_type=code&redirect_uri={}&response_mode=query&scope={}&state={}&code_challenge={}&code_challenge_method=S256&prompt=select_account",
        ep.authorize,
        pct(client_id),
        pct(&redirect_uri),
        pct(SCOPE),
        pct(&state),
        challenge(&verifier),
    );
    Ok(BrowserLogin { url, listener, redirect_uri, verifier, state })
}

struct Callback {
    code: Option<String>,
    error: Option<String>,
}

/// Reads the request head (up to 16 KB): a long query may arrive in several
/// packets.
async fn read_head(sock: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    tokio::time::timeout(Duration::from_secs(5), async {
        while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 16 * 1024 {
            let n = sock.read(&mut chunk).await.ok()?;
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
        }
        Some(())
    })
    .await
    .ok()??;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// Reads one request; `None` for anything that is not this sign-in's
/// redirect (favicon, port scans, a stale tab), which gets a 404.
async fn read_callback(mut sock: TcpStream, expected_state: &str) -> Option<Callback> {
    let req = read_head(&mut sock).await?;
    let target = req.lines().next()?.strip_prefix("GET ")?.split(' ').next()?.to_owned();
    let query = target.strip_prefix("/?").unwrap_or("");
    let get = |k: &str| {
        query
            .split('&')
            .filter_map(|kv| kv.split_once('='))
            .find(|(key, _)| *key == k)
            .map(|(_, v)| unpct(v))
    };
    let error = get("error").filter(|e| !e.is_empty()).map(|e| match get("error_description") {
        Some(d) if !d.trim().is_empty() => format!("{e}: {}", d.trim()),
        _ => e,
    });
    let cb = Callback { code: get("code").filter(|c| !c.is_empty()), error };
    // A callback with the wrong state is forged or from an older attempt:
    // never tell that tab it signed in.
    let ours = get("state").as_deref() == Some(expected_state);
    if !ours || (cb.code.is_none() && cb.error.is_none()) {
        let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        return None;
    }
    let (title, text) = if cb.error.is_some() {
        ("Sign-in failed", "Return to Natsupak for details. You can close this tab.")
    } else {
        ("Signed in", "You can close this tab and return to Natsupak.")
    };
    let body = format!(
        "<!doctype html><meta charset=utf-8><title>Natsupak</title><body style=\"font-family:system-ui;background:#221715;color:#fbf1e8;display:grid;place-items:center;height:100vh;margin:0\"><div><h1>{title}</h1><p>{text}</p></div>"
    );
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = sock.write_all(resp.as_bytes()).await;
    let _ = sock.shutdown().await;
    Some(cb)
}

impl BrowserLogin {
    /// Waits for the redirect, validates `state`, and exchanges the code.
    pub async fn finish(self, http: &reqwest::Client, ep: &Endpoints, client_id: &str) -> Result<MsTokens> {
        // Each connection is read on its own task, so a browser's idle
        // preconnect does not hold up the real redirect.
        let (tx, mut rx) = tokio::sync::mpsc::channel::<Callback>(1);
        let cb = tokio::time::timeout(TIMEOUT, async {
            loop {
                tokio::select! {
                    accepted = self.listener.accept() => match accepted {
                        Ok((sock, _)) => {
                            let (tx, state) = (tx.clone(), self.state.clone());
                            tokio::spawn(async move {
                                if let Some(cb) = read_callback(sock, &state).await {
                                    let _ = tx.send(cb).await;
                                }
                            });
                        }
                        // E.g. out of file handles: wait instead of spinning.
                        Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
                    },
                    Some(cb) = rx.recv() => return cb,
                }
            }
        })
        .await
        .map_err(|_| Error::BrowserTimeout)?;

        if let Some(error) = cb.error {
            return Err(if error.starts_with("access_denied") { Error::LoginDeclined } else { Error::BrowserLogin(error) });
        }
        let code = cb.code.ok_or_else(|| Error::BrowserLogin("Microsoft sent no sign-in code".into()))?;

        const CTX: &str = "exchanging the Microsoft sign-in code";
        let resp = http
            .post(&ep.token)
            .form(&[
                ("grant_type", "authorization_code"),
                ("client_id", client_id),
                ("code", code.as_str()),
                ("redirect_uri", self.redirect_uri.as_str()),
                ("code_verifier", self.verifier.as_str()),
                ("scope", SCOPE),
            ])
            .send()
            .await
            .map_err(|source| Error::Http { context: CTX, source })?;
        crate::msa::tokens_from(CTX, resp).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc7636_challenge_vector() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn bad_percent_escapes_do_not_panic() {
        assert_eq!(unpct("a%2Bb"), "a+b");
        assert_eq!(unpct("%+5x"), "% 5x"); // not the byte 0x05
        assert_eq!(unpct("\u{fffd}%\u{fffd}"), "\u{fffd}%\u{fffd}");
        assert_eq!(unpct("%\u{e9}a"), "%\u{e9}a");
    }

    #[test]
    fn percent_round_trip() {
        assert_eq!(unpct(&pct("XboxLive.signin offline_access")), "XboxLive.signin offline_access");
        assert_eq!(unpct("a%2Fb+c"), "a/b c");
    }
}
