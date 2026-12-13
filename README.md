# GTA6RPC

Discord Rich Presence for GTA VI on Windows. Pick the game exe, press Start, and Discord shows **Grand Theft Auto VI** with an elapsed timer while the game is running. The presence clears itself when the game exits.

With the optional telemetry plugin installed, the presence also shows driving/on foot, speed, loading, and paused states. Without it, presence stays binary. GTA6RPC itself never needs ViceHook.

## Features

Today:

- **Elapsed timer:** Discord shows how long the current session has been running.
- **Automatic clear:** presence disappears when the game process exits.
- **Small GUI and CLI:** same watcher behind both, see Run below.
- **No game files touched by this tool:** it only checks whether the process exists and reads a small telemetry file. It does not read or write game memory, and it does not inject anything. The optional plugin is installed by the user separately.
- **Telemetry plugin (optional):** a small ViceHook `.asi` plugin writes the current state once a second. Details become "Driving in Leonida" (state: speed in km/h, or "Parked"), "On foot in Leonida", "Loading...", or "Game paused". Region and mission/chapter detection are not implemented yet.

Planned, once hunted and verified per game build:

- **Region:** derived from player coordinates through a coordinate box table.
- **Vehicle name:** no display-name native exists in the SDK yet.
- **Mission or chapter:** via the story flow, needs a node-to-chapter table.

## Screenshots

<div align="center">
<img width="288" height="124" alt="Screenshot 2026-12-12 201819" src="https://github.com/user-attachments/assets/4efe720b-34b5-46b0-b695-f9e6dd06f03b" />
<img width="283" height="127" alt="Screenshot 2026-12-12 201921" src="https://github.com/user-attachments/assets/ad46c53d-3037-42c9-a5bc-14ffac9a4917" />
<img width="279" height="130" alt="Screenshot 2026-12-12 201933" src="https://github.com/user-attachments/assets/000d0aa2-5a96-4948-8de0-8d0f4902a084" />
</div>


## How it works

- **Process watch.** `Watcher::step()` in `src/main.rs` polls every 3 seconds using a Toolhelp32 snapshot. If the exe you picked is running, it sets the Discord activity once with a start timestamp. If not, it clears the activity. Discord errors are caught and retried on the next poll.
- **GUI.** `src/gui.rs` is a minimal Win32 window written with raw FFI. No GUI framework. It has an exe picker (native file dialog), Start/Stop buttons and a status line. A background thread runs the same `Watcher` as the CLI.
- **Telemetry.** The optional plugin writes a small text file once a second (state token plus speed). `Watcher::step()` reads it when fresh and formats it into the Discord text lines (`details` and `state`, 128 characters each). If telemetry is missing, stale, or not detected, presence falls back to the plain binary state — or "Game paused" when fresh telemetry was seen before and then stopped.

## Requirements

- Windows 10 or 11.
- Rust, to build from source.
- The Discord desktop app running, with *User Settings, Activity Privacy, Share my detected activity* turned on. The presence will not show without it.
- Your own copy of the game. No game files are included here.

## Run

There are no release downloads yet. Build from source:

```
cargo run --release            GUI (default), pick exe, Start/Stop
cargo run --release -- --cli   CLI loop, prints status changes
cargo run --release -- --once  One shot probe, prints {"running":true|false}
cargo test                     Unit tests, no game needed
```

`config.json` sits beside the exe in releases. While developing, a `config.json` in the repo root is used when none sits beside the built exe. The GUI writes the exe you pick there (`exe_path`) plus its file name (`process_name`, the process actually watched). `config.example.json` is a template if you want to write it by hand.

### Telemetry plugin (optional)

