# Privacy Policy

_SolidCraft RPC, last updated 2026-12-03_

SolidCraft RPC is a small Windows program that shows on your Discord profile that you are using SolidCraft.

## What it reads

- The **title of the SolidCraft window** (this contains the name of the open design file and whether it has unsaved changes). Nothing else of SolidCraft is read: no design contents, no files, no network traffic.

## What it shares

- It sends the **file name** (optional, see below), the unsaved state and the time since you opened SolidCraft **only to your own local Discord client** via Discord's local IPC pipe. Discord then displays it on your profile according to your Discord privacy settings, i.e. other people (friends, server members) may see it.
- You can turn the file name off in *Settings > Show the file name in my status*. The status then reads "Editing a design".
- You can pause the presence at any time from the tray menu (*Show presence*) or quit the program, which clears it.

## What it stores

- A small settings file `%APPDATA%\solidcraft-rpc\config.ini` on your computer (in the portable version: `config.ini` next to the executable) (your choices from the settings window and, if you use your own, a Discord application ID).
- If you enable *Start with Windows*, one entry under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

## What it does not do

- No analytics, no telemetry, no accounts, no own servers, no internet connections of its own.
- It does not send data to the developer or to third parties. Discord's handling of your presence is covered by [Discord's Privacy Policy](https://discord.com/privacy).

## Removal

Uninstall the program (Windows Settings > Apps) or delete the executable, the settings folder above and the registry entry (it is removed by the uninstaller and by turning off *Start with Windows*).

## Contact

Open an issue at the project's GitHub repository.
