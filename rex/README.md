# paddock on Rex

paddock also runs on a [Rex](https://www.superlogical.com/rex) server, in a
floating pane: the same fuzzy finder over sessions, tabs and panes, and the
agents grouped by state. Agent state is Rex's own program status (OSC 7501),
so agent-status.tmux isn't needed: Claude Code and pi already report it. Each
agent card also shows the status message: what the agent is doing, why it
waits ("Allow edit to main.rs?"), or what failed. A failed agent is
finished, its note saying how ("failed: …"); a finished one turns idle once
paddock has taken you to it, or to its tab or session, until it reports
something new. A sub-task that waits on you (a program's blocked record
under one that works on) shows as the agent's wait.

## Setup

```sh
paddock init --rex
```

installs the action, `paddock.lua`, beside Rex's `init.lua` (usually
`~/.config/rex/`), made for that paddock binary, and prints the lines to add
to `init.lua` unless it loads it already. Run it again after upgrading
paddock: the popup says so when the two don't match. In `init.lua`:

```lua
local paddock = dofile("/Users/you/.config/rex/paddock.lua")
paddock.setup{
  key = "cmd+shift+a",
  -- bin = "/path/to/paddock",   -- default: the one paddock init --rex ran
  -- home_session = "work",      -- from a remote tab, open in this local session
  -- tab = "agents",              -- default: the tab it was last closed on
  -- bounds = { 0.1, 0.08, 0.8, 0.84 },
  -- colors = { accent = "#e0af68", working = "#7aa2f7" },
  -- icons = "nerd",
  -- theme = { background = "#1a1b26" },   -- the floating terminal's colours
}
```

`bin` is a path or a name on the PATH; a colour paddock can't read is said
when the popup opens, not left as it was. From a checkout, `dofile` its
`rex/paddock.lua` instead (no version check).
Then `rex config check` and `rex config reload`. The action is also in the
command palette as "paddock: Sessions and Agents". Run in a Rex terminal
outside tmux, a bare `paddock` uses Rex too.

The keys are tmux's (see [Use](../README.md#use)): `ctrl-a` opens the
selected row's menu, with everything you can do with it, and `Esc` clears
the filter before it closes.

An agent's title is its pane's explicit label first, then the selected
program-status record's `title`, then the terminal title (with spinner
removed). A blocked child's task title and message thus describe the same
wait. A working or blocked report with `progress` shows the percentage
alongside its message; a later report without it clears the percentage.
A pane without a program-status record is still listed in Sessions, but
Paddock doesn't guess its state from its screen or title.

Rex identifies the popup by `REX_BLOCK`. Paddock asks `rex whoami --json`
for the session and tab containing that block, not the one the app has in
focus. A bare `paddock` inside nested tmux still uses tmux.

A tab without a name is named after its focused pane: an agent's title, else
the program running there, as tmux names a window.

To jump to another session with **Enter**, turn on **Remote Control** on the
Mac running Rex: **Rex → Settings → General → Client Info**. This applies
even to local sessions: paddock asks the app to show the selected session.
Rex's own `Cmd+K` picker does not need that permission.

## Always use the local picker

By default a floating pane runs on the host of the Rex session you open it
from. A remote host may not know your Mac or any of its other hosts.

To keep **the same shortcut** from a remote tab, add `home_session = "work"`
to `paddock.setup` on your Mac, substituting an existing, unambiguous local
session label (or full session ID from `rex ls --json`). Run `rex config check`
and `rex config reload`. Local tabs still open Paddock in place. From a remote
tab, the action switches the invoking app to the home session and opens the
picker there, using the Mac's binary, host list and cache. This **changes
the visible session**; Esc leaves you at home, not back on the remote. It
requires Remote Control. Missing or ambiguous home sessions, and a picker
already open in the home tab, are reported rather than silently choosing
another session or taking over another client's picker. No reverse host
entry, remote install, or SSH copy is required.

Alternatively, in **Rex → Settings → Interface → Quick Terminal**, set
**Host → This Mac**. Summon the Quick Terminal and run `paddock` there (or
use your Paddock key in that terminal). That is Rex's native local terminal,
not a change to how the ordinary Paddock binding targets a tab.

## Remote hosts

