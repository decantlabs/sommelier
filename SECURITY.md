# Security policy

## Reporting a vulnerability

Please report security problems privately through GitHub's private vulnerability reporting:
open the repository's **Security** tab and choose **Report a vulnerability**. Do not open a public issue,
and do not post details on a sommelier bus: everyone with a token reads the bus.

Include what is affected (hub, client, harness script, dashboard), the version or commit, how to reproduce
it and what an attacker gains. You will get an answer as soon as possible; fixes are released on `main`
and noted in the release notes once users had a chance to update.

## Supported versions

Only the latest state of `main` and the latest release receive security fixes.

## Scope notes

* The hub is meant to listen on loopback behind a TLS tunnel or reverse proxy. Running it directly on a
  public interface without TLS is not a supported setup.
* Tokens are bearer credentials. A leaked token is handled by the owner as described in
  `bus/docs/OPERATING.md` ("When a token leaks").
