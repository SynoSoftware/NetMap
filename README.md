# NetMap

A lightweight native Windows app that visualizes your PC's TCP/UDP connections
and live traffic on a world map, with desktop background and screensaver modes.
Built in Rust with Win32, porting TinyTorrent2's map without its UI framework.
**Current state: both stages implemented; acceptance remains open.**
The map opens in a window, and can also be the desktop background, behind the
icons. The tray icon's menu holds every command: open the map in a window, move it
on the desktop, choose its displays, let dots move along the lines, choose the
theme, show how busy the processor is, show traffic for each connection, update
the city data, change the shortcut that moves the map, and Exit.
While the map is the desktop background, the installed NetMap starts with
Windows, straight behind the icons. When the person starts it, the map also opens
in its window. Both show the same map, and closing the window leaves the desktop
as it is.
NetMap ships country data and downloads city data (about 60 MB, from DB-IP) when
it has none. Until then the map shows countries. When DB-IP has newer data, the
menu enables Update city data.
Arcs lead from this PC to the places it talks to. A thicker arc carries more
traffic; its color shows whether this PC mostly receives or sends. The speeds and
the connection and country counts stand in the corner.

The window has no bars or buttons. Drag moves the window while the whole world
shows, and otherwise pans; Shift+Drag always moves the window. The wheel zooms
around the pointer, and in small steps with Ctrl. Plus/Minus zoom, Ctrl+Arrow pans
and Ctrl+0 fits. A corner shows help for what the person does. Pointing at a place,
or the arrow keys, shows its facts. Esc closes the window. The map follows
Windows' light or dark colors, High Contrast and reduced motion.

Preferences live in `%LOCALAPPDATA%/NetMap/preferences.txt`. The same executable is
packaged as `netmap.scr` with `/s`, `/p` and `/c` launch paths; the saver has no
settings of its own.

