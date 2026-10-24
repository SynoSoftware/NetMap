# User bug batch — 24 October 2026

This file records evidence for the changes requested after the D38B1074 package.
The earlier acceptance tables retain their original build and scope; they do not
verify these later features. The batch includes the requested UI, inspection,
filtering and traffic changes. TinyTorrent2 remains untouched.

## Native controls and cancellation

Build `3202F2CB75123FE36B3ED352E28161E47A990FC51CAF9A1ED33AB3B6D5EF1FE2`
was built in Release and exercised by `tests/native-user-bugs.ps1` in
`V:/temp/netmap-user-bugs-20261024-a/`. The owned window was moved outside the
virtual desktop before showing. Queued F2/F3/F4 and clear-then-close Escape passed.
The native zoom/Fit overlay disappeared at 3,025 ms while fresh observations
arrived at 1,542 ms; the native Maximize button remained present.

The native city progress/Cancel controls appeared. Cancel reported Cancelling
within 17 ms and became retryable within 76 ms. The retry ended with WinHTTP
`0x80072F99`; it did not complete the retry/download check. No TLS validation was
disabled. The whole run records `Passed=false`, preserving that limitation.
Hidden F11 was deliberately not posted because the saved native placement could
show the window when restored; no visible full-screen test was substituted.

Later Settings attempts exposed asynchronous observation races in the new test
script before reaching Settings. The script now waits for the complete native
visibility, focus and caption state, rather than reading halfway through a
handler. These failed runs remain preserved; they are not Settings acceptance.

The corrected, independent Settings run
`V:/temp/netmap-user-bugs-20261024-settings-d/` passes on that same build. It
reads all three theme and four speed choices, Applies and reopens them, enables
both resource preferences and reads actual native status parts (`Mem 97.1 MiB ·
CPU 8.0%` at that instant). It restores a preseeded inactive executable path
through the native list, commits parent Settings and confirms it stays restored
after reopening. `settings-screensaver.png` records the compact aligned action
layout through PrintWindow, not physical scanout. No saver action or installation
was executed. The temporary dialogs may appear briefly before offscreen staging.

## Collection and traffic changes in progress

Source inspection identified two concrete suppression paths: raw events were
held until the two-second publication, overloading bounded queues; a missing
connection rate then changed its entire destination group's rate to unavailable.
One loss also preserves a lifetime gap, so later bytes must not be assigned to
that old connection without new evidence. The fix keeps that safety invariant
and retains unknown-owner endpoint activity explicitly. These findings are source
evidence, not a reproduction of the user's particular heavy-load episode.

## Final integrated result

Release all-targets compilation, formatting, scoped review corrections and Release
all-targets Clippy pass. Clippy retains the existing `-A dead_code` exception.
Final optimized test binary
`3B2ED5ABBA1BCFB16AB2290C51AA9190F00AB8BD2BE9D0E4764B2FE39CF04C01`
passes 123 ordinary regressions in 0.86 seconds. They include a 65,536-event
accumulation fixture over eight subpasses without resetting its two-second byte
interval, unknown-owner 13 MiB endpoint retention/conservation, numeric ranking,
process identity, wire validation and preference persistence. This is controlled
regression evidence, not a native NIC bandwidth benchmark.

The owned hidden native D3D/Direct2D activity/static test passes in 3.90 seconds,
now exercising ranked source text and all four speed corners. No physical screen
or input is used by that check. Full results are preserved in
`V:/temp/netmap-user-bugs-final-20261024/`.

The final production build repeats the Settings-only checks successfully in
`V:/temp/netmap-user-bugs-final-settings-20261024/`. The independent offscreen Host
run passes in `V:/temp/netmap-user-bugs-final-host-20261024/`: complete native
filter/header state, mode/focus/selection, and HUD expiry at 3,027 ms despite a
publication change at 1,564 ms. Both owned production processes exit zero.
These runs explicitly skip city transfer and unsafe hidden F11 restoration.

Package directory:
`artifacts/packages/20261024-172745-628-9b01896e/`.

| Artifact | SHA-256 |
| --- | --- |
| EXE and SCR (1,694,720 bytes each) | `5D8D5258A276E9F83E245ACEF1CF27F1C77982BE1814D77FA1B718EC0C347010` |
| Portable ZIP | `70D90ADF7DEFC7B537F61E842ED22E7F1B13120BC1BD96E11A467D9E1D93540D` |
| Compiled Inno Setup installer | `E98EC9E755C4FD193A884CF46698F510BC90031A0D10CBB2FDBA7203BFBB4DE9` |

The installer is compiled, not installed. This batch does not establish a fresh
elevated production-capture/heavy-load measurement, successful public city retry,
physical flicker/DPI/full-screen acceptance or the older remaining platform gates.
No fresh UAC prompt or system-setting change was made. The pipe schema is v3;
older v2 viewers/collectors do not share its extended observation/metadata format.
