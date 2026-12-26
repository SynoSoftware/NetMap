# Build NetMap

## What you need

- Windows 10 version 1809 or later, or Windows 11, x64.
- Rust through rustup. `rust-toolchain.toml` pins the toolchain, rustfmt and Clippy.
- Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK.
- PowerShell 7 for the scripts.
- Inno Setup 7, only to compile the installer.

Compilation needs no administrator rights and no change to PATH. The first build
can download the pinned toolchain and the locked crates.

## Build and check

```powershell
pwsh -File .\scripts\build.ps1
pwsh -File .\scripts\build.ps1 -Configuration Release
pwsh -File .\scripts\check.ps1
```

The build script copies the runtime assets beside the executable and prints its
path. The check script runs formatting, Clippy and the tests.

Cargo works directly too, and reuses the scripts' build. It does not copy the
assets, so start that program with `--assets <directory>` and give it the
repository's `assets` folder.

```powershell
cargo build --locked
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
```

## Build on GitHub

GitHub can do the build and the checks, which leaves this PC free:

```powershell
pwsh -File .\scripts\github.ps1 -DryRun
pwsh -File .\scripts\github.ps1 -Add <new files>
```

The script sends the working tree to the branch `work`, waits for the result and
puts the program and its installer in `artifacts\github`. The repository is
public, so what it sends is public too. Name each new untracked file with `-Add`.
`-DryRun` lists them and sends nothing.

`work` holds the source of that installer until the owner approves it for `main`
and a release.

## Package and installer

```powershell
pwsh -File .\scripts\package.ps1
pwsh -File .\scripts\installer.ps1
```

Each command builds Release and creates a new folder under `artifacts/packages/`.
The first makes a program folder and a ZIP. The second also compiles an unsigned
installer from that folder. Neither starts the installer.

Both need the [runtime assets](../assets/README.md). `-Scaffold` makes a
development package without that requirement. The
[installer notes](../installer/README.md) say what Setup does.

## Native checks

These scripts are run by hand. Use the test executable that Cargo reports.

| Script in `tests/` | What it checks |
| --- | --- |
| `native-host-integration.ps1` | The window, the map and drawing that stops behind a full-screen program |
| `native-map-resources.ps1` | Memory and other resources of the map, against a reference capture |
| `native-city-data.ps1` | City data download, cancellation and restart. It presses controls that NetMap no longer has, so it fails until someone adapts it |

```powershell
cargo test --locked --release --no-run
pwsh -File .\tests\native-host-integration.ps1 -TestExecutable <built-test.exe> -Application <built-netmap.exe> -EvidenceDirectory <new-output-directory>
pwsh -File .\tests\native-map-resources.ps1 -Executable <built-test.exe> -ReferenceDirectory <source-capture-directory> -EvidenceDirectory <new-output-directory> -Offscreen -NativeOnly
pwsh -File .\tests\native-city-data.ps1 -Executable <built-netmap.exe> -ProfileDirectory <new-temporary-directory>
```

`-NativeOnly` measures NetMap alone. Omit it to compare with the complete
reference capture. Off-screen checks do not prove physical input or on-screen
resource use.

The [current acceptance checkpoint](plans/rust-map.md#current-acceptance-checkpoint-2026-10-24)
and the [stage 2 evidence](verification/stage2.md) list what still needs a check.
