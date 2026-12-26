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

## UI follow-up checkpoint (2026-10-24)

The follow-up replaces endless rate-driven pulses with finite measured-byte
dots, uses one map capture clock for dots and establishment fading, and bounds
live dots at 128 with a 32 KiB minimum shared adaptive quantum. Fractional bytes
survive across samples, while source replacement clears the previous source's
remainders independently of whether an intermediate empty frame was painted.
The dot-budget preference and legend remain prototype controls, not shipped
native settings.

Map destination selection now opens program summaries. Executable paths use
Windows ordinal comparison; unknown ownership stays explicit. Process totals
count each process instance once, partial member rates retain known activity
with a lower-bound qualifier, and Show connections / Back exposes the socket
detail without assigning a socket identity to a program summary.

Other changes remove the top-level Location maintenance menu, make native map
controls expire together, use size-correct owned status icons and fitted status
parts, unify byte formatting, format native tooltips as labelled lines, and give
all Settings push buttons the same 14-dialog-unit height. Documented DWM and
ListView color messages extend the existing theme to the native title attribute
and connection rows. Other common controls retain their native appearance.

Verification:

- Formatting and Release all-targets Clippy pass with the existing dead-code
  exception. The final Debug test artifact
  `5EE1ADEC22ED41C02F383D83E886784EEF631E2D245C794DBC62B8FBC0B7A789`
  passes 132 ordinary regressions; 27 native/external checks remain opt-in.
  `V:/temp/netmap-ui-followup-final-ordinary.stdout.txt` preserves the result.
- The owned hidden D3D/Direct2D activity/static/corner test passes in 9.79 s.
  Its clock-controlled fixture now verifies both the removal deadline and the
  absence of submitted moving dots under reduced motion.
- The owned hidden native exploration journey passes in 1.79 s, including
  program summary membership, explicit Show connections and native Back command.
  Output is `V:/temp/netmap-ui-followup-final-exploration.stdout.txt`.
- Production Settings checks on `07DD9DC2` pass in
  `V:/temp/netmap-ui-followup-final-settings-20261024/`: theme Apply/reopen,
  actual native ListView colors and DWM attribute readback, equal button heights,
  resource readings and software restoration. Readback does not establish every
  native title-bar pixel or physical High Contrast/DPI behavior.
- Production Host checks on `691CDDDA` pass in
  `V:/temp/netmap-ui-followup-final-host-20261024/`: mode/focus/Escape behavior
  and all map controls hidden after 3,040 ms despite a feed update at 1,519 ms.
  The final rebuild only adjusts mode-specific column labels and excludes a
  test-only lookup from production.
- The Settings painting agent removed an intermediate move/erase before final
  reflow. The paired offscreen resize/scroll probe preserves control bounds and
  pixel-identical final images on `5D8D5258` versus `E739C0B0`.
  `V:/temp/netmap-paint-probe/comparison.md` owns that evidence. It does not
  establish absence of physical flicker.

Final package: `artifacts/packages/20261024-193155-572-ad02e62d/`.

| Artifact | SHA-256 |
| --- | --- |
| EXE/SCR (1,767,936 bytes) | `BE5739572247ABBEC277016AC0A6DA3F7CDCE229793466C718E5F4D1647D418B` |
| ZIP | `82C3DC198789FE9A0BA70EA2D7EB075C832771CD0107A2169A4656EFA9447D58` |
| Compiled setup | `DD8D68BD1D29F9A478C73C676096489B79F6E7ABACC8CE02DC615EB57C43CB3A` |

The original wrapping filter prototype was rejected. Its replacement was
inspected at normal/narrow widths and captured on branch
`prototype/connection-filters-20261024` (`5b08759`). The user then selected B for
Table mode; native tree/pane implementation is the next authorized batch, not an
already accepted result. No UAC, screen saver installation or physical desktop
acceptance was run in this follow-up.

## Table mode B checkpoint (2026-10-24)

The selected B composition is implemented for F4: a native process TreeView and
virtual connection table, with Programs/Processes/Connections grouping, process
and connection search, activity/protocol/country criteria, descendant selection
and a conditional Clear action. F2 and F3 retain their map compositions. The pane
shares its hide/reveal/View command, retains surviving tree handles and expansion,
and restores visibility/requested DIP width through backward-compatible window
placement v2. Only the chosen table grouping is prepared.

Connections publishes verified parent process instances and the necessary
ancestor metadata through pipe v4. Both census identities and native creation
times must agree; missing facts do not become guessed ancestry. Query work uses
the existing scene worker and generation acceptance. Pending publications retain
accepted location text only for the same observation identity, while refreshing
traffic totals; a reused tuple cannot inherit that location.

Verification and review:

- Formatting and Release all-targets Clippy pass with the existing dead-code
  exception. The first ordinary run passed 138 regressions and exposed a
  missing-place fallback; all 13 affected exploration regressions pass after its
  correction, including the new pending-country/text/reconnect invariant. The
  unchanged ordinary tests were not repeated.