Sessions on the other Rex servers your app connects to (`rex hosts`) are
listed too, marked `@host` (their agents' cards too), with their paths shown
as `host:/path`; typing the host's name filters to them. Each host has its own worker and listener
(`rex -S host …`), so a slow or offline host never holds up the popup: its
sessions and previews show the latest that arrived. On reopening, an entry
marked `· cached` is only a session name, not a live tab or agent. It can be
searched but not opened or edited until a snapshot validates the host.
Paddock stores only IDs and names for known hosts, in private files under
`$XDG_CACHE_HOME/paddock/rex-hosts` (default `~/.cache`). Entries older than
a day are ignored; no preview text, paths or agent messages are cached. A host that is away is
tried again every 30 seconds while paddock is open, and shows up when it
answers; one failed snapshot keeps its sessions, a second (after a restart)
drops them. While a server fails, the status line says which and why. Edits on a host's sessions go to that host; moving tabs or panes
between hosts isn't possible. In a host's session, the popup runs paddock on
that host: `bin` if it is there, else the `paddock` on its PATH, whatever
its version.

## How it works

| File | Role |
| --- | --- |
| `paddock.lua` | The action: opens `paddock --rex …` in a floating layer |
| `snapshot.lua` | Every session, tab and terminal pane with its program status, as Rex reports them |
| `worker.lua` | One `rex do` for the popup's lifetime, answering paddock's JSON requests (snapshot, preview, edits, jump) line by line |
| `events.lua` | A `rex do --all` listener that prints one line per burst of changes (`rex.after`), naming the panes that changed and saying whether the layout did, which paddock answers with a new snapshot of that much |

`src/backend/rex.rs` drives them and turns Rex's data into paddock's model;
`src/backend/tmux/` is the tmux side of the same `Backend` trait.

Every server, the one paddock runs on too, is served by a thread of its own,
so the popup never waits for Rex to move the selection or draw: snapshots
are taken there when the listener says something changed, and the preview's
captures run there one at a time, the latest wins, waking the popup when
they land. A quiet pane is captured about four times a second, a pane with a
long scrollback (tens of milliseconds a capture) about once every 40
captures' time, 3 seconds at most: Rex builds the whole scrollback for each
capture, and tells no one when a pane prints. An edit waits for its server, then for a fresh snapshot, so
what paddock shows next includes it (a held ⇧↓ moves a tab step by step).
A worker or listener that fails or ends is started again, after a second
on paddock's own server; while one fails, the status line says why (what it
wrote to stderr, or the error it answered). A listener writes a line every
ten seconds, so one left behind by a paddock that was killed ends then. A failed
capture keeps the preview's last screen and is tried again shortly.

Agents animate their titles several times a second; `events.lua` counts a
title change only when what paddock shows of it changes (the spinner in
front is ignored), so an animating agent costs no snapshots. When only
panes' state, title or folder changed, the listener names them and the
worker reads just those again. A new session, tab or layout reads the
sessions and tabs again (a call each) and keeps the panes as last read, so
only new panes cost their calls: over a network a pane is a tenth of a
second, a session's layout as much. Everything is read when a worker starts, or a listener (once
it says it listens, so nothing falls between the two), and when a pane changed
that no event names; that read of a far host with many panes can take a while
(a minute at most), its sessions showing when it is done, and an edit or a
jump there meanwhile says so instead of waiting. News that comes within three
snapshots' time of the last waits for it (a second at most), so many busy
agents on a big server cost it about a quarter of its time.

A title you give an agent is its pane's Rex label, so Rex shows it too;
clearing it goes back to Rex's default label. Hidden agents, when paddock
last took you to each pane, and the last tab have no place in Rex: they are
kept in `$XDG_STATE_HOME/paddock/rex-state` (default `~/.local/state`). A
closed pane's lines go once its server has answered without it.

`rex do rex/snapshot.lua --json [skip=BLOCK_ID]` prints the snapshot on its
own, for debugging (skip leaves out a block). `bash tests/rex-scripts.sh` runs the worker and the listener
against a running Rex server, in a session of its own that it kills when
done (`cargo test` covers what paddock makes of them, with a scripted `rex`).
After `cargo build`, `bash tests/rex-popup.sh` checks that the bare binary
opens in a block-only Rex environment and that a live status update changes
the title and note on screen. It needs `jq`, `perl` and a running server.

## Not on Rex

- Paddock currently offers only within-session tab and pane moves (`⇧↓`
  stops at the last tab). Newer Rex servers also support transferring a
  whole tab between sessions; Paddock does not yet expose that operation.
  See the [Rex capability map and work list](CAPABILITIES.md).
- The status-bar dots: Rex shows agent state in its tabs and session picker.
