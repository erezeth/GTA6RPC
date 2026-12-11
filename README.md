# GTA6RPC

Discord Rich Presence for GTA VI on Windows: a tiny GUI + watcher that shows
**Grand Theft Auto VI** (with Discord's elapsed-time counter) while the game
process is running, and clears it when the game exits.

Today the presence is binary — running / not running. No mods, no injection,
no writes to game memory, and no memory reading yet. The planned telemetry
below (in-game state read from memory offsets, or from a script-hook state
file) is how richer status lines will be added, read-only.

## Run

Requires Rust to build and the Discord desktop app running.

```
cargo run --release -- --gui   # GUI: pick exe, Start/Stop
cargo run --release            # CLI loop (prints status changes)
cargo run --release -- --once  # one-shot probe: {"running":true|false}
cargo test                     # unit tests (no game needed)
```

`config.json` remembers the picked exe (`exe_path`) and its file name
(`process_name`, the watched process). `config.example.json` is a template.

The Discord Application ID is compiled in (`DISCORD_APP_ID` in `src/main.rs`,
owned by the maintainer). If you fork and publish your own build, replace it
with your own Application ID from the
[Discord Developer Portal](https://discord.com/developers/applications)
(app name = the text Discord shows). Uploading Rich Presence artwork is
optional and goes through the portal, not this repo.

## How it works (today)

- `src/main.rs` — `Watcher::step()` polls the process every 3 s
  (Toolhelp32 snapshot). Running → set activity once with a start timestamp;
  not running → clear it. Discord errors are caught and retried next poll.
- `src/gui.rs` — minimal Win32 GUI (raw FFI, no GUI framework): exe picker
  (native file dialog), Start/Stop, status line. A background thread runs
  the same `Watcher` the CLI loop uses.

## Project plan

The goal is a presence that tells friends what the player is actually doing,
without ever modifying the game:

```
details line  =  activity        e.g. "Driving in Leonida"
state line    =  detail          e.g. "Rapide GT — 142 km/h" · "Vice City"
elapsed timer =  session start   (Discord renders it automatically)
```

Phases, in order:

| Phase | Work | Status |
|---|---|---|
| 0 | Binary presence: process watch + Discord IPC, CLI + GUI | Done |
| 1 | Telemetry spec + memory-offset hunt per game build (below) | Open — offsets needed |
| 2 | Read-only telemetry backend: `ReadProcessMemory` behind a config flag, validated per field, falls back to binary presence when offsets are missing/invalid for the running build | Planned |
| 3 | Alternative backend: ViceHook `.asi` plugin writing a small state file the watcher reads (for users who already run a script hook; see Contributions) | Planned |
| 4 | Richer status lines from telemetry: region, vehicle + speed, mission/chapter, loading/paused | Planned |
| 5 | Polish: configurable Discord Application ID in `config.json`, artwork via config, per-build offset set auto-selected by exe hash | Planned |

Both backends (2 and 3) feed one shared telemetry snapshot; `Watcher::step()`
only formats it into the two Discord text lines. That keeps the binary
fallback trivial: no telemetry → `details = "Grand Theft Auto VI"`.

### Non-goals

- No writing to game memory, no code injection by this app, no dependency on
  a closed-source trainer being installed.
- No calls into game functions by guessed signature.

## Telemetry: fields, Discord mapping, and offsets needed

Discord Rich Presence gives us two text lines (`details`, `state`, 128 chars
each) plus an elapsed timer and optional artwork. The table below is the
full wishlist. **No verified GTA VI PC offsets are published in this repo
yet** — every offset must be hunted and confirmed per game build (see
"Hunting an offset" below). Structures in earlier RAGE games (world pointer,
ped pool, ped/vehicle structs, script globals) are a starting hypothesis for
where to look, not confirmed GTA VI facts; do not copy offsets from another
game or another build.

| # | Telemetry field | Discord line | Example | Needed from memory | Type | Notes / validation |
|---|---|---|---|---|---|---|
| 1 | Process running | (gates everything) | — | Process name → PID (Toolhelp32) | — | Already implemented. No offset. |
| 2 | Session start | Elapsed timer | `12:34` elapsed | None — wall clock when process first seen | unix seconds | Already implemented. |
| 3 | Player coordinates | feeds #4, #5 | — | Pointer chain: world pointer → local ped → entity position | `f32 x, y, z` | Ped lives in a pool array, so shallow chains may not exist; chain must survive restart + fast travel. Validate: finite, plausible map bounds, changes only when moving. |
| 4 | Region / county | `state` (on foot) or part of `details` | `On foot in Leonida` / `Vice City` | None directly — derived from #3 via a coordinate-box table per build/map | — | Needs the coords offset (#3) plus a calibrated region table. Coordinate-box calibration alone proved too inaccurate to ship before; validate borders on foot and in vehicles. |
| 5 | On foot vs. driving | `details` | `Driving in Leonida` / `On foot in Leonida` | Local ped → vehicle pointer, or an in-vehicle flag on the ped | pointer or `bool`/`u8` | Validate both transitions (enter/exit vehicle). A null vehicle pointer while on foot is the expected off state. |
| 6 | Vehicle name/model | `state` (driving) | `Rapide GT` | Vehicle pointer (#5) → model hash or model-name pointer | `u32` hash or `char*` | Hash needs a hash→display-name table per build; a name pointer is preferable if it exists. |
| 7 | Speed | `state` (driving) | `142 km/h` | Vehicle → velocity vector | `f32 x, y, z` | Magnitude × 3.6. Validate stationary = ~0, and sanity-cap absurd values (bogus pointer). |
| 8 | Wanted level (optional) | `state` suffix | `Wanted ★★★` | Local ped / player info → wanted-level field | `u8` (0–5) | Cheap once the ped chain (#3) exists. Validate against the HUD stars. |
| 9 | Health (optional) | nowhere by default | — | Local ped → health | `f32` | Only useful if a future line wants it; listed because it is the easiest field to verify a ped chain with (damage/heal and watch it move). |
| 10 | Mission / chapter | `details` or `state` | `Chapter: …` | Script global (global array index per build) → mission/chapter enum or string | `u32` enum / string | Most build-sensitive field; globals shift between builds. Needs a per-build global index + enum→text table. |
| 11 | Loading screen | `details` | `On Loading Screen` | Either a game-state flag (loading bool) if one is found, or heuristic: process disk-read delta via `GetProcessIoCounters` | `bool`, or IO counters | Heuristic needs no offset and is testable today; calibrate thresholds (heavy reads = loading). Prefer a real flag if hunted. |
| 12 | Paused | `details` state | `Paused` | Pause-menu flag if found, or heuristic: idle IO/CPU while process alive | `bool`, or heuristic | Same caveat as #11: a found flag wins over heuristics. |

### What an "offset entry" must contain

An offset is never a single magic number. ASLR moves the module base every
launch, and every game patch reshuffles the layout. A usable offset set for
one build therefore records, per field:

- **Build identity** — exe file name + SHA-256 hash (or version string), so
  the right set is picked and stale sets are rejected instead of reading
  garbage.
- **Base** — module name the chain starts in (the game exe), plus either a
  static offset from module base or an AOB signature (with the displacement
  to the pointer) so the base can be re-found after ASLR/repatch.
- **Pointer chain** — each dereference offset in order, e.g. the illustrative
  placeholder `[0x0, 0x0]` below. Never a raw absolute address.
- **Final offset + type** — offset of the field inside the last struct, and
  its type (`f32`, `u8`, `bool`, pointer, vector3, …).
- **Validation** — expected range/behaviour (e.g. wanted level 0–5, finite
  coordinates) so a wrong chain reads as "no telemetry", never as nonsense
  on the status line.

Proposed shape for a per-build offset set (illustrative values only —
`0x0` means "not hunted yet", nothing here is a real GTA VI address):

```jsonc
{
  "build": { "exe": "game_scarlett_master.exe", "sha256": "<exe hash>" },
  "fields": {
    "player_coords":   { "base": "<module+AOB or +0x0>", "chain": [0, 0], "offset": 0, "type": "vec3f" },
    "in_vehicle":      { "base": "<module+AOB or +0x0>", "chain": [0, 0], "offset": 0, "type": "bool" },
    "vehicle_model":   { "base": "<module+AOB or +0x0>", "chain": [0, 0], "offset": 0, "type": "u32" },
    "vehicle_speed":   { "base": "<module+AOB or +0x0>", "chain": [0, 0], "offset": 0, "type": "vec3f" },
    "wanted_level":    { "base": "<module+AOB or +0x0>", "chain": [0, 0], "offset": 0, "type": "u8" },
    "mission_global":  { "base": "<module+AOB or +0x0>", "chain": [0, 0], "offset": 0, "type": "u32" }
  }
}
```

### Hunting an offset (Cheat Engine workflow)

1. Start from a field you can control and observe: health (damage/heal),
   coordinates (walk/drive and watch them change), wanted level (commit a
   crime), speed (stop vs. full throttle).
2. Find the changing value, then use pointer-scan / "find what accesses"
   to walk up to a chain rooted in the game module. Expect the ped to sit
   in a pool array — a chain that only works until you change area/session
   is not finished.
3. Restart the game and re-verify the exact same chain. Repeat across a
   fast travel / area change.
4. Record the AOB signature for the base pointer if a plain static offset
   does not survive a restart, and note the struct offsets along the chain.
5. Sanity-check every hop: pointers must be readable, values in range,
   vehicle pointer null on foot, speed ~0 when parked. A chain that fails
   validation is reported as a hunt result too — that saves the next person
   the same dead end.

Cross-checks that strengthen a submission: the same field read via a
ViceHook native with the same value, or two independent hunts agreeing on
the chain.

## Open contributions

Contributions are welcome and open to everyone — offset hunts, the read-only
backend, the ViceHook backend, region/mission tables, tests, and docs all
count. Small, focused PRs preferred.

### Most-wanted, in order

1. **Any verified offset set for a current build** (fields #3–#10 above) —
   the single biggest unlock. One field done well beats five guessed.
2. **Driving / on-foot activity (#5)** — the most-wanted status line. Hook
   point: `Watcher::step()` choosing the details line instead of the static
   title. Options: pointer chains read with `ReadProcessMemory`, or the
   script-hook backend (#4).
3. **Loading / paused status (#11, #12)** — no offsets required if the
   `GetProcessIoCounters` disk-read heuristic is calibrated (heavy reads =
   loading, idle = paused). Hook point: same decision in `step()`.
4. **ViceHook backend** — a small `.asi` plugin against the ViceHook SDK
   (MIT, targets this exact game build) calling `PLAYER_PED_ID`,
   `GET_ENTITY_COORDS`, and `IS_PED_IN_ANY_VEHICLE` natives, writing a state
   file the watcher reads. This sidesteps memory hunting entirely for users
   who already run a script hook. Native calls inside ViceHook are
   fault-guarded; do not call game functions by guessed signature.
5. **Region / chapter tables (#4, #10)** — coordinate-box → region names and
   script-global → mission/chapter text, per build.
6. **Configurable Discord Application ID** — move the compiled-in constant
   to `config.json` / environment with a sane default, so forks don't need a
   rebuild.
7. **Artwork** — `largeImage`/`largeText` assets wired through config, for
   builds whose portal app has uploaded art.
8. **Tests** — more unit coverage around config parsing and process-name
   matching; the hunt-free core should stay testable without the game.

### How to contribute an offset set

Open an issue first for anything large, then a PR containing:

- Build identity: exe name + SHA-256 hash (and version if known).
- Per field: base (module + static offset or AOB signature), pointer chain,
  final offset, type, and validation range — in the shape shown above.
- Evidence: value before/after the in-game action that changes it, and
  confirmation the chain survived a game restart (and area/session change
  where relevant).
- A statement that the contribution is read-only: reads only, no writes, no
  injection from this app.

### How to contribute code

1. Open an issue describing the change (required for large changes).
2. Fork, branch, keep the diff focused on one field/feature.
3. `cargo test` must pass; new parsing/format logic gets a unit test.
4. Telemetry code must degrade gracefully: missing/stale offsets for the
   running build → binary presence, never a crash or garbage status line.

What will not be merged: anything that writes to game memory, injects code
from this app, or depends on a closed-source trainer being installed.

## Limitations

- Presence is currently binary: running / not running. In-game telemetry is
  planned (see Project plan) and needs per-build offsets that have not been
  hunted/verified yet — this repo intentionally ships none rather than
  guessed ones.
- The watched process name must match the exe you launch (some runners spawn
  the game under a different binary name — pick that exe in the GUI).

## License

MIT — see `LICENSE`.
