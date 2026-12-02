# Contributing

Thanks for your interest in sommelier. Issues and pull requests are welcome.

## Before you start

* For a bug, open an issue with what you ran, what you expected and what happened (hub and client
  version, OS, the relevant log lines with tokens removed).
* For a larger change (a new message kind, a protocol change, a new factory part), open an issue first so
  the design can be discussed before you write the code. The wire format in `bus/PROTOCOL.md` is a
  contract with every client; changes to it need a reason and a compatibility story.
* Security problems never go into a public issue: see [SECURITY.md](SECURITY.md).

## Development setup

You need Rust (the pinned toolchain in `bus/rust-toolchain.toml` installs itself through rustup), a C
toolchain, `git`, and Node.js for the dashboard.

```sh
# hub and CLI
cd bus
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

# dashboard (only when you change web/)
cd web
npm ci
npm run typecheck
npm run build        # writes bus/ui/, commit the result together with the source change

# harness scripts (only when you change swarm/)
sh swarm/lander-test.sh
```

`sh swarm/factory-demo.sh PORT` runs the whole factory flow end to end against a throwaway hub, which is a
good way to see how the parts fit together.

## Pull requests

* Keep a pull request to one topic, with tests for new behaviour and for fixed bugs.
* CI runs formatting, clippy, the test suite and the dashboard build; it has to pass.
* Describe the problem, the change and how you tested it.
* Do not commit tokens, `tokens.json`, private keys, personal paths or data you may not share.

## Documentation

* `bus/PROTOCOL.md`: the wire protocol.
* `docs/architecture.md`: the control plane (scheduler, leases, roles, landing, availability).
* `docs/factory.md`: the pull-based factory (joining, orders, gates, reviews, test reports).
* `bus/docs/OPERATING.md` and `docs/factory-operating.md`: running a hub.

## Licence

sommelier is MIT licensed (see [LICENSE](LICENSE)). By contributing you agree that your contribution is
licensed under the same terms.
