# Installer

`netmap.iss` owns the Inno Setup installer. Compile it with
`pwsh -File scripts/installer.ps1` from the project root. The script builds a
release executable, stages one package and passes its Cargo version and exact
payload to ISCC.
Use `-ISCCPath 'C:/path/to/ISCC.exe'` for a nonstandard compiler location.

The installer requires Inno Setup 7 and targets Windows 10 version 1809 or later
and Windows 11, x64 only. It installs for all users of the PC under
`C:/Program Files/NetMap`, so it asks for administrator permission once.
NetMap starts its own `netmap.exe` as administrator to measure each connection. In a folder that the person can write to, any
program of theirs could replace that file and get administrator rights at the
next prompt. A person who chooses another folder in Setup loses this protection
unless that folder is protected too.

This is why Setup registers its scheduled task `NetMap` only under Program Files.
The task runs the measuring process as administrator, so an administrator account
sees no prompt. Setup registers it only when the person allows it. Everyone who is signed in may start the task, and
only administrators can change it. Uninstall removes it.

The pages are Inno Setup's own, set up as in Gozler's Setup: the folder, two
settings, and the last page. Keep them standard; the person must meet the pages
that they know from other installers. One setting is whether the map is the
desktop background, which also starts NetMap at sign-in. It is off, unless an
update finds it on. The other is whether NetMap may run as administrator, which
the traffic of each connection and UDP connections need. The total speeds show
without it.

Setup keeps the administrator choice itself, as Inno's previous data; without it
there is no scheduled task. For the desktop an update runs
`netmap.exe --read-desktop` to show the current choice, and every Setup runs
`netmap.exe --save-desktop on|off` to save it. Both run as the person who started Setup, because the administrator who approves it can
be another account. NetMap itself owns its entry in the `Run` registry key.
Uninstall removes that entry for everyone who is signed in.

An update can move NetMap to another folder. Setup then runs the uninstaller of
the earlier copy first, which keeps the settings and the city data.

An update shows What's new, which `scripts/installer.ps1` makes from this
version's entry in `docs/WHATS-NEW.md`. Without that entry the script stops.

Setup creates a Start menu entry for all users and supplies standard uninstall.
The package includes `netmap.exe` and a byte-identical `netmap.scr` beside the
shared `assets/` and notices. There is one compiled application and one copy of
each asset. Setup adds no service and selects no screen saver. Its last page
offers to open NetMap; a silent Setup does not start it.

NetMap keeps preferences and downloaded city data in `%LOCALAPPDATA%/NetMap` of
each person who runs it. Setup itself never touches that folder, and it stays
after uninstall. The city data takes about 125 MB there.

Setup and uninstall close a running NetMap with its own Exit command, then wait
up to 15 seconds for its administrator process to end. A NetMap that another
person left running is out of their reach: Setup lists it, and
`CloseApplications=force` makes Windows end it.

The wizard texts are in `[Messages]`. `wizard-large.png` and `wizard-small.png`
are drawn from `resources/netmap.svg`, with transparent margins that align the
logo with the page's heading and buttons.

Compiler discovery and packaging are in the scripts; version information comes
from Cargo.toml. Outputs live under `artifacts/packages/`, outside installer
sources. Packaging copies the same build output to both executable names before
archiving the payload.

Compilation does not run or install the generated setup executable.
`tests/native-setup.ps1` walks through install, update, both choices, another
folder and uninstall. It changes the whole PC, so it runs only on GitHub. Screen saver
installation/selection must be an explicit action through the Windows workflow;
copying the `.scr` into this package does not select it or prove that Windows
lists, previews or runs it. Windows selection, Preview, full-screen/input
dismissal and sign-in-on-resume still require native verification.
Signing remains pending.

Relevant Inno Setup documentation:

- [Compiler parameters](https://jrsoftware.org/ishelp/topic_compilercmdline.htm)
- [Preprocessor definitions](https://jrsoftware.org/ishelp/topic_isppcc.htm)
- [Installation privileges](https://jrsoftware.org/ishelp/topic_setup_privilegesrequired.htm)
- [Architecture selection](https://jrsoftware.org/ishelp/topic_setup_architecturesallowed.htm)
