//! The witness as a service of its own (`sommelier witness serve`, section 13.5).
//!
//! The witness decides which hub is primary, so it runs apart from both hubs: another machine, VM,
//! container or provider. It answers the HTTP API that `HttpWitness` speaks:
//!
//! * `GET /witness`: the record `{holder, epoch, heartbeat}`, `stale` and `age_sec`.
//! * `POST /witness/heartbeat` (token): the primary renews its hold; an older epoch, or the same
//!   epoch from another holder, is refused with 409.
//! * `POST /witness/promote` (token): compare and set to `expected_epoch + 1`; 409 on a mismatch.
//! * `GET /` or `GET /status`: the record, a stale alarm and the last status snapshot.
//! * `PUT /status` (token): stores a status snapshot.
//!
//! The record lives in `witness.json` (written through `FileWitness`, one lock for every
//! request, so compare and set is exact), the snapshot in `status.json`, both in the data folder.
//! The alarm is derived on every read from the heartbeat age, so no timer is needed.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::witness::{FileWitness, WitnessBackend, WitnessError, WitnessRecord};

const MAX_BODY: usize = 64 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(10);
/// Heartbeat age, in seconds, from which `GET /witness` reports `stale` and the status page an alarm.
pub const DEFAULT_STALE_SEC: u64 = 300;

pub struct WitnessServer {
    data_dir: PathBuf,
    token_hash: [u8; 32],
    stale_sec: u64,
    witness: FileWitness,
}

impl WitnessServer {
    /// `token` guards every write. An empty token is refused, so a witness never runs open.
    pub fn new(data_dir: &Path, token: &str, stale_sec: u64) -> Result<Self, String> {
        let token = token.trim();
        if token.is_empty() {
            return Err(
                "the witness needs a token: --token-file FILE or SOMMELIER_WITNESS_TOKEN".into(),
            );
        }
        std::fs::create_dir_all(data_dir)
            .map_err(|e| format!("cannot create {}: {e}", data_dir.display()))?;
        Ok(Self {
            data_dir: data_dir.to_path_buf(),
            token_hash: Sha256::digest(token.as_bytes()).into(),
            stale_sec,
            witness: FileWitness::new(data_dir.join("witness.json")),
        })
    }

    /// Compares digests of the same length, so the time taken does not depend on the token.
    fn authorized(&self, auth: Option<&str>) -> bool {
        auth.and_then(|a| a.strip_prefix("Bearer "))
            .is_some_and(|t| {
                <[u8; 32]>::from(Sha256::digest(t.trim().as_bytes())) == self.token_hash
            })
    }

    fn age(&self, rec: &WitnessRecord, now_sec: u64) -> u64 {
        now_sec.saturating_sub(rec.heartbeat)
    }

