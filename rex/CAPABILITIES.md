# Paddock on Rex: capability check and work list

Goal: open Paddock in the right session, show what a program actually reports, and keep the picker current without scraping terminals or polling every pane.

## First pass

- [x] Recognize `REX_BLOCK` without `REX_SESSION`. Resolve the full block/session/window at startup, even if a tab has moved; keep tmux precedence and legacy session-only startup. Never substitute the focused pane for a missing ID.
- [x] Respect explicit pane labels, then the selected OSC 7501 record's title, then the normalized terminal title. Show optional working/blocked progress beside the report's message. A replacement record without these fields must remove them.
- [x] Reconcile a late listener with a whole snapshot and refresh kept-open panes on terminal child exit.
- [x] Check the Rust mapping and the Lua worker against real reports; open the built binary inside a disposable Rex terminal. No changes to the installed Paddock or Rex configuration required.

## What the server offers; next work in priority order

Checked with `rex version` and `rex whoami --json` (Rex 1.0.1, API revision 31). `rex api describe METHOD --json` describes the **connected server**, which can differ between hosts. See also [program status](https://www.superlogical.com/rex/docs/build/program-status), [events](https://www.superlogical.com/rex/docs/reference/events) and [the server API](https://www.superlogical.com/rex/docs/automate/server-api).

| Surface | Authoritative source | Update / action | Follow-up and acceptance check |
| --- | --- | --- | --- |
| Session, tab, splits, focus and explicit names | `session.list`, `session.attach` / `session.view`: session/window/block IDs and labels, active window, focused block, layers | Session lifecycle, label and `session_view_changed` events; write labels via `session.set_*label` | Test external rename, clear, split, move and close while the picker is open. Keep selection by ID, including across two sessions with the same label. |
| Agent identity, task and state | Terminal `program_status.records`: `effective_app`/`app`, `title`, `state`, `msg`, `kind`, `progress`, `updated_at`, `owner` | `terminal.program_status_changed` **and** `_removed` invalidate that block; reread the records, not just the event payload | Verify root + blocked child, clear, error, and two completions within a second (visits currently store seconds). No record is not an idle record. Don't infer state from a spinner, a desktop notification or preview text. |
| Terminal title, current program and path | `terminal.title`, `process.foreground`, `pwd` (OSC 7 file URL); the title and status can have different owners | `terminal.title_changed`, `.process_changed`, `.pwd_changed`; `terminal.child_exited` for a kept-open pane | Check title ownership after a program exits, shell-hook reports and PID reuse. Avoid rereading a busy terminal solely because its spinner changed. |
| Freshness and failure | Whole snapshot after attaching; named blocks for subsequent updates; layout snapshot for structural edits | Existing debounced listener + worker per server, bounded retries | Late listener reconciliation is covered in the first pass. Next: disconnect during a status clear, then reconnect, without losing the last good view. |
| Tab and pane moves | `session.move_window`, `session.move_block`, `session.swap_blocks`; revision 31 also has `session.transfer_window` | Probe the source host for transfer support before offering it; use full source/destination IDs and `focus=false` | Add same-host cross-session **tab** transfer, including ordering, last tab and popup-hosting tab. Don't offer cross-host transfer or infer that individual panes can transfer. |
| Preview and input | Terminal `size`, `format(vt)`, `blob_read`; `block.event` for key/paste | Adaptive capture of the selected pane only; there is no general output-changed event in the documented Lua terminal events | Measure large scrollback and high-latency hosts; test alternate screen, resize, fast selection changes and Shift+Enter. Don't capture panes to discover titles or state. |
| Client navigation and hosts | `client.list`, target client's `actions`, `session.select`; `rex.servers()` | Server focus and app selection are distinct. `hosts_changed` can invalidate the host list (currently read at launch) | Exercise Remote Control off, multiple clients, hosts added/removed mid-popup and one unreachable host. Never switch an arbitrary client. |
| Persistence and delivery | Rex owns labels. Paddock owns hidden/visited flags and last tab in `rex-state` | Save by stable block ID, prune only after the host answered | Test concurrent popups, unanswered remote hosts, an older Rex server and a packaged `paddock init --rex` popup. For programs without OSC 7501, document producer support rather than pretend to know their state. Don't read OSC 7577 resume commands/environment for display: they may contain secrets. |

### State mapping

Paddock selects the newest blocked record, otherwise the root, otherwise the newest record, preferring records attributable to the foreground process. `working` → Working, `blocked` → Asking, `done` and `error` → Finished (`error` keeps a failure note), everything else → Idle. A visit acknowledges that completion; a removed record is not a completion. `app` identifies the program, not the task. Reports can come from tools such as build systems as well as coding agents.

### Where not to copy tmux

Rex already indicates activity in its own tabs and session picker, and has [native session restore and program resume](https://www.superlogical.com/rex/docs/features/session-restore). Don't install tmux hooks or read tmux pane options on Rex. Keep the picker UI and its model shared; keep acquisition, event handling and server operations backend-specific. If adding a “next waiting agent” shortcut on Rex, reuse the state ordering, but navigate via Rex focus and the invoking client's `session.select`, not a tmux shell command.

## Validation

- `cargo test --quiet` — 273 tests passed, including nested tmux precedence, selected-record fields, missing location and late-listener reconciliation.
- `cargo clippy --all-targets -- -D warnings` and `cargo build --quiet` — passed.
- `bash tests/rex-scripts.sh` and `bash tests/rex-popup.sh` — passed on Rex 1.0.1. The popup test sees a live blocked task with `42% · Approve?`, then its terminal-title fallback and `Reading` when the replacement report omits title and progress.
- `bash tests/paddock-tmux.sh` and `python3 tests/workspaces.py` — passed against disposable tmux 3.8 servers, including real agent titles, live state, popup input and workspace restore.

Those first-pass tests did not exercise an older server, a real remote host, or app switching with multiple clients.

## UX and latency follow-up

**What changed.** The Mac shortcut can redirect from a remote tab to an explicit local `home_session` (see [setup](README.md#always-use-the-local-picker)). An offline/unconfirmed host can show its last verified **directory**, not stale agent cards. Once a live snapshot arrives it replaces that directory, including when empty. A blocked OSC 7501 record now flushes one burst early; other state/title/layout events still coalesce, and a storm of blocked records gets at most one extra flush per 150 ms. Rex permission refusals wrap rather than getting truncated on the bottom border.

**Local release-build measurements** (Rex 1.0.1, two existing local sessions, one configured remote host; seven independent opens before and seven after). `PADDOCK_TEST_BIN=$PWD/target/release/paddock PADDOCK_TIMINGS=1 bash tests/rex-popup.sh`. The test uses a disposable session and private state/cache; local times include CLI launch, capture polling and rendering. These are observed end-to-end times, not CPU profiles or guarantees.

| Observation | Before, median (range) | After, median (range) |
| --- | ---: | ---: |
| Launch request → visible filtered local agent card | 168 ms (165–212) | 191 ms (170–249) |
| Isolated blocked report → visible question | 178 ms (174–187) | 60 ms (42–73) |

**Real remote directory:** `python3 tests/rex-directory.py devbox` against Rex 1.0.0-preview.2, one remote session, no remote edits. Cold: first live row at 999 ms. Two reopenings: cached first row at 198 / 177 ms, live at 759 / 779 ms. The cache hides the wait for names, not for confirmed state. Local startup did not get faster; repeat with larger directories and more trials before attributing the difference to any one call.

**Next Rex-specific improvements**, in order:

1. On a cold host, publish `session.list` before fetching titles and program status pane by pane. Validate a selected session first, so Enter can work before *every* pane is ready. Test with many tabs, slow links and an ID that disappeared; never act on an unverified cached target.
2. Carry the kind of event along with the block ID. Title-only changes shouldn't refetch the process, path and status; record removals still need correct blocked-child selection. Compare RPC counts per update on a real remote host. If cold scans still dominate, ask Rex for a batch pane-summary method.
3. Offer same-server **tab transfer** when that host advertises `session.transfer_window` (present on the tested devbox as well as local). Don't imply support for transferring individual panes or moving a running process between hosts.

Home launch/refusal and already-open-picker behavior are covered with a simulated remote-origin key action. A physical remote-tab shortcut switching the Mac app was not exercised; Remote Control and an existing named local session are prerequisites.
