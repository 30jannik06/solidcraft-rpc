# SolidCraft RPC

Minimal Discord Rich Presence for [SolidCraft](https://github.com/tangency-labs/solidcraft), the open-source parametric CAD app.

> Unofficial. Not affiliated with SolidCraft / tangency-labs or Discord. See [TERMS](TERMS.md) and [PRIVACY](PRIVACY.md).

SolidCraft plugins run in a Wasm sandbox without network or pipe access, so Discord RPC can't be a plugin. This is a tiny tray app (Rust, ~200 KB, one runtime dependency) that reads the SolidCraft window title and talks to Discord over its local IPC pipe.

Shows: `Editing <file>` · `Unsaved changes` / `Parametric 3D CAD` · elapsed time. Clears itself when SolidCraft closes or the app quits.

## Use

Install with `SolidCraftRPC-Setup-x.y.z.exe` (per-user, no admin rights) or just run `solidcraft-rpc.exe`. It lives in the system tray:

- **Right-click**: status, *Show presence* (pause/resume), *Settings…*, *Quit*
- **Double-click**: settings
- **Check for updates**: asks GitHub for the latest release. It also runs automatically once a day (can be turned off in the settings) and only shows "Update available" in the menu; nothing is downloaded or installed automatically. See [PRIVACY](PRIVACY.md).

Settings: use the default Discord application or your own application ID, hide the file name, start with Windows, check for updates.

**Customize status** (button in the settings):
- **Your own text** for both lines with placeholders `{file}` and `{state}` (`Editing {file}` / `{state}` by default)
- **Timer**: since SolidCraft started, since this file was opened, or none
- **Idle**: show "Idle" after a number of minutes without keyboard/mouse input (only the time since the last input is read, never what you type)
- **Hide file names** that contain certain words (e.g. customer names); the status then reads "a design"
- **Up to two buttons** with your own text and https link (other people can click them; Discord does not show them on your own profile) They are stored in `%APPDATA%\solidcraft-rpc\config.ini`.

**Portable:** the ZIP `SolidCraftRPC-portable-x.y.z.zip` contains the exe and an empty `portable.txt`. With that file next to the exe, the settings are kept in `config.ini` in the same folder. ("Start with Windows" still writes a registry entry pointing to the exe's current path.)

`solidcraft-rpc.exe --check` (from a terminal) prints what the app currently sees in the SolidCraft title, without touching Discord. Add `--check-updates` to also print the latest GitHub release.

## Your own Discord application (optional)

Create one at https://discord.com/developers/applications and upload a 1024x1024 Rich Presence art asset named `solidcraft-rpc-logo` (e.g. `assets/discord-asset-1024.png`, or any picture you like). Enter its application ID in the settings.

## Build

```powershell
cargo build --release          # exe
installer\build.ps1            # exe + installer (needs Inno Setup 6)
python assets\make_icon.py     # regenerate icon and Discord asset
```

Windows only (window enumeration via `windows-sys`, Discord pipe `\\.\pipe\discord-ipc-N`).

## License

[MIT](https://github.com/30jannik06/solidcraft-rpc/blob/main/LICENSE)
