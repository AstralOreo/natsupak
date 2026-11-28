//! A minimal Discord IPC client (the local socket Discord, Vesktop/arRPC and
//! the flatpak/snap builds open for Rich Presence).
//!
//! Frames are `opcode (u32 LE) | length (u32 LE) | JSON`. Unlike a fire-and-
//! forget client, every request waits for Discord's reply with the same
//! nonce, so replies never pile up unread, and every read and write has a
//! timeout, so a stuck Discord can never freeze the caller.

use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

/// Longest wait for Discord to answer one request.
const TIMEOUT: Duration = Duration::from_secs(5);
/// Longest wait for READY. Vesktop (arRPC) can take seconds to accept a new
/// connection; giving up early and reconnecting only restarts that wait.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(20);
/// Replies larger than this are not Discord's.
const MAX_FRAME: u32 = 1 << 20;

#[derive(Debug)]
pub struct IpcError(pub String);

impl std::fmt::Display for IpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

type Result<T> = std::result::Result<T, IpcError>;

fn io(what: &str) -> impl Fn(std::io::Error) -> IpcError + '_ {
    move |e| IpcError(format!("{what}: {e}"))
}

pub struct Client {
    socket: UnixStream,
    nonce: u64,
}

/// Where Discord's socket may be: normal, flatpak (Discord, Vesktop) and snap
/// installs, each as `discord-ipc-0` … `discord-ipc-9`.
fn candidates() -> Vec<PathBuf> {
    let mut bases: Vec<PathBuf> = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .collect();
    bases.push(PathBuf::from("/tmp"));
    let subs = [
        "",
        "app/com.discordapp.Discord",
        "app/dev.vencord.Vesktop",
        ".flatpak/com.discordapp.Discord/xdg-run",
        ".flatpak/dev.vencord.Vesktop/xdg-run",
        "snap.discord",
        "snap.discord-canary",
    ];
    let mut out = Vec::new();
    for base in &bases {
        for sub in subs {
            for i in 0..10 {
                out.push(base.join(sub).join(format!("discord-ipc-{i}")));
            }
        }
    }
    out
}

impl Client {
    /// Connects and completes the handshake for application `client_id`.
    pub fn connect(client_id: &str) -> Result<Self> {
        let socket = candidates()
            .into_iter()
            .filter(|p| p.exists())
            .find_map(|p| UnixStream::connect(p).ok())
            .ok_or_else(|| IpcError("Discord is not running".into()))?;
        socket.set_write_timeout(Some(TIMEOUT)).map_err(io("socket"))?;
        let mut c = Self { socket, nonce: 0 };
        c.write(HANDSHAKE, &json!({ "v": 1, "client_id": client_id }))?;
        // The first reply is READY (or an error and a closed socket).
        let deadline = Instant::now() + HANDSHAKE_TIMEOUT;
        loop {
            let (op, v) = c.read(deadline)?;
            match op {
                FRAME if v["evt"] == "READY" => return Ok(c),
                CLOSE => return Err(IpcError(format!("Discord refused the connection: {}", v["message"]))),
                _ => {}
            }
        }
    }

