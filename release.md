# GTA6RPC v0.2.0

Discord Rich Presence for GTA VI on Windows.

## Download

`GTA6RPC-0.2.0-win64.zip` — contains `GTA6RPC.exe`, `telemetry.asi`,
`config.example.json`, and `INSTALL.txt`.

## Highlights

- GUI is now the default launch mode (no console window); `--cli` keeps the old console loop and `--once` still works as a probe.
- Minimize-to-tray: closing the window hides it to the tray by default (persisted toggle in the GUI). Double-click the tray icon or use Open to restore, Exit to quit.
- Single instance: launching again restores the existing window instead of stacking copies.
- Optional ViceHook telemetry plugin: `Driving in Leonida` with speed (or `Parked`), `On foot in Leonida`, `Loading...`, and inferred `Game paused`. The GUI shows whether telemetry is not detected, installed, or live.
- `config.json` now sits beside the exe in releases; the telemetry file is auto-found in the victory, larp/vodka, and darner mods folders.
- Embedded app icon (from `assets/icon.jpeg`) for the exe, window, and tray.
- Release zip layout unchanged for end users; manual packaging via `tools/package.ps1`, or the GitHub **Release** workflow.

## Telemetry (optional)

Driving/on foot, speed, loading, and paused states need
[ViceHook](https://github.com/0x000NULL/vicehook) (0.6.1 tested) plus the
bundled `telemetry.asi`. Without ViceHook, presence is plain
`Grand Theft Auto VI` with the elapsed timer. Full install steps are in
`INSTALL.txt` inside the zip.

## Known limitations

- Game build: GTA VI Xbox build v1.0.2.1 under VIctory/larp/darner layers.
- Region, vehicle names, and mission/chapter are not shown yet.
- `Game paused` is inferred from telemetry going stale, not read from the game.

## Credits

Telemetry is built on [ViceHook](https://github.com/0x000NULL/vicehook) by
0x000NULL (MIT), using its SDK and the GTA VI NativeDB (CC BY 4.0).

Unofficial fan project. Not affiliated with Rockstar Games, Take-Two
Interactive, or Discord.
