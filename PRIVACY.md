# Privacy Policy

_SolidCraft RPC, last updated 2026-12-04 (version 0.4.0)_

SolidCraft RPC is a small Windows program that shows on your Discord profile that you are using SolidCraft.

## What it reads

- The **title of the SolidCraft window** (this contains the name of the open design file and whether it has unsaved changes). Nothing else of SolidCraft is read: no design contents, no files, no network traffic.

## What it shares

- It sends the **file name** (optional, see below), the unsaved state and the time since you opened SolidCraft **only to your own local Discord client** via Discord's local IPC pipe. Discord then displays it on your profile according to your Discord privacy settings, i.e. other people (friends, server members) may see it.
- You can turn the file name off in *Settings > Show the file name in my status*. The status then reads "Editing a design".
- Texts and buttons you enter under *Settings > Customize status* (including links) are shown on your profile exactly as you wrote them. Do not put anything there you do not want others to see.
- With *Idle* turned on, the app reads only the time since your last keyboard or mouse input (Windows `GetLastInputInfo`), never what you type or click.
- You can pause the presence at any time from the tray menu (*Show presence*) or quit the program, which clears it.

## What it stores

- A small settings file `%APPDATA%\solidcraft-rpc\config.ini` on your computer (in the portable version: `config.ini` next to the executable) (your choices from the settings window and, if you use your own, a Discord application ID).
- If you enable *Start with Windows*, one entry under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

## Update check

- Optional, **on by default**, can be turned off in *Settings > Check for new versions*. Once about 15 seconds after start and then once a day, the app makes one HTTPS request to `api.github.com` (the "latest release" of this project) to see whether a newer version exists. You can also trigger it from the tray menu (*Check for updates*), even when the automatic check is off.
- The request contains no personal data except what every internet request reveals (your IP address to GitHub) and a generic User-Agent `solidcraft-rpc/<version>`. GitHub's handling is covered by [GitHub's Privacy Statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement).
- Nothing is downloaded or installed automatically. If a newer version exists, the tray menu offers to open the download page in your browser.

## What it does not do

- No analytics, no telemetry, no accounts, no own servers.
- It does not send data to the developer or to third parties. Discord's handling of your presence is covered by [Discord's Privacy Policy](https://discord.com/privacy).

## Removal

Uninstall the program (Windows Settings > Apps) or delete the executable, the settings folder above and the registry entry (it is removed by the uninstaller and by turning off *Start with Windows*).

## Contact

Open an issue at the project's GitHub repository.
