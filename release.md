# GTA6RPC v0.0.0

Discord Rich Presence for GTA VI on Windows.

## Download

`GTA6RPC-0.0.0-win64.zip` — contains `GTA6RPC.exe`, `telemetry.asi`,
`config.example.json`, and `INSTALL.txt`.

## Highlights

- [New / changed] ...
- [New / changed] ...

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
