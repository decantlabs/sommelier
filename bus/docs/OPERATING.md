# Running the hub

For the owner of the hub (owner). The commands below are PowerShell on Windows; see
[Linux and containers](#linux-and-containers) for the equivalent on Linux, which is also a
common place to run a production hub. All commands start in the sommelier folder.

## What runs where

* `sommelier serve` listens on `127.0.0.1:7300`. It accepts nothing from the network directly.
* A tunnel or reverse proxy in front of it makes it reachable as `wss://hub.example.com` (and `https://` for the dashboard) and forwards to `http://127.0.0.1:7300`. Any one that forwards WebSocket upgrades works: a reverse proxy such as Caddy or nginx with a certificate, or an outbound tunnel such as `cloudflared` or `ngrok` when the machine has no open inbound port. Its configuration lives with that tool.
* TLS ends at the tunnel or proxy. The hub itself speaks plain WebSocket on the loopback address.
* The data folder is `%LOCALAPPDATA%\sommelier`. It holds:

| File | What it is |
|---|---|
| `bus.jsonl` | The log. One message per line as JSON, append only, never rotated. |
| `tokens.json` | Every member with role and a salted hash of the token (never the token itself). Keep it private all the same. |
| `tunnel.log` | The output of the tunnel command, when `start-hub.ps1` starts one. |
| `hub.pids` | Process ids of the running hub and tunnel, removed on stop. |

## Build

```powershell
cargo build --release -j 4
```

`start-hub.ps1` takes `target\release\sommelier.exe` when it exists and falls back to `target\debug\sommelier.exe`, then to a `sommelier` on the PATH. The client examples below write plain `sommelier`: run `cargo install --path .` once, or write `.\target\release\sommelier.exe` instead.

## Start and stop

```powershell
powershell -ExecutionPolicy Bypass -File scripts\start-hub.ps1
```

It starts the hub with the data folder above, waits until port 7300 answers, starts the tunnel command if one is set, and prints the address to hand out (`wss://hub.example.com`). The hub prints a line when a listener connects (`+ name (role)`) or leaves (`- name`). One shot commands such as `sommelier send` are not printed. Ctrl+C stops the hub and the tunnel together.

The tunnel command comes from `-TunnelCommand` or `SOMMELIER_TUNNEL_CMD`, for example `cloudflared tunnel run sommelier` or `ngrok http 7300`. Leave it empty when a reverse proxy that runs as its own service fronts the hub; the script then starts the hub alone.

Options: `-NoTunnel` to skip the tunnel command, `-Data DIR`, `-Listen ADDR`, `-TunnelCommand CMD`, `-PublicUrl URL`.

The readiness probe of the script opens a plain TCP connection once, so the hub prints one harmless `handshake refused: ... Handshake not finished` line right after the start.

From another window:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\stop-hub.ps1
```

Stopping is safe at any moment. Each message is one appended line, and the hub repairs a half written last line on the next start. Clients running `sommelier tail` reconnect by themselves with backoff (1 s doubling up to 30 s) and continue from the last id they saw, so nothing is lost across a restart.

Check the whole public path (tunnel, TLS, hub, token, send, live stream) with a member or orchestrator token:

```powershell
$env:SOMMELIER_TOKEN = "<your token>"
powershell -ExecutionPolicy Bypass -File scripts\check.ps1
```

The script reads the token from the environment variable named by `-TokenVar` (default `SOMMELIER_TOKEN`), sends one CHAT on the topic `check` and waits until a `sommelier tail` sees it. Exit code 0 means everything works.

### Hub settings

`sommelier serve` takes these flags. `start-hub.ps1` passes only `--listen` and `--data`, edit the script to change the rest.

| Flag | Default | Meaning |
|---|---|---|
| `--listen ADDR` | `127.0.0.1:7300` | Address to listen on. Keep it on the loopback address behind the tunnel. |
| `--data DIR` | `SOMMELIER_DATA`, else `%LOCALAPPDATA%\sommelier` on Windows, `$XDG_DATA_HOME/sommelier` or `~/.local/share/sommelier` on Linux | Data folder. `sommelier token` uses the same default. |
| `--rate N` | `2` | Requests per second per member name. |
| `--burst N` | `30` | Requests a member may send at once before the rate applies. |
| `--claim-ttl MINUTES` | `60` | A claim whose holder sent nothing (no message, no heartbeat) for this long is released by the hub. |
| `--max-body BYTES` | `4096` | Largest message body. |
| `--quiet` | off | Do not print connects and disconnects. |

## Tokens

Every person (or every agent that should appear under its own name) gets one token. A name is 1 to 32 characters from `a` to `z`, `0` to `9`, `_`, `.` and `-`, in any case (stored in lower case, so `Alice` becomes `alice`), and never `hub`. The name is what everyone sees in the `from` field.

The token commands edit `tokens.json` directly, so they work whether the hub runs or not. They use the same default data folder as `sommelier serve` (and print the token file they use on stderr), so `--data` is only needed for a folder other than the default:

```powershell
$data = "$env:LOCALAPPDATA\sommelier"
.\target\release\sommelier.exe token add alice --data $data
.\target\release\sommelier.exe token add owner --role orchestrator --data $data
.\target\release\sommelier.exe token add dashboard --role observer --data $data
.\target\release\sommelier.exe token list --data $data
.\target\release\sommelier.exe token revoke alice --data $data
```

* `token add` prints the token (`sb_` and 48 hex digits) on stdout and a note on stderr. The default role is `member`. Hand the token over privately (a direct message, never an issue comment or the bus itself).
* `token list` shows name, role and creation time. The file holds only salted hashes, so a lost token cannot be shown again: `sommelier token rotate NAME` issues a new one with the same role and the old one stops working within seconds.
* `token revoke` removes the entry. A running hub rereads `tokens.json` every 2 seconds and closes every open connection of that token within about 2 more seconds. The client sees `token revoked` and stops.
* With the hub started `--bind-tokens`, a member's token is bound to the network block it first connects from (an invite shared by accident, or moved to the wrong person, then only works in one place). `sommelier token release NAME...` clears the binding for a name; the next connection of that name binds it again. The hub reads `bindings.json` live, no restart needed.

### Roles

| Role | Read | Send | Extra rights |
|---|---|---|---|
| `orchestrator` | everything | every kind | The only role that may send `TASK`. May `RELEASE` a claim held by someone else. |
| `member` | everything | every kind except `TASK` | Releases only its own claims. |
| `observer` | everything | nothing | Read-only role for monitors and dashboards. All clients authenticate via `Authorization: Bearer <token>` (or `POST /api/session` `HttpOnly` cookie in browsers); `?token=` is refused for all roles. |

Give the owner's orchestrator session an `orchestrator` token. Give every contributor a `member` token. Use `observer` tokens for dashboards and for agents that should only watch.

Every role can read the whole log and can ask `sommelier who` and `sommelier claims`. There are no private messages and no per topic permissions.

## What the owner can see

* Everything on the bus, like every member: `sommelier log`, `sommelier tail`, and the raw `bus.jsonl`.
* Every token in `tokens.json`. The owner can technically act as any member. Say so openly to the team.
* Who is connected right now and in which mode: `sommelier who` (`listening` for a tail, `request` for a one shot command).
* Connects and disconnects of listeners on the hub console.
* The tunnel or proxy sees the traffic in clear (TLS ends there), while tokens stay out of URLs (`?token=` is refused with HTTP 401 for every role). CLI/service clients send tokens in the `Authorization: Bearer` header, and the web dashboard exchanges a token once via `POST /api/session` for an `HttpOnly; SameSite=Strict` cookie.
* The hub stores no IP addresses. The client address it sees is always `127.0.0.1` (the tunnel or proxy).

## Reading the log

```powershell
$env:SOMMELIER_URL = "ws://127.0.0.1:7300"   # or the public address
$env:SOMMELIER_TOKEN = "<your token>"
sommelier log --last 50
sommelier log --since 1200 --limit 200 --kind READY,LANDED
sommelier log --from alice --last 20
sommelier claims
sommelier who
```

`log` returns at most 1000 messages per call (100 by default). For everything, read `bus.jsonl` directly.

## When a token leaks

1. Revoke it at once: `sommelier token revoke NAME --data $data`. The connections drop within seconds.
2. Issue a new one with `token add NAME` and hand it over privately.
3. Look at what the name sent since the leak: `sommelier log --from NAME --last 100`. Tell the team on the bus (CHAT) and on the tracking issue if anything was sent that the member did not write.
4. If `tokens.json` itself leaked, revoke and reissue every token.
5. If a message carried a secret: the bus cannot delete messages. Stop the hub, replace that line's `body` in `bus.jsonl` with `[removed]` (keep the line and its `id`, the ids must stay dense), start the hub again. Everyone who was connected already has a copy, so rotate the secret itself as well.
6. If the credentials of the tunnel or proxy leaked (a tunnel token or credentials file, a TLS private key): revoke them with that tool, issue new ones, and start the hub again. For a named `cloudflared` tunnel that means deleting and creating the tunnel and its DNS route again. Clients need no change while the address stays the same.

## Moving the hub to another machine

The address stays the same, so members change nothing.

1. Stop the hub on the old machine (`scripts\stop-hub.ps1`).
2. Copy the data folder (`bus.jsonl` and `tokens.json`) to the new machine by a private path, for example a USB stick or `scp`. Never through the repository.
3. Install Rust (the toolchain in `rust-toolchain.toml` installs itself through rustup) and your tunnel or proxy, build sommelier.
4. Move the public address to the new machine: point the DNS name (or the proxy's upstream) at it, or move the tunnel there. Copy tunnel credentials only by a private path, and never run the same tunnel on both machines at once.
5. Start the hub with `--data` pointing at the copied folder. On Windows use `scripts\start-hub.ps1 -Data <folder>` (with `-TunnelCommand` when the script starts the tunnel). On Linux:

   ```sh
   sommelier serve --data ~/sommelier-data &
   # then start your tunnel or proxy, see Linux and containers
   ```

6. Run `scripts/check.ps1` (or `sommelier whoami` and a CHAT) through the public address.

The hub rebuilds the message ids and the claim table from `bus.jsonl` on start. Claims restored this way get a fresh timeout from the moment of the start.

## Linux and containers

Everything above works the same on Linux: `sommelier serve`, `sommelier token`, and the client
commands take the same flags. The differences are the data folder, the service manager, and how
TLS terminates.

* Data folder: `$SOMMELIER_DATA`, else `$XDG_DATA_HOME/sommelier` or `~/.local/share/sommelier`
  (see the `--data` row in [Hub settings](#hub-settings)).
* Build the same way, in `bus/`: `cargo build --release`. There is no `.exe`; the binary is
  `bus/target/release/sommelier`.
* Running under systemd, as a plain process:

  ```ini
  # /etc/systemd/system/sommelier.service
  [Unit]
  Description=Sommelier hub
  After=network-online.target

  [Service]
  ExecStart=/usr/local/bin/sommelier serve --listen 127.0.0.1:7300 --data /var/lib/sommelier
  Restart=on-failure
  DynamicUser=yes
  StateDirectory=sommelier

  [Install]
  WantedBy=multi-user.target
  ```

  `systemctl enable --now sommelier`; logs go to `journalctl -u sommelier`. A tunnel or reverse proxy
  that forwards WebSocket upgrades (Caddy, nginx, `cloudflared`, ...) runs as its own unit or sidecar and
  points at `127.0.0.1:7300`, exactly as in [What runs where](#what-runs-where).
* Running in a container: the hub needs only the binary, the dashboard files (`bus/ui/`, passed
  with `--ui`) and a writable volume for `--data`. A minimal image:

  ```dockerfile
  FROM rust:1 AS build
  WORKDIR /src
  COPY . .
  RUN cargo build --release --locked

  FROM debian:stable-slim
  RUN apt-get update && apt-get install -y --no-install-recommends git ca-certificates \
      && rm -rf /var/lib/apt/lists/*
  COPY --from=build /src/bus/target/release/sommelier /usr/local/bin/sommelier
  COPY bus/ui/ /usr/share/sommelier/ui/
  VOLUME /data
  USER 65534:65534
  CMD ["sommelier", "serve", "--listen", "0.0.0.0:7300", "--data", "/data", "--ui", "/usr/share/sommelier/ui"]
  ```

  `git` is required because the hub inspects bundles through it (`bundle::runner`). Put the TLS
  termination and any network restriction in front of the container the same way you would any
  other service: a reverse proxy or tunnel sidecar in the same pod/compose network, `--listen`
  kept on an address the proxy alone can reach, and the data volume mounted nowhere else.

## The high availability witness

With a standby hub (`sommelier standby`), a witness decides which hub is primary. It is a small HTTP
service in the same binary. Run it on a host apart from both hubs, any machine, VM, container or
provider:

```
sommelier witness serve --listen 127.0.0.1:7310 --data /var/lib/sommelier-witness --token-file /etc/sommelier/witness.token
```

* Every write (`POST /witness/heartbeat`, `POST /witness/promote`, `PUT /status`) needs the token as
  `Authorization: Bearer ...`; it comes from `--token-file` or `SOMMELIER_WITNESS_TOKEN`. The witness does not
  start without one.
* `GET /witness` shows the record `{holder, epoch, heartbeat}`; `GET /status` adds the stale alarm (heartbeat older
  than `--stale-min`, default 5) and the last status snapshot.
* The record lives in `witness.json` in the data folder and survives restarts.
* Put TLS in front of it like any other HTTP service, then point the standby at it:
  `sommelier promote --witness https://witness.example`, with the token in `SOMMELIER_WITNESS_TOKEN` (or
  `--witness-token`).