    /// Sets the activity (`None` clears it) and returns what Discord applied.
    pub fn set_activity(&mut self, activity: Option<Value>) -> Result<Value> {
        self.nonce += 1;
        let nonce = format!("natsupak-{}-{}", std::process::id(), self.nonce);
        let req = json!({
            "cmd": "SET_ACTIVITY",
            "args": { "pid": std::process::id(), "activity": activity },
            "nonce": nonce,
        });
        self.write(FRAME, &req)?;
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let (op, v) = self.read(deadline)?;
            match op {
                FRAME if v["nonce"] == nonce.as_str() => {
                    if v["evt"] == "ERROR" {
                        return Err(IpcError(format!("Discord rejected the activity: {}", v["data"]["message"])));
                    }
                    return Ok(v["data"].clone());
                }
                CLOSE => return Err(IpcError(format!("Discord closed the connection: {}", v["message"]))),
                _ => {} // other events; keep reading
            }
        }
    }

    fn write(&mut self, op: u32, v: &Value) -> Result<()> {
        let body = v.to_string();
        let mut frame = Vec::with_capacity(8 + body.len());
        frame.extend_from_slice(&op.to_le_bytes());
        frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
        frame.extend_from_slice(body.as_bytes());
        self.socket.write_all(&frame).map_err(io("send to Discord"))
    }

    /// Reads one frame before `deadline`, answering pings on the way. After
    /// an error the stream may be mid-frame: the caller drops the client.
    fn read(&mut self, deadline: Instant) -> Result<(u32, Value)> {
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(IpcError("Discord did not answer in time".into()));
            }
            self.socket.set_read_timeout(Some(left)).map_err(io("socket"))?;
            let mut header = [0u8; 8];
            self.socket.read_exact(&mut header).map_err(io("read from Discord"))?;
            let op = u32::from_le_bytes(header[..4].try_into().expect("4 bytes"));
            let len = u32::from_le_bytes(header[4..].try_into().expect("4 bytes"));
            if len > MAX_FRAME {
                return Err(IpcError(format!("Discord sent an oversized frame ({len} bytes)")));
            }
            let mut body = vec![0u8; len as usize];
            self.socket.read_exact(&mut body).map_err(io("read from Discord"))?;
            let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            if op == PING {
                self.write(PONG, &v)?;
                continue;
            }
            return Ok((op, v));
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.write(CLOSE, &json!({}));
        let _ = self.socket.shutdown(std::net::Shutdown::Both);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    fn frame(op: u32, v: &Value) -> Vec<u8> {
        let b = v.to_string();
        let mut f = op.to_le_bytes().to_vec();
        f.extend_from_slice(&(b.len() as u32).to_le_bytes());
        f.extend_from_slice(b.as_bytes());
        f
    }

    fn read_frame(s: &mut UnixStream) -> (u32, Value) {
        let mut h = [0u8; 8];
        s.read_exact(&mut h).unwrap();
        let len = u32::from_le_bytes(h[4..].try_into().unwrap());
        let mut b = vec![0u8; len as usize];
        s.read_exact(&mut b).unwrap();
        (u32::from_le_bytes(h[..4].try_into().unwrap()), serde_json::from_slice(&b).unwrap())
    }

    /// A fake Discord: READY, a ping, an unrelated event, then the reply.
    #[test]
    fn handshake_and_reply_matching() {
        let dir = std::env::temp_dir().join(format!("natsu-ipc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("discord-ipc-0");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let (op, hello) = read_frame(&mut s);
            assert_eq!((op, hello["client_id"].as_str()), (HANDSHAKE, Some("42")));
            s.write_all(&frame(FRAME, &json!({"cmd":"DISPATCH","evt":"READY","data":{}}))).unwrap();
            let (_, req) = read_frame(&mut s);
            s.write_all(&frame(PING, &json!({"x":1}))).unwrap();
            assert_eq!(read_frame(&mut s).0, PONG);
            s.write_all(&frame(FRAME, &json!({"evt":"SOMETHING","nonce":null}))).unwrap();
            let activity = req["args"]["activity"].clone();
            s.write_all(&frame(FRAME, &json!({"cmd":"SET_ACTIVITY","data":activity,"evt":null,"nonce":req["nonce"]})))
                .unwrap();
            // A second request gets an error reply.
            let (_, req) = read_frame(&mut s);
            s.write_all(&frame(FRAME, &json!({"evt":"ERROR","data":{"message":"bad"},"nonce":req["nonce"]})))
                .unwrap();
            // Then silence: the client must time out, not hang.
            let _ = read_frame(&mut s);
            std::thread::sleep(TIMEOUT + Duration::from_secs(1));
        });
        // SAFETY: tests in this module run with a dedicated runtime dir.
        unsafe { std::env::set_var("XDG_RUNTIME_DIR", &dir) };
        let mut c = Client::connect("42").unwrap();
        let applied = c.set_activity(Some(json!({"details":"hi","timestamps":{"start":5}}))).unwrap();
        assert_eq!(applied["timestamps"]["start"], 5);
        assert!(c.set_activity(None).unwrap_err().0.contains("bad"));
        let t = Instant::now();
        assert!(c.set_activity(None).is_err());
        assert!(t.elapsed() < TIMEOUT + Duration::from_secs(1), "a silent Discord must time out");
        drop(c);
        server.join().unwrap();
        std::fs::remove_dir_all(dir).ok();
    }
}