Whole-PC traffic collection requires Windows tracing rights. Explicitly choosing
the capture command requests elevation for the same collector in a separate
process; ordinary viewers subscribe through a restricted read-only local pipe.
Setup asks whether NetMap may run as administrator. If it may, the installed
NetMap starts that process through a scheduled task and shows no prompt. Otherwise
Windows asks only when the person selects **Show traffic for each connection** in
the menu. Without tracing rights or a broker, NetMap shows TCP connections, and only
the total speeds, which it reads from the network adapters. Controlled production ETW and authenticated broker
source-replacement checks pass under their recorded scopes. Complete Windows
hosting, visual/performance and resource acceptance remains open; see the
[current acceptance checkpoint](docs/plans/rust-map.md#current-acceptance-checkpoint-2026-10-24)
and [collection evidence](docs/verification/connections.md).

The build has one Cargo package, native `windows` bindings and the small
`windows-numerics` value types, with default features disabled and only used
Win32 API features enabled.
Local MMDB decoding uses `maxminddb`/`memmap2`; streamed gzip decoding uses
`flate2`'s Rust backend. HTTP uses native WinHTTP with asynchronous cancellation
on registered workers.
Resources compile at build time. There is no UI framework, WebView or async
runtime. Release builds use thin LTO, one codegen
unit and stripped debug information. The x64 target statically links the C
runtime so installation needs no separate Visual C++ redistributable. Final
memory/CPU/GPU acceptance still needs
the complete renderer/collector measurements defined in the plan.

## Prerequisites

- Windows 11 x64.
- Rust through rustup; `rust-toolchain.toml` pins the toolchain, rustfmt and Clippy.
- Visual Studio Build Tools with Desktop development with C++ and a Windows SDK
  (MSVC linker, resource compiler and headers).
- PowerShell 7 for the scripts.
- Inno Setup 7 for installer compilation only.

No global PATH edits or administrator session are needed for compilation. Cargo
and the resource helper discover the installed MSVC/SDK tools. The first build
may download the pinned Rust toolchain and locked crates.

## Build and check

Run from the project root (the scripts also work from other working directories):

```powershell
pwsh -File .\scripts\build.ps1
pwsh -File .\scripts\build.ps1 -Configuration Release
pwsh -File .\scripts\check.ps1
```

GitHub can do the build and the checks instead, which leaves this PC free:

```powershell
pwsh -File .\scripts\github.ps1 -DryRun
pwsh -File .\scripts\github.ps1 -Add <new files>
```

It sends the working tree to the branch `work`, waits for the result and puts the
program and its installer in `artifacts\github`. The branch holds the source of
that installer until the owner approves it for `main` and a release. The repository is public, so what it
sends is public too. Name each new untracked file with `-Add`; `-DryRun` lists
them and sends nothing.

Build copies available runtime assets beside the executable and prints its path.
Scripts use `--locked` and the x64 MSVC target;
Cargo.toml/Cargo.lock own dependencies and `scripts/common.ps1` owns the scripted
target. `.cargo/config.toml` makes it Cargo's default target too, so direct
Cargo commands reuse the scripts' build. `CARGO_TARGET_DIR` is respected
through Cargo metadata. Direct Cargo use:

```powershell
cargo build --locked --target x86_64-pc-windows-msvc
cargo fmt --all --check
cargo clippy --locked --all-targets --target x86_64-pc-windows-msvc -- -D warnings
cargo test --locked --all-targets --target x86_64-pc-windows-msvc
```

Direct Cargo builds do not copy assets. Run with `--assets <directory>` to use
the repository's `assets` directory. Pure geography and viewport tests live
beside their owners; passing them is not map or collection acceptance.

Five of the hand-run scripts below `tests/` still press controls that NetMap no
longer has, so they fail until someone adapts them: `native-navigation`,
`native-city-data`, `native-stage2`, `native-user-bugs` and
`native-product-resources`.

The interactive navigation check launches and closes only its own instance:

```powershell
pwsh -File .\tests\native-navigation.ps1 -Executable <built-netmap.exe> -EvidenceDirectory <output-directory>
```

It briefly gives that window focus to exercise native input and captures only
its map. Leave mouse and keyboard idle during the check.

The window-placement check uses an isolated profile to verify normal/maximized
restart, minimized close and recovery from off-screen saved coordinates:

```powershell
pwsh -File .\tests\native-placement.ps1 -Executable <built-netmap.exe> -EvidenceDirectory <new-output-directory>
```

The city-data check uses a new temporary profile, downloads roughly 60 MiB from
DB-IP, checks cancellation/installation/restart and retains the resulting data
as evidence:

```powershell
pwsh -File .\tests\native-city-data.ps1 -Executable <built-netmap.exe> -ProfileDirectory <new-temporary-directory>
```

The Stage 2 journey checks owned window commands, split capture/rollback,
configuration and preview teardown. Optional desktop and full-screen checks are
visible but do not install/select a saver, request UAC or inject global input:

```powershell
pwsh -File .\tests\native-stage2.ps1 -Executable <built-netmap.exe> -EvidenceDirectory <new-output-directory> -Desktop -FullScreen
```

See [Stage 2 evidence](docs/verification/stage2.md) for what these checks establish
and the remaining attended, elevated and resource acceptance work.

The native integration fixture uses controlled accepted observations through the
real Host/map owners. It also launches an owned full-screen saver briefly
to verify actual foreground drawing suspension:

```powershell
cargo test --locked --release --target x86_64-pc-windows-msvc --no-run
pwsh -File .\tests\native-host-integration.ps1 -TestExecutable <built-test.exe> -Application <built-netmap.exe> -EvidenceDirectory <new-output-directory>
```

Use the test executable reported by Cargo. This ordinary-token check has bounded
process cleanup and runs no installation, UAC or physical-input operation. Its
fixture code is absent from the product binary; live collector/MMDB and resource
acceptance remain separate checks.

Resource checks reuse the exported source facts and destination manifests:

```powershell
pwsh -File .\tests\native-map-resources.ps1 -Executable <built-test.exe> -ReferenceDirectory <source-capture-directory> -EvidenceDirectory <new-output-directory> -Offscreen -NativeOnly
```

`-NativeOnly` measures native resource lifetimes without comparing source
performance. It retains a failed source run's diagnostics and still requires
complete input/destination manifests. Omit it for matched comparisons, which
require the complete successful reference matrix. Off-screen checks do not
establish physical input, scanout or on-screen resource equivalence.

## Package and installer

```powershell
pwsh -File .\scripts\package.ps1 -Scaffold
pwsh -File .\scripts\installer.ps1 -Scaffold
```

Each command builds Release and creates a unique output directory under
`artifacts/packages/`. Package produces an executable/notices folder and ZIP;
installer also compiles an unsigned Inno Setup executable from that exact folder.
It does not launch the installer or alter the running application.

Once the documented [runtime assets](assets/README.md) are ready, omit
`-Scaffold` to require and package them. Scaffold packages are development-only;
neither package mode certifies completion of the planned product. The
[installer folder](installer/README.md) owns setup sources and installation scope.

## Project documents

- [Product and stage requirements](docs/plans/rust-map.md)
- [Settings content tree and Goz source map](docs/plans/settings.md)
- [Architecture and intended project tree](docs/agents/architecture.md)
- [Implementation order and verification](docs/agents/development.md)
- [Porting source and optimization requirements](docs/agents/porting.md)
- [Domain vocabulary](CONTEXT.md)
- [Observed scaffold checks and memory](docs/verification/scaffold.md)

Create the planned modules as their responsibilities are implemented; the
scaffold does not add empty feature files or a second authority for their rules.
The sibling TinyTorrent2 checkout remains a read-only reference.
