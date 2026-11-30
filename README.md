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
