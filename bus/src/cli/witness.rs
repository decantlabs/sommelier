//! `sommelier witness serve`: runs the high availability witness as a plain HTTP service (section 13.5).

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use crate::exit;
use crate::ha::witness_server::{DEFAULT_STALE_SEC, WitnessServer};

const HELP: &str = "\
usage: sommelier witness serve [--listen 127.0.0.1:7310] [--data DIR] [--token-file FILE] [--stale-min 5]
Runs the witness that decides which hub is primary. Run it apart from both hubs (another machine,
VM, container or provider) and point `sommelier promote --witness URL` at it. The token comes from
--token-file or SOMMELIER_WITNESS_TOKEN; every write needs it. --data defaults to the witness
folder below the sommelier data folder. Put TLS in front of it like any other HTTP service.
";

pub async fn run(args: &[String]) -> Result<ExitCode, String> {
    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{HELP}");
        return Ok(exit::code(if args.is_empty() {
            exit::WRONG_USAGE
        } else {
            exit::OK
        }));
    }
    if args[0] != "serve" {
        eprintln!(
            "sommelier witness: unknown subcommand `{}`\n{HELP}",
            args[0]
        );
        return Ok(exit::code(exit::WRONG_USAGE));
    }
    let mut listen = String::from("127.0.0.1:7310");
    let mut data: Option<PathBuf> = None;
    let mut token_file: Option<PathBuf> = None;
    let mut stale_sec = DEFAULT_STALE_SEC;
    let mut it = args[1..].iter();
    while let Some(arg) = it.next() {
        let mut val = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{arg} needs a value"))
        };
        match arg.as_str() {
            "--listen" => listen = val()?,
            "--data" => data = Some(PathBuf::from(val()?)),
            "--token-file" => token_file = Some(PathBuf::from(val()?)),
            "--stale-min" => {
                let v = val()?;
                stale_sec = v.parse::<u64>().ok().filter(|m| *m > 0).ok_or_else(|| {
                    format!("--stale-min needs a positive number of minutes, not `{v}`")
                })? * 60;
            }
            other => {
                eprintln!("sommelier witness: unknown argument `{other}`");
                return Ok(exit::code(exit::WRONG_USAGE));
            }
        }
    }
    let token = match token_file {
        Some(p) => {
            std::fs::read_to_string(&p).map_err(|e| format!("cannot read {}: {e}", p.display()))?
        }
        None => std::env::var("SOMMELIER_WITNESS_TOKEN").unwrap_or_default(),
    };
    let data = data.unwrap_or_else(|| crate::default_data_dir().join("witness"));
    let server = Arc::new(WitnessServer::new(&data, &token, stale_sec)?);
    let listener = tokio::net::TcpListener::bind(&listen)
        .await
        .map_err(|e| format!("cannot bind {listen}: {e}"))?;
    eprintln!(
        "sommelier witness on http://{}, data {}",
        listener.local_addr().map_err(|e| e.to_string())?,
        data.display()
    );
    server.serve(listener).await?;
    Ok(exit::code(exit::OK))
}