Rich telemetry **requires [ViceHook](https://github.com/0x000NULL/vicehook)** (0.6.1 is the tested version). `telemetry.asi` links against ViceHook's exports, so it will not load under any other script hook, or with no script hook at all. ViceHook itself targets the GTA VI Xbox build v1.0.2.1 running under a layer such as VIctory, larp, or darner. GTA6RPC.exe does not need ViceHook for binary presence.

Install: copy `ViceHook.dll`, `ViceMenu.asi`, and `telemetry.asi` into your layer's mods folder (for example `%LOCALAPPDATA%\victory\mods`, `<exe folder>\mods` for larp/vodka builds, or the darner mods folder), then start the game as usual. The plugin writes `telemetry.txt` in that same folder once a second. GTA6RPC searches the exe folder's `mods`, darner folders, and the victory folder (in that order), unless `telemetry_path` is set explicitly. The GUI shows whether telemetry was not detected, is installed, or is live.

Available telemetry while the plugin is active:

| Discord shows | Meaning |
|---|---|
| `Driving in Leonida` + speed state (`87 km/h`, or `Parked`) | Player is in a vehicle; speed is estimated from coordinate delta |
| `On foot in Leonida` | Player is on foot |
| `Loading...` | Loading screen active, or the first 120 seconds after game detection before first telemetry arrives |
| `Game paused` | The telemetry file stopped updating while the game runs. Inferred, not read from a native: a dead plugin also lands here |
| `Grand Theft Auto VI` (plain) | No plugin telemetry. Binary presence only |

Not available yet: region/city names, vehicle names, mission or chapter. See the planned telemetry section below.

### Release zip

Close any running GTA6RPC, then run `powershell tools\package.ps1`. It builds the exe and the plugin and writes `dist\GTA6RPC-<version>-win64.zip` containing `GTA6RPC.exe`, `telemetry.asi`, `config.example.json`, and `INSTALL.txt`. ViceHook itself is not bundled; download it from the link above.

Or skip the manual upload: push this repo to GitHub and run the **Release** workflow from the Actions tab (`workflow_dispatch`, optional version override, defaults to `Cargo.toml`). It builds both binaries, downloads the ViceHook SDK from upstream, zips in the same layout, and creates the release with notes generated from `release.md`.

The watched process name must be the exe that really runs the game. Some launchers spawn the game under a different binary name, so pick that exe in the GUI.

### Discord Application ID

The ID is compiled in (`DISCORD_APP_ID` in `src/main.rs`) and belongs to the maintainer. If you publish your own build, replace it with your own ID from the [Discord Developer Portal](https://discord.com/developers/applications). The app name you set there is the text Discord shows. Rich Presence artwork is also uploaded there, not in this repo. Both are still wanted as config options, see Contributing below.

## Configuration

`config.json` holds these keys:

| Key | Default | Meaning |
|---|---|---|
| `exe_path` | empty | Full path to the game exe you picked |
| `process_name` | `game_scarlett_master.exe` | File name of the process to watch |
| `telemetry_path` | empty | Explicit path to `telemetry.txt`. Empty means auto-search the mods folders |
| `minimize_to_tray` | true | Closing the GUI hides it to the tray icon instead of quitting. Double-click the tray icon (or its Open menu) to restore; Exit quits |

A config key for the Discord Application ID (`client_id`) is planned, with the compiled in value as the default, so forks would not need a rebuild. It does not exist yet.

## Planned telemetry and offsets needed

Discord gives us two text lines plus the elapsed timer. The table below is the full wanted list. For an example of the end result, see [BloodborneRPC](https://github.com/erezeth/BloodborneRPC): a companion that reads game telemetry (current area, boss, player stats) read only and shows it on Discord. That is the kind of status this table aims for, with GTA VI fields instead. **No verified GTA VI PC offsets are published in this repo yet.** Every offset has to be hunted and confirmed for a specific game build. Layouts from earlier RAGE games are a place to start looking, not facts about this game, so do not copy offsets from another game or another build.

| Field | Discord line | What has to come from memory | Type |
|---|---|---|---|
| Process running | gates everything | Process name to PID, Toolhelp32 | none, done already |
| Session start | elapsed timer | none, wall clock when the process was first seen | unix seconds, done already |
| Player coordinates | feeds region and driving | pointer chain: world pointer, local ped, entity position | `f32 x, y, z` |
| Region or county | `state`, or part of `details` | none directly. Derived from coordinates through a coordinate box table per build | table lookup |
| On foot vs driving | `details` | local ped to vehicle pointer, or an in vehicle flag on the ped | pointer, or `bool`/`u8` |
| Vehicle name | `state` while driving | vehicle pointer to model hash, or to a model name string | `u32` hash, or `char*` |
| Speed | `state` while driving | vehicle to velocity vector, magnitude times 3.6 | `f32 x, y, z` |
| Wanted level, optional | suffix on `state` | local ped or player info to wanted level field | `u8`, range 0 to 5 |
| Health, optional | not shown by default | local ped to health. Easy way to check a ped chain works | `f32` |
| Mission or chapter | `details` or `state` | script global, index per build, to a mission enum or string | `u32` or string |
| Loading screen | `details` | a loading flag if one is found, or disk read delta via `GetProcessIoCounters` | `bool`, or IO counters |
| Paused | `details` | a pause flag if one is found, or idle IO and CPU while the process lives | `bool`, or heuristic |

### What one offset entry has to record

A single number is never enough. ASLR moves the module base on every launch and every game patch reshuffles the layout, so each field needs:

- **Build:** exe name and SHA256 hash (version string if known), so the right set is picked and a stale set gets rejected instead of reading garbage.
- **Base:** module the chain starts in, plus a static offset from module base or an AOB signature for finding the base again.
- **Pointer chain:** every dereference offset in order. Never a raw absolute address.
- **Final offset and type:** offset inside the last struct, and the field type.
- **Validation:** expected range or behaviour (wanted level 0 to 5, finite coordinates, vehicle pointer null on foot, speed near 0 when parked), so a wrong chain reads as "no telemetry" instead of nonsense on your profile.

Illustrative shape only. `0x0` means not hunted yet, and nothing below is a real GTA VI address:

```jsonc
{
  "build": { "exe": "game_scarlett_master.exe", "sha256": "<exe hash>" },
  "fields": {
    "player_coords":  { "base": "<module+AOB or +0x0>", "chain": [0, 0], "offset": 0, "type": "vec3f" },
    "in_vehicle":     { "base": "<module+AOB or +0x0>", "chain": [0, 0], "offset": 0, "type": "bool" },
    "vehicle_model":  { "base": "<module+AOB or +0x0>", "chain": [0, 0], "offset": 0, "type": "u32" },
    "vehicle_speed":  { "base": "<module+AOB or +0x0>", "chain": [0, 0], "offset": 0, "type": "vec3f" },
    "wanted_level":   { "base": "<module+AOB or +0x0>", "chain": [0, 0], "offset": 0, "type": "u8" },
    "mission_global": { "base": "<module+AOB or +0x0>", "chain": [0, 0], "offset": 0, "type": "u32" }
  }
}
```

### Hunting an offset with Cheat Engine

1. Start from something you can change and watch: health (take damage, heal), coordinates (walk around), wanted level (commit a crime), speed (parked vs full throttle).
2. Find the changing value, then pointer scan or "find what accesses this" up to a chain rooted in the game module. Expect the ped to live in a pool array, so a chain that breaks when you change area or session is not finished.
3. Restart the game and check the same chain again. Repeat after a fast travel or area change.
4. If a static offset does not survive a restart, record an AOB signature for the base pointer instead.
5. Sanity check every hop. A chain that fails validation is still a useful result, report it, it saves the next person the same dead end.

A second hunt agreeing on the chain, or the same value confirmed through a ViceHook native, makes a submission much stronger.

### Project plan

| Phase | Work | Status |
|---|---|---|
| 0 | Binary presence, process watch plus Discord IPC, CLI and GUI | done |
| 1 | Telemetry spec and offset hunt per build, this section | open, offsets needed |
| 2 | Read only backend with `ReadProcessMemory`, config flag, binary fallback | planned |
| 3 | ViceHook backend, small `.asi` plugin writing a state file (see Contributing) | done (vehicle/foot, speed, loading, paused) |
| 4 | Richer status lines: region, vehicle name, mission, chapter | open |
| 5 | Configurable Application ID, artwork via config, offset set picked by exe hash | planned |

## Troubleshooting

| What you see | Likely cause |
|---|---|
| GUI status stuck on "Waiting for ..." | `process_name` in `config.json` is not the exe that actually runs the game. Pick the right exe with Browse |
| "Failed to connect to Discord" in the CLI | Discord desktop app is not running, or it runs with different privileges than this tool |
| Presence never appears but the game runs | Check the Activity Privacy setting under Requirements. The app name in the Discord Developer Portal also has to match what this build sends |
| The tool will not start at all | `config.json` is missing or invalid. It must sit next to `Cargo.toml`, see `config.example.json` |
| `--once` prints `{"running":false}` while you play | Same cause as the first row, the watched process name is wrong |

## Contributing

Contributions are open to everyone. Offset hunts count just as much as code. Small, focused pull requests are easier to review and merge.

Most wanted, in order:

1. **A verified offset set for a current build.** The biggest unlock. One field done well beats five guessed ones.
2. **Driving / on foot status.** The most wanted status line. It lands in `Watcher::step()`, which would pick the details line based on telemetry instead of the static title.
3. **Loading and paused status.** Needs no offsets if the `GetProcessIoCounters` heuristic gets calibrated: heavy disk reads mean loading, idle means paused.
4. **ViceHook backend.** A small `.asi` plugin against the ViceHook SDK (MIT, targets this game build) calling `PLAYER_PED_ID`, `GET_ENTITY_COORDS` and `IS_PED_IN_ANY_VEHICLE`, writing a state file the watcher reads. This skips memory hunting for people who already run a script hook. Native calls there are fault guarded, do not call game functions by guessed signature.
5. **Region and chapter tables.** Coordinate boxes to region names, script globals to mission or chapter text, per build.
6. **Configurable Discord Application ID** in `config.json`, with the compiled in value as default.
7. **Artwork** wired through config for builds whose portal app has art uploaded.
8. **Tests** around config parsing and process name matching, so the core stays testable without the game.

How to send an offset set:

1. Open an issue first if the change is large. Small hunts can go straight to a pull request.
2. Include the build identity: exe name, SHA256 hash, version if known.
3. Per field, include base, pointer chain, final offset, type and validation range, in the shape shown above.
4. Include evidence: the value before and after the in game action that changes it, and confirmation the chain survived a game restart.
5. State that the hunt was read only. Reads only, no writes, no injection from this tool.

How to send code:

1. Fork and branch, keep the diff to one field or feature.
2. `cargo test` has to pass. New parsing or formatting logic gets a unit test.
3. Telemetry code has to degrade gracefully. Missing or stale offsets for the running build means binary presence, never a crash or a garbage status line.

What will not be merged: anything that writes to game memory, injects code from this tool, or depends on a closed source trainer being installed.

## Credits

- [ViceHook](https://github.com/0x000NULL/vicehook) by 0x000NULL (MIT). The telemetry plugin is built against the ViceHook SDK, and its native names come from the GTA VI NativeDB (CC BY 4.0) through that SDK. Telemetry only works with ViceHook.
- Contributors who hunt offsets and test builds, pending, see the issues.

## License

MIT, see `LICENSE`.

*GTA VI and Grand Theft Auto are trademarks of their respective owners. This is an unofficial, fan made project and is not affiliated with or endorsed by Rockstar Games, Take Two Interactive, or Discord. No game files are included.*
