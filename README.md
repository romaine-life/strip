# strip

What tmux's conversation footer shows, built from the records strip-owner holds: each Claude
window's bottom strip, its card and links panel, its PRs' CI and delivery, follow-ups, reviews,
usage and limits, and the work-package calls behind them. Drawing never waits on a network
request.

Three tools share it:

- **strip-owner** builds each pane's strip from its records and pushes it onto the pane
  (`Model`, `Build`, `WindowStrip`), and files and closes work packages on landing.
- **tmux-strip** draws the panel, runs the hooks on Claude's turns and answers `tmux-strip`
  commands (follow-ups, `set`, checks, reviews).
- **work-item-management** reads and changes work packages through the same calls
  (`ShowWorkPackage`, `SetWorkPackage`, `CommentWorkPackage`, `RelateWorkPackages`, ...), with
  the ticket the strip shows (`Store`, `Ticket`, `TicketName`, `TicketURL`).

A session's work package (`OpenSessionTicket`) goes in the top-level project named for its
repo, unless the session's pane option `@at-claude-project` (`SessionProjectOption`, which
the caller passes it) names a project by identifier or name: at-claude's host sets it on the
pane of a session it opens for a journal, and the entry is filed in that
journal's project, a child of Journals. A name OpenProject doesn't have is an error, never the
repo's project instead ([SES-453](https://openproject.home.romaine.life/wp/SES-453)).
A session at-claude starts from an item in its picker has the pane option
`@at-claude-work-package` (`SessionWorkPackageOption`) naming that work package, which
tmux-strip's hook makes the
session's own in place of filing one; `OpenWork` lists every open work package with its
project, for the picker to list under each repo
([ATC-277](https://openproject.home.romaine.life/wp/ATC-277)). Both are the window's facts,
never its environment's (ATT-55): the hook reads them through the world, or asks its own
at-claude host when it can't reach the world.

`haiku` (`forgejo.romaine.life/romaine-life/strip/haiku`) asks a small model a one-shot question
through the Claude Code running the caller's hook; the strip and tmux-strip use it.

It reaches strip-owner through [strip-protocol](https://forgejo.romaine.life/romaine-life/strip-protocol),
reads transcripts with [transcript](https://forgejo.romaine.life/romaine-life/transcript) and
makes network calls with [netclient](https://forgejo.romaine.life/romaine-life/netclient). It
was agent-tools' `strip` and `haiku` packages until shared packages got repositories of their
own ([AGT-85](https://openproject.home.romaine.life/wp/AGT-85),
[AHT-258](https://openproject.home.romaine.life/wp/AHT-258)).

## Using it

```text
require forgejo.romaine.life/romaine-life/strip v0.1.0
```

```go
import "forgejo.romaine.life/romaine-life/strip"

ticket, open, err := strip.WorkPackageStatus("AHT-258")
```

## Testing

`go test ./...`, on temporary state folders and a strip-owner server run in process; nothing
reaches the live strip, OpenProject or tmux.

## Shipping

A library: the `release-module` topic in
[pipeline-templates](https://forgejo.romaine.life/romaine-life/pipeline-templates)' `fleet.json`
tags each merge that changes the code, and every fleet repository whose `go.mod` requires it
gets a take-up. Forgejo pushes it to its public GitHub copy, which `proxy.golang.org` serves to
builds outside CI.

## Rust

The same package as a Rust crate, in `rust/` beside the Go
([ATT-101](https://openproject.home.romaine.life/wp/ATT-101)): the state's types with the same
JSON, read and written through [gojson](https://forgejo.romaine.life/romaine-life/gojson), so Go
and Rust tools share a conversation's records; the strip's parts byte for byte; the store's
updates through [strip-protocol](https://forgejo.romaine.life/romaine-life/strip-protocol)'s call;
the OpenProject calls; and `haiku`, the Go's `strip/haiku`, as the module `strip::haiku`. The Go
stays until its last Go user has converted.

```toml
strip = { git = "https://forgejo.romaine.life/romaine-life/strip", tag = "<the latest release tag>" }
```

```rust
let (ticket, closed) = strip::work_package_status("AHT-258")?;
let m = strip::Store::new(home, session, "claude").load();
let parts = m.parts(false);
```

`cargo test` runs the Go's tests carried over, on a strip-owner server in the test's own process
(strip-store's crate). The comparison with the Go runs both on the same cases and fails on any
difference it doesn't explain:

```text
mkdir cmp
CMP_DIR=$PWD/cmp go test -run '^TestCompare$' .
CMP_DIR=$PWD/cmp cargo test --lib compare::compare -- --nocapture
```

The store over strip-owner's socket, each way, on scratch stores and sockets under `cmp` (state
folders relative to it, short enough for a socket's path; the client leaves itself no strip-owner
to start):

```text
CMP_DIR=$PWD/cmp CMP_SERVE=gs go test -run '^TestCompareServe$' .        # Go servers, in the background
CMP_DIR=$PWD/cmp CMP_CLIENT=gs cargo test --lib compare::compare_client  # then touch cmp/gs/stop
CMP_DIR=$PWD/cmp CMP_SERVE=rs cargo test --lib compare::compare_serve    # Rust servers, in the background
CMP_DIR=$PWD/cmp CMP_CLIENT=rs go test -run '^TestCompareClient$' .      # then touch cmp/rs/stop
CMP_DIR=$PWD/cmp cargo test --lib compare::compare -- --nocapture        # takes client-go.jsonl in
```

Known differences: a plan step written as `null` in a record (no tool writes one) is written
back as `[]`, read the same either way; `%q` and case-insensitive matching follow Go's
Unicode 15 tables for every character the strip's inputs hold, Rust's newer ones elsewhere; two
OpenProject projects whose names differ only in case keep OpenProject's order, where Go's
unstable sort may swap them; a Haiku run that can't start is worded as Go's `exec` words the
missing program, but not every other start failure byte for byte.