- Final Debug test artifact:
  `B1C0278B5A866D75AEBD30D8B7D0614033B7C32C4050881F8A6ACE2916486986`.
  The hidden process-pane journey passes in 1.47 s, exercising real native
  notifications and the scene worker: tree/descendants, grouping, search, empty
  result/Clear, latest query, hide/reveal/menu checks, preserved selection,
  narrow/wide width restoration and F2/F3/F4 transitions.
  Output: `V:/temp/netmap-B-final-processes.stdout.txt` and `.stderr.txt`.
- The existing hidden map/table exploration journey passes in 2.26 s on that
  same artifact, including pending place membership, summary/drilldown/Back,
  same-tuple reconnect retirement and source replacement.
  Output: `V:/temp/netmap-B-final-exploration.stdout.txt` and `.stderr.txt`.
- One integrated review and one delta of the actual fixes are clean. The fixes
  retain exact-ID location facts, reject a missing map-place scope instead of
  showing All, and require a real tree label/icon hit for mouse process actions.
  Enter retains selected-process activation. The temporary review record is
  `V:/temp/netmap-B-review.md`.

Package: `artifacts/packages/20261024-200613-348-15f1b501/`.

| Artifact | SHA-256 |
| --- | --- |
| EXE/SCR (1,858,048 bytes) | `38EEE37DD2034765A364564F934193EFFF4B1AD696C3B84199051BA940799796` |
| ZIP | `8B31AA5EC857588C2647FFE09D4789BF23F4A5BCBE947FEAB782B0B4841FF02B` |
| Compiled setup | `45624F016AC1406D7918664BA6A540753E81C969611DB9F2B63F3B93E9A2D3AA` |

The setup is compiled, not installed. No UAC, public transfer, physical input,
screen saver selection or desktop change was used. These hidden native checks
establish control/worker behavior, not physical scanout, cross-monitor DPI or
fresh elevated capture acceptance. Viewer and collector must both use pipe v4;
the existing versioned pipe naming separates them from older builds.

## Review fixes checkpoint (2026-10-24)

The review against origin/main at
`7d2e734da68e6506fb5a14ac753a5915275ace90` included committed, staged,
unstaged and untracked changes. One read-only reviewer completed all six passes;
the same reviewer checked the fixes and affected contracts. No actionable
findings remain in that scope.

Settled findings:

- (No longer so: since 2026-12-25 NetMap leaves out PID 0 rows, because Windows
  lists connections there that their program already closed.)
  PID 0 TCP table observations now remain explicit ownerless facts. They do not
  invent a process identity, fabricate zero rates or make an otherwise complete
  identity census incomplete. Endpoint-only measured traffic with the same
  endpoints retains its separate bytes and retirement. Pipe v5 accepts those
  current/ended TCP rows while still rejecting ownerless UDP observations.
- The product resource harness reads the complete accessible status through
  bounded MSAA `accHelp`, rather than relying on the compact status-bar part text.
- Process search temporarily expands matching ancestry and restores previous
  collapsed branches when cleared. Escape routes from the exploration controls,
  retaining native first-Escape handling for an open grouping dropdown. Hiding
  and revealing repair focus only when its current control disappears.
- Traffic filtering accepts positive measured bytes with unavailable rates.
  Keyboard process menus anchor to the selected native row rather than the
  physical pointer.

Verification:

- The ordinary all-target Debug run passes 142 tests, with 28 native/external
  checks remaining opt-in. After the transport correction, all three focused
  wire tests pass; unchanged ordinary tests were not repeated. Formatting,
  Release all-target Clippy with the existing dead-code exception, and
  `git diff --check` pass.
- Final Debug artifact SHA-256:
  `8A8DA940DEC26AF4001A15AE29779454DBC4580E10B7475847AB09E503B8C129`.
  The extended hidden process-pane journey passes in 1.16 s, including actual
  native Left-key collapse, search expansion/restoration, keyboard menu anchor
  and Escape eligibility. Output is retained in
  `V:/temp/netmap-review-fix-native.stdout.txt` and `.stderr.txt`.
- The resource harness parses and its native C# compiles. Its focused offscreen
  idle/resume journey passes on the previously frozen `38EEE37D` package: full
  restricted/manual-origin/location readiness, four samples, restored status,
  and normal owned-process exit. Evidence is in
  `V:/temp/netmap-review-fix-status-20261024/result.json`. This validates the
  script fix without rerunning unrelated product acceptance.

These checks use no UAC, physical input or desktop changes. Hidden native
readback does not establish physical keyboard, scanout or mixed-DPI behavior.

Final package: `artifacts/packages/20261024-230817-764-2cf6309d/`.

| Artifact | SHA-256 |
| --- | --- |
| EXE/SCR (1,859,072 bytes) | `FA7D510069921CD355BCBC3E28CA6CDE580D109F856A460E91C25F38E856CD43` |
| ZIP | `CB1EF00BADE37B7D9402EA1B0DF35B827EF6BFADB4D47B2E28C33A87D646FBAB` |
| Compiled setup | `334265D7461FB8E96A33F7A752CBB1585D270678FBE2EE248D2D26668C1CB0DC` |

The installer was compiled, not installed. Viewer and collector must both use
pipe v5; versioned pipe naming separates this build from older brokers.
