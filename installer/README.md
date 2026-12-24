# Installer

`netmap.iss` owns the Inno Setup installer. Compile it with
`pwsh -File scripts/installer.ps1` from the project root. The script builds a
release executable, stages one package and passes its Cargo version and exact
payload to ISCC.
Use `-ISCCPath 'C:/path/to/ISCC.exe'` for a nonstandard compiler location.

The installer requires Inno Setup 7 and targets Windows 11 x64. It installs for
all users of the PC under `C:/Program Files/NetMap`, so it asks for
administrator permission once. NetMap starts its own `netmap.exe` as
administrator to measure speeds. In a folder that the person can write to, any
program of theirs could replace that file and get administrator rights at the
next prompt. A person who chooses another folder in Setup loses this protection
unless that folder is protected too.

Setup creates a Start menu entry for all users and supplies standard uninstall.
The package includes `netmap.exe` and a byte-identical `netmap.scr` beside the
shared `assets/` and notices. There is one compiled application and one copy of
each asset. Setup adds no startup task, service, automatic screen saver
selection or desktop integration, and it does not start NetMap.

NetMap keeps preferences and downloaded city data in `%LOCALAPPDATA%/NetMap` of
each person who runs it. Setup and uninstall never touch that folder: the
administrator who approves them can be another account. The city data takes about
125 MB there and stays after uninstall.

Setup and uninstall close a running NetMap with its own Exit command, then wait
up to 15 seconds for its administrator process to end. A NetMap that another
person left running is out of their reach: Setup lists it, and
`CloseApplications=force` makes Windows end it. Setup does not start NetMap again.

The wizard texts are in `[Messages]`. `wizard-large.png` and `wizard-small.png`
are drawn from `resources/netmap.svg`, with transparent margins that align the
logo with the page's heading and buttons.

Compiler discovery and packaging are in the scripts; version information comes
from Cargo.toml. Outputs live under `artifacts/packages/`, outside installer
sources. Packaging copies the same build output to both executable names before
archiving the payload.

Compilation does not run or install the generated setup executable. Screen saver
installation/selection must be an explicit action through the Windows workflow;
copying the `.scr` into this package does not select it or prove that Windows
lists, previews or runs it. Windows selection, Preview, full-screen/input
dismissal, sign-in-on-resume and uninstall behavior still require native
verification.
Signing remains pending.

Relevant Inno Setup documentation:

- [Compiler parameters](https://jrsoftware.org/ishelp/topic_compilercmdline.htm)
- [Preprocessor definitions](https://jrsoftware.org/ishelp/topic_isppcc.htm)
- [Installation privileges](https://jrsoftware.org/ishelp/topic_setup_privilegesrequired.htm)
- [Architecture selection](https://jrsoftware.org/ishelp/topic_setup_architecturesallowed.htm)
