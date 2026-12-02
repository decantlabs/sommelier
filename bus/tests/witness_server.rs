//! `sommelier witness serve` against the real HTTP client (`HttpWitness`): compare and set,
//! stale epochs, tokens and the status page (section 13.5).

use std::sync::Arc;

use serde_json::json;
use sommelier::ha::witness_server::WitnessServer;
use sommelier::ha::{HttpWitness, WitnessError, WitnessRecord};
use tokio::net::TcpListener;

async fn start(dir: &std::path::Path, stale_sec: u64) -> String {
    let server = Arc::new(WitnessServer::new(dir, "s3cret", stale_sec).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(server.serve(listener));
    url
}

#[tokio::test]
async fn http_witness_client_works_against_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let url = start(dir.path(), 300).await;
    let w = HttpWitness::new(&url, "s3cret");

    assert_eq!(w.get_async().await.unwrap(), None);
    let rec = w.heartbeat_async("primary", 1, 1000).await.unwrap();
    assert_eq!(
        rec,
        WitnessRecord {
            holder: "primary".into(),
            epoch: 1,
            heartbeat: 1000
        }
    );
    assert_eq!(w.get_async().await.unwrap(), Some(rec));

    // another holder on the same epoch, or an older epoch, is refused
    assert_eq!(
        w.heartbeat_async("standby", 1, 1001).await.unwrap_err(),
        WitnessError::StaleEpoch {
            current: 1,
            sent: 1
        }
    );
    // promote is compare and set on the epoch
    assert_eq!(
        w.promote_async("standby", 0, 1002).await.unwrap_err(),
        WitnessError::StaleEpoch {
            current: 1,
            sent: 0
        }
    );
    let rec = w.promote_async("standby", 1, 1003).await.unwrap();
    assert_eq!((rec.holder.as_str(), rec.epoch), ("standby", 2));
    // the old primary is now fenced out
    assert_eq!(
        w.heartbeat_async("primary", 1, 1004).await.unwrap_err(),
        WitnessError::StaleEpoch {
            current: 2,
            sent: 1
        }
    );

    // the record survives a restart of the witness
    let url2 = start(dir.path(), 300).await;
    let again = HttpWitness::new(&url2, "s3cret")
        .get_async()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(again.epoch, 2);

    // a wrong token cannot write
    let bad = HttpWitness::new(&url, "wrong");
    assert!(matches!(
        bad.heartbeat_async("x", 9, 1).await,
        Err(WitnessError::Unauthorized(_))
    ));
}

#[test]
fn status_page_derives_the_alarm_and_stores_snapshots() {
    let dir = tempfile::tempdir().unwrap();
    let s = WitnessServer::new(dir.path(), "s3cret", 300).unwrap();
    let auth = Some("Bearer s3cret");

    let (code, v) = s.handle(
        "POST",
        "/witness/heartbeat",
        auth,
        br#"{"holder":"p","epoch":1,"heartbeat":1000}"#,
        1000,
    );
    assert_eq!(code, 200, "{v}");
    let (_, v) = s.handle("GET", "/status", None, b"", 1299);
    assert!(v["alarm"].is_null());
    let (_, v) = s.handle("GET", "/witness", None, b"", 1300);
    assert_eq!(v["stale"], json!(true));
    let (_, v) = s.handle("GET", "/", None, b"", 1300);
    assert_eq!(v["alarm"]["age_sec"], json!(300));

    assert_eq!(
        s.handle("PUT", "/status", None, br#"{"agents":3}"#, 1400).0,
        401
    );
    assert_eq!(
        s.handle("PUT", "/status", auth, br#"{"agents":3}"#, 1400).0,
        200
    );
    let (_, v) = s.handle("GET", "/status", None, b"", 1401);
    assert_eq!(v["status"], json!({"agents": 3, "updated_at": 1400}));

    assert_eq!(
        s.handle(
            "POST",
            "/witness/heartbeat",
            auth,
            br#"{"holder":"p","epoch":0}"#,
            1
        )
        .0,
        400
    );
    assert_eq!(s.handle("GET", "/nope", None, b"", 1).0, 404);
    assert!(WitnessServer::new(dir.path(), "  ", 300).is_err());
}