    /// Answers one request: status code and JSON body.
    pub fn handle(
        &self,
        method: &str,
        path: &str,
        auth: Option<&str>,
        body: &[u8],
        now_sec: u64,
    ) -> (u16, Value) {
        let write = matches!(
            (method, path),
            ("PUT", "/status") | ("POST", "/witness/heartbeat") | ("POST", "/witness/promote")
        );
        if write && !self.authorized(auth) {
            return (401, json!({"ok": false, "error": "unauthorized"}));
        }
        let body: Value = if write {
            match serde_json::from_slice(body) {
                Ok(v @ Value::Object(_)) => v,
                _ => {
                    return (
                        400,
                        json!({"ok": false, "error": "body must be a JSON object"}),
                    );
                }
            }
        } else {
            Value::Null
        };
        let current = match self.witness.get() {
            Ok(r) => r,
            Err(e) => return (500, json!({"ok": false, "error": e.to_string()})),
        };
        match (method, path) {
            ("GET", "/" | "/status") => {
                let alarm = current
                    .as_ref()
                    .filter(|r| self.age(r, now_sec) >= self.stale_sec)
                    .map(|r| {
                        json!({"stale": true, "holder": r.holder, "epoch": r.epoch,
                               "age_sec": self.age(r, now_sec)})
                    });
                let status = std::fs::read(self.data_dir.join("status.json"))
                    .ok()
                    .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
                (
                    200,
                    json!({"ok": true, "witness": current, "alarm": alarm, "status": status,
                           "as_of": now_sec}),
                )
            }
            ("PUT", "/status") => {
                let mut snap = body;
                snap["updated_at"] = json!(now_sec);
                let path = self.data_dir.join("status.json");
                let tmp = path.with_extension("json.tmp");
                match std::fs::write(&tmp, snap.to_string())
                    .and_then(|()| std::fs::rename(&tmp, &path))
                {
                    Ok(()) => (200, json!({"ok": true, "updated_at": now_sec})),
                    Err(e) => (500, json!({"ok": false, "error": e.to_string()})),
                }
            }
            ("GET", "/witness") => {
                let age = current.as_ref().map(|r| self.age(r, now_sec));
                let stale = age.is_none_or(|a| a >= self.stale_sec);
                (
                    200,
                    json!({"ok": true, "witness": current, "stale": stale, "age_sec": age}),
                )
            }
            ("POST", "/witness/heartbeat") => {
                let holder = body["holder"].as_str().unwrap_or("").trim();
                let Some(epoch) = body["epoch"].as_u64().filter(|e| *e >= 1) else {
                    return (
                        400,
                        json!({"ok": false, "error": "holder and positive integer epoch required"}),
                    );
                };
                if holder.is_empty() {
                    return (
                        400,
                        json!({"ok": false, "error": "holder and positive integer epoch required"}),
                    );
                }
                let heartbeat = body["heartbeat"].as_u64().unwrap_or(now_sec);
                self.mutation(
                    self.witness.heartbeat(holder, epoch, heartbeat),
                    "stale epoch",
                )
            }
            ("POST", "/witness/promote") => {
                let holder = body["holder"].as_str().unwrap_or("").trim();
                let Some(expected) = body["expected_epoch"].as_u64() else {
                    return (
                        400,
                        json!({"ok": false, "error": "holder and expected_epoch required"}),
                    );
                };
                if holder.is_empty() {
                    return (
                        400,
                        json!({"ok": false, "error": "holder and expected_epoch required"}),
                    );
                }
                let heartbeat = body["heartbeat"].as_u64().unwrap_or(now_sec);
                self.mutation(
                    self.witness.promote(holder, expected, heartbeat),
                    "epoch mismatch",
                )
            }
            _ => (404, json!({"ok": false, "error": "not found"})),
        }
    }

    fn mutation(&self, r: Result<WitnessRecord, WitnessError>, conflict: &str) -> (u16, Value) {
        match r {
            Ok(rec) => (200, json!({"ok": true, "witness": rec})),
            Err(WitnessError::StaleEpoch { current, .. }) => {
                let holder = self.witness.get().ok().flatten().map(|r| r.holder);
                (
                    409,
                    json!({"ok": false, "error": conflict, "current_epoch": current,
                           "current_holder": holder}),
                )
            }
            Err(e) => (500, json!({"ok": false, "error": e.to_string()})),
        }
    }

    /// Serves until the listener fails. Each connection carries one request.
    pub async fn serve(self: Arc<Self>, listener: TcpListener) -> Result<(), String> {
        loop {
            let (stream, _) = listener.accept().await.map_err(|e| e.to_string())?;
            let me = self.clone();
            tokio::spawn(async move {
                let _ = me.answer(stream).await;
            });
        }
    }

    async fn answer(&self, stream: TcpStream) -> io::Result<()> {
        let (mut sock, head) = crate::web::read_head(stream, IO_TIMEOUT).await?;
        let mut consumed = vec![0u8; head.len];
        sock.read_exact(&mut consumed).await?;
        let len = head
            .headers
            .get("content-length")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        let (status, value) = if len > MAX_BODY {
            (
                413,
                json!({"ok": false, "error": format!("body is larger than {MAX_BODY} bytes")}),
            )
        } else {
            let mut body = vec![0u8; len];
            tokio::time::timeout(IO_TIMEOUT, sock.read_exact(&mut body))
                .await
                .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
            let auth = head.headers.get("authorization").map(String::as_str);
            self.handle(
                &head.method,
                &head.path,
                auth,
                &body,
                crate::time::now_ms() / 1000,
            )
        };
        let text = value.to_string();
        let reason = match status {
            200 => "OK",
            400 => "Bad Request",
            401 => "Unauthorized",
            404 => "Not Found",
            409 => "Conflict",
            413 => "Payload Too Large",
            _ => "Internal Server Error",
        };
        let resp = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nCache-Control: no-store\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{text}",
            text.len()
        );
        sock.write_all(resp.as_bytes()).await?;
        sock.shutdown().await
    }
}
