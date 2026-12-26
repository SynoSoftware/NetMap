# NetMap software specification

Status: Both stages have integrated implementations and packaged builds;
acceptance remains open. The checkpoint below separates delivered behavior from
the evidence still required. Written 2026-10-22; reviewed 2026-10-23.

This document owns intended product behavior, scope, technical constraints and
acceptance criteria. It does not claim that implementation or platform checks
already exist. [CONTEXT.md](../../CONTEXT.md) owns the domain language.

Mandatory implementation guidance lives in [Architecture](../agents/architecture.md),
[Porting](../agents/porting.md) and [Development](../agents/development.md).
Those documents own module organization, native mechanisms and working
procedures; this specification owns the result they must deliver.

Since 2026-12-24 NetMap is only the map. The menu bar, the status bar, the Fit
and Maximize buttons, the connection table, the process tree, the filters and the
Settings window are gone, because the program exists to show in the background what
the PC connects to. Program names can come back later. The
[Settings](settings.md) and [exploration](connection-filters.md) plans record the
removed windows. The checkpoint and the history below also describe them.

## Implementation status

### Current acceptance checkpoint (2026-10-24)

Use this checkpoint before acting on older work proposals in the history below.
The acceptance build preceding the current user bug batch is D38B1074; its EXE/SCR, ZIP and installer hashes are
rechecked against the packaged files. The installer has not been installed.
The retained integrated review and affected delta reviews are complete; no
further broad review of that unchanged implementation is required. The active
bug batch below requires its own build and focused verification.

| Required result | Evidence established | Acceptance still open |
| --- | --- | --- |
| Map appearance, navigation and effects | Matched source/native image families, navigation checks and twelve final-build trim/resume cases; the latter preserve the previous images byte for byte. [Map evidence](../verification/matched-map.md). | Full matched 200/larger-observation and 4K performance coverage: preserved reference runs time out. Do not repeat them unchanged or call a native-only result matched parity. Physical precision-touchpad and mixed-DPI journeys remain unverified. |
| Whole-PC observations and truthful measured activity | Controlled IPv4/IPv6 TCP/UDP and short-child checks; real final-build broker rows, authenticated epoch replacement, exact selection clearance and natural collector exits. [Collection evidence](../verification/connections.md). | Broad physical-interface attribution, remaining scoped/external traffic and full lifecycle/resource coverage. Controlled loopback success does not prove every adapter/process case. Wrong-logon/remote-peer rejection is not exercised by the broker run. |
| Efficient, bounded memory use | Ownership/allocation investigation, cold/warm measurements, repeated map/host lifetimes, MMDB residency and GPU retirement evidence; final-test 200-observation idle/active/mixed lifetime journeys complete at 1080p/4K with all 18 GPU detach checkpoints zero. No further material source-owned duplication identified in the reviewed renderer path. [Resource evidence](../verification/matched-map.md#native-200-observation-resource-coverage). | Complete product totals across concurrent live hosts/collector, 1,000-observation native coverage and unexplained sustained growth, if observed. The old lower-than-reference ceiling is superseded; neither arbitrary caps nor exhaustive attribution of every driver allocation is required. |
| Searchable native Settings | Draft/Apply/reset/search/validation, held-save/reopen/fallback, dataset transactions, five-page accessibility readback and repeated resource checks. [Settings](../verification/settings.md) and [integrated results](../verification/stage2.md). | Physical keyboard/screen-reader, High Contrast and actual mixed-DPI behavior. Readback and simulated layout checks retain their narrower scope. |
| Desktop and screen saver hosting | Shared map, controlled desktop recovery/host cycles, preview resize/teardown, full-screen geometry and ordinary/modal foreground suspension. [Hosting evidence](../verification/stage2.md). | Actual Explorer restart/icon interaction, standard Windows saver selection/configuration, physical dismissal, display sleep/sign-in and actual device removal/recovery. Final broker run m's saver-only duration remains incomplete despite its passing independent source checks. |
| Connection exploration | Controlled native cells, map/list grouping, exact identity/expiry and split/focus integration; final-release real loopback same-tuple reconnect, ended/live coexistence and exact selection retirement. [Live reconnect evidence](../verification/stage2.md#live-same-tuple-reconnect-and-selection-retirement). | Physical keyboard/accessibility retains the Settings/hosting limitations above. Ordinary TCP table coverage does not establish ETW byte attribution. |
| Build and distribution | Final Release, 107 ordinary tests, formatting, Release all-targets Clippy, portable ZIP and compiled Inno Setup installer. | Installer execution and Windows integration acceptance; compilation is not installation evidence. |

Remaining work must close one of these concrete gaps. Do not restart completed
checks because an unrelated interactive phase failed. Desktop-dependent checks
must respect the user's working session; no new consent prompt, system setting
change, Explorer restart or GPU reset follows from this checkpoint. Neither
stage is accepted while its required evidence is missing.

Execution checkpoint at 2026-10-24 15:59 UTC: all owned native checks are
terminal. Session input occurred 171 ms before the read-only idle query, so
desktop-dependent acceptance remains deferred to avoid interrupting work.
A bounded inspection of the disposable reference confirms that its timeout
waits for the renderer's rebuild-pending flag despite arriving prepared frames;
it does not establish a cause or justify a changed capture yet. No new product
defect or safe replacement for the missing physical/reference evidence is
established. Continue from the open criteria above when the required environment
is available; do not repeat completed resource checks or unchanged source runs.

### Implementation history

The user bug batch is built as `5D8D5258` with 123 passing optimized regressions,
successful native Settings/Host checks and a compiled portable/installer package.
[Bug-batch evidence](../verification/user-bugs.md) owns its exact hashes and
validation limits. It adds executable exclusions/restoration, process inspection,
captured totals, clearer native UI and traffic-source ranking, plus load-path
accumulation and explicit unknown-owner endpoint traffic. It does not silently
accept the older platform gaps or claim a new elevated bandwidth measurement.

Active user bug batch (2026-10-24): Enable whole-PC capture must request
administrator consent for unavailable tracing and report cancellation or failure.
Reuse the existing collector command; preserve a usable
ordinary UI after cancellation and keep saver/preview/configuration unattended.
City transfers need native progress, clear compressed/installed size labels,
responsive cancellation and a readable grouped status bar. The user also reports
intermittent UI stalls and requests a subagent diagnosis against rust-win32-ui
and Goz's `docs/plans/window-architecture.md`.
Lead owns `app.rs`, `app/status.rs`, `app/work.rs`, capture integration, documents
and all builds/runs. The status-bar implementer owns `host.rs` and `host/status.rs`;
it consumes `Application::status_bar() -> app::status::Summary` and invokes the
existing `IDM_CANCEL_CITY` command. The download implementer owns `geolocation/dataset.rs`
and `http.rs` and reports required Application/Work changes to lead.
A separate read-only reviewer traces UI waits and long work, without broad
architecture redesign or duplicate review of unchanged subsystems. One coherent
build/check batch follows compatible fixes; existing evidence remains preserved.

Final test A026FE47 completes all 36 native 200-observation resource checkpoints
off-screen in 460.03 seconds, with valid allocation counters and all eighteen
renderer-detach GPU totals zero. The existing wrapper's explicit native-only
mode imports complete source destination manifests while preserving that source's
timing failure; it produces no matched comparison. All six scene/extent model
checks pass. One of 54 GPU timing batches retains two pending samples. No
production change or rebuild is needed. See [native resource coverage](../verification/matched-map.md#native-200-observation-resource-coverage)
for measurements and limits. The failed 1,000-observation source export lacks
complete destination manifests and is rejected before launch; do not invent its
missing expectations or treat the 200-observation result as that workload.

The final-release live exploration journey now passes off-screen in
`V:/temp/netmap-native-exploration-20261024-e/`: ten native/UIA checks, exact
same-tuple reconnect, selected ended/live coexistence, expiry without selection
retargeting and normal app/helper exits. A socket-only reproduction identifies
the earlier 10048 as harness disposal ordering; closing the zero-linger sockets
before their TcpClient wrappers fixes it without changing production code.
The existing script's off-screen option checks placement before show and during
the journey; no UAC, global input or Explorer change occurs. Physical input and
scanout are outside this result. See [the scoped evidence](../verification/stage2.md#live-same-tuple-reconnect-and-selection-retirement).

Memory policy update (settled, 2026-10-24): the user replaces the strict
lower-than-reference memory gate with efficient, bounded memory use. The
[resource acceptance criteria](#resource-acceptance) below own the revised
contract. Preserve measured reference differences as diagnostics; earlier
shortfall/waiver and strict-reduction conclusions in this history are superseded.
This change does not accept unverified resource lifetimes or other stage gates.
The actual packaged Host completes a focused off-screen notification journey
with unchanged map HWND/view/geometry, current restricted-capture status and
normal exit. Initial/resumed memory samples have warmup/live-fact confounds;
they do not establish savings or a leak bound. See
[idle evidence](../verification/matched-map.md#idle-driver-trimming-and-resumed-rendering).
Current broker source integration is verified on D38B1074/A026FE47 in run m:
all nine measured native cells, pause with retained exact selection, complete new
authenticated epoch with selection cleared, both valid sequence records, final
fixture exit zero and two natural collector exits zero. Last-subscriber process
exit to collector exit observations are 6.65 and 8.00 seconds; collector 1's trace
is absent from the elevated inventory before collector 2 starts. The saver exits
zero after only 250 ms of observed subscriber-only time, so that phase and the
overall wrapper remain incomplete. The corrected wrapper records independent
`BrokerSourcePassed=true` without converting the saver result into a pass.
All owned runs are terminal; no additional UAC or desktop operation is launched.

Execution correction (settled, 2026-10-24): the user directs completion without
more procedural questions. The earlier blocked checkpoint is superseded.
Lead owns broker integration, all builds/processes and this plan; the retained
renderer owner owns only routes.rs/device.rs for an evidence-led memory batch.
Reuse frozen fixtures and existing checks. Collect compatible fixes before a
build, do not repeat the integrated review, and do not request a memory waiver
as a substitute for engineering work. Elevation remains limited to the actual
collector requirement; no installer, GPU reset or system mutation is added.
Current outcome batch: the corrected frozen broker attempt k waits at Windows
consent without starting a supervisor/collector/saver. Lead stops only its exact
owned wrapper and writes the existing stop marker, preventing delayed approval
from starting work. No repeated prompt is launched. The retained renderer owner
finds no further source-owned duplicate in routes/device; blanket active-frame
purges could evict required glow caches. One cfg(test)-only cache-budget probe
tests spare-pool retention through the existing off-screen active100/4K fixture
before any production cache policy is considered. Optimized test FFF5154D builds
in 96 seconds and passes 107 ordinary tests; formatting/all-targets Release
Clippy pass. The optional 64-MiB budget is applied once and read back exactly in
`V:/temp/netmap-cache64-offscreen-20261024-a/`; this experiment is not production
policy. The experiment completes in 53.70 seconds: private mean 158.379 MiB
versus prior uncapped 160.342 MiB; dedicated GPU allocation remains 128.141 MiB.
This small difference does not justify a cap or close acceptance, so the hook is
removed. Lead is sole builder. A separate bounded scope trace confirms both cold controls
exclude decoded World; no geography-byte subtraction is justified.
The retained product batch instead adds documented DXGI trimming only on the
existing display/session/power available-to-unavailable edge. Frame wakes retire
first; caches, targets, view and selection stay owned. A focused independent
delta review is clean. Formatting/Release all-targets Clippy pass; final test
build A026FE47 completes in 196 seconds and passes 107 ordinary tests. All twelve
existing off-screen trim/resume cases pass in 28.60 seconds; every resumed BMP
is byte-identical to its preserved pre-trim counterpart, and retained cache
identities/target count are unchanged. No active-frame cache purge or scheduler
is added. The normal production build completes in 71 seconds; Release D38B1074
is 1,547,776 bytes, with byte-identical EXE/SCR, ZIP and compiled per-user Inno
Setup installer in `artifacts/packages/20261024-143633-436-853752ab/`.
Installer SHA-256 595869ED092FE4FD6F624A62C798D5FF8FE1F3B352E2679216AD70276195E0E1;
ZIP E4E0355E104D2C0260C07672315523C1C9B91D6DCEA7724B86B96C2728531581.
The installer is built, not installed. Idle savings are not quantified; current
physical/broker and active-memory acceptance gaps remain open. All owned runs
are terminal, and no further consent or desktop operation is launched.

Current batch (2026-10-24): collector token queries and renderer allocation
changes are built together. Formatting and all-targets Release Clippy pass;
preserved optimized test 5B6F4ADF passes 107 ordinary tests, with 27 native opt-ins
ignored. The combined all-targets Release build takes 138 seconds. The retained
native regression covers the actual current-token identity/elevation query;
TokenElevation uses a direct typed four-byte record, while variable-length
TokenLogonSid retains aligned storage. Earlier failed builds and native error-24
evidence remain in [connection verification](../verification/connections.md#remaining-integration).
No authorization policy changes.

Production Release A461327D is 1,543,680 bytes. Its byte-identical EXE/SCR payload,
ZIP and compiled Inno Setup installer are in
`artifacts/packages/20261024-110358-559-292bc7d0/`; the installer is built, not
installed. The normal production-feature package build and all-targets build
have distinct hashes; broker run d uses private all-targets product 1EF9FF0A and
test 5B6F4ADF. The user approves the waiting consent prompt; run d starts and
proves measured native cells, then its saver is dismissed. Corrected wrapper run
f on packaged A461327D proves eleven seconds of saver-only subscription and a
natural collector exit 7.13 seconds after the saver exits. Its replacement-source
assertion stops at initial incomplete coverage; the fixture now waits within its
existing bound. Preserved test 7925B3A0 passes 107 ordinary tests. Subsequent run g
exposes test-only Work retirement waiting on deliberately retained UI facts.
The fixture correction keeps all retirement join handles with the continuing
Work owner while retiring the old source; production behavior is unchanged.
Optimized test AA0DEEBB builds in 119 seconds and passes all 107 ordinary tests;
formatting/all-targets Release Clippy pass. It is preserved in
`V:/temp/netmap-broker-retirement-20261024/`. This correction still needs its
focused native run; full broker acceptance is open. Packaged A461327D is unchanged.

User authorization covers the bounded allocation/collector/broker journeys and
brief attended screen saver/desktop checks, with prior saver settings restored.
Raw/Collector checks already pass on preserved test 5680939D; zero-loss native
allocation traces identify D2D group-layer, image/effect and gradient realization
costs. See [allocation evidence](../verification/matched-map.md#resumed-native-allocation-attribution-2026-10-24).
Reviewed routes.rs 68EBFE79 tightens conservative group-layer bounds and shares
identical halo gradient stops at their existing owner. The ordinary-desktop
measurement estimates 159.15 MiB map contribution versus the prior native
183.67–184.39 MiB, but still exceeds the reference's 144.05–144.92 MiB. Repeated
matched-pair acceptance remains open. Changed-renderer Navigation/Temporal pass
on 5B6F4ADF outside the command sandbox. Next: finish the focused broker
correction and remaining memory acceptance, then the authorized attended
journeys. Additional review rounds or test infrastructure require user approval.
Lead remains the single builder/process runner. Neither stage is accepted.
The user requests minimal screen disruption: keep builds/code checks in the
background, use off-screen rendering where the check remains equivalent, and
batch the necessary attended desktop/saver/input journeys into brief announced
sessions. Preserve their acceptance criteria; avoid visible test launches while
the user is working. All owned native test windows have exited.
The user resumes unattended work and requests no questions. Keep UAC and
attended desktop checks deferred until they explicitly say they are ready.
The existing resource fixture now has an opt-in off-screen host position, with
actual native bounds checked outside the virtual desktop. Optimized test
70876E40 builds once in 114 seconds and passes 107 ordinary tests; formatting,
all-targets Release Clippy and wrapper parsing pass. Twelve visual counterparts
complete off-screen in 23.96 seconds; root inspects all twelve native images.
See [quiet rendering](../verification/matched-map.md#quiet-native-rendering).
Production/package A461327D is unchanged. Off-screen control/device/map
diagnostics complete with three checkpoints each: mean Private Bytes is 2.08,
57.03 and 160.34 MiB respectively. This gives a 158.26-MiB deterministic map
increment and identifies a 54.94-MiB blank-device startup increment, without
proving on-screen equivalence or meeting lighter-memory acceptance. No new
source matrix or profiler/elevated session runs.
The test-only broker restart now shares its existing retirement queue and
transfers that queue's join handle to the continuing Work owner. Creating a
second queue could otherwise leave duplicate guards pinning each other.
Formatting/all-targets Release Clippy pass. The user then authorizes UAC;
optimized test 6B152D32 includes this correction and passes 107 ordinary tests
(27 native opt-ins ignored). See the focused broker outcome below. Physical
presentation, the complete broker journey and lighter-memory acceptance remain
incomplete.
The affected 100-observation idle/active/mixed resource-cycle journey now also
completes off-screen on 70876E40: 36 checkpoints across 1080p/4K, with zero GPU
allocation after all 18 detaches. Attached private cycle 0→2 changes range from
−0.20 to +3.93 MiB; this single process does not establish leak freedom. One GPU
timestamp batch has explicit gaps. See the quiet-rendering evidence above.
No larger source baseline is retried and on-screen memory acceptance stays open.
Latest attended checkpoint: user-authorized UAC runs h/i stop before collector
startup on trace-inventory timeout/nonzero exit. The wrapper now preserves that
command's raw output and exit status without changing its five-second bound.
Run `V:/temp/netmap-native-broker-20261024-j/` on packaged A461327D and test
6B152D32 reaches measured traffic in all nine native cells, actual production
Capture complete status, rejected ordinary pipe writes and the corrected paused
phase with selection retained. The saver exits during subscriber-only survival,
so replacement-source/selection-clearance and complete acceptance remain open.
Collector 1 exits naturally with code zero; no second collector starts. All
owned processes are closed. No further screen-covering attempt is launched in
this batch. Both stages remain incomplete; preserve the physical/platform and
resource/reference gates rather than replacing them with off-screen passes.
Offline follow-up moves ordinary product-window closure before saver startup;
the measured native fixture bridges the collector subscription until the saver
starts. This avoids closing another visible window during the saver's
deactivation-sensitive phase. The eleven-second survival and five-second grace
assertions are unchanged. Parsing/diff checks pass, but this revised order has
not run natively and the cause of run j's dismissal remains unproven. No rebuild,
UAC retry or additional review round is launched for this script-only change.
Resumption checkpoint: three subsequent goal turns leave the same attended and
resource-acceptance blockers unresolved. No owned build/test/collector is live.
The goal is marked blocked, not complete. Resume with an idle attended broker/
Windows session using the preserved 6B152D32 fixture and corrected wrapper, plus
the user's resource-acceptance decision on the measured 14–15 MiB shortfall.
Preserve larger-reference failures and all other physical/platform gates; neither
this decision nor a broker pass by itself completes either stage.

Earlier release/package checkpoint: A60AF2EB (1,540,608-byte
EXE and byte-identical SCR). Settings accessibility passes all seven checkpoints
after a native Categories label fixes the stock provider's mistaken Search-label
association. The ineffective dialog COM annotation is removed. See
[Settings evidence](../verification/settings.md#native-accessibility-provider-check).
Focused resource follow-ups pass on unchanged A60AF2EB. Twenty visible Settings
reopen cycles hold process handles at 482; GDI stays within 24–25 and USER within
42–44 during measured cycles. This does not reproduce sustained per-dialog GDI
growth. Private memory rises by 3.57 MiB through final idle with changing live
facts, so allocation ownership and leak freedom remain unproved. See
[Settings lifetime evidence](../verification/settings.md#settings-reopen-resource-follow-up).
A separate single-query city-profile run identifies both exact MMDB mappings:
country has 466,944 resident bytes and city 966,656, independently of their
virtual/file lengths. The wrapper now distinguishes documented file mappings
from pagefile/physical mappings; the earlier error-1006 records stay unavailable.
Both wrapper-only changes have clean focused review; no Rust rebuild is needed.
The final ordinary timing follow-up passes Navigation on preserved optimized
test 5680939D: 24 owned-dispatch-to-last-matching-Present-return samples have
median 33.017 ms, nearest-rank p95 49.747 ms and worst 66.418 ms. This includes
the existing message pump and explicit repaint, excluding physical input, OS
input queues and compositor/display latency; it is not a matched-source latency
comparison. See [timing scope](../verification/matched-map.md#owned-navigation-input-timing-2026-10-24).
One optimized build takes 76 seconds and Navigation 14.60 seconds, within the
five-minute estimate. Formatting, all-targets Release Clippy and focused timing
review pass. Temporal/source matrices are not repeated; cfg(test)-only changes
leave product/package A60AF2EB unchanged.
The corrected dynamic/temporal map journeys pass on preserved optimized test
7142D77A; root inspected all 22 correlated full-target images. Actual dataset
rollback/retry, open-Settings availability changes, held-install fallback and
canonical/backup restart all pass on preserved test 3126C73B. See
[map evidence](../verification/matched-map.md#native-dynamic-navigation-and-temporal-presentation-2026-10-24)
and [transaction evidence](../verification/stage2.md#dataset-transaction-lifetime-and-settings-availability).

Scoped final-product accounting completes 19 phases, both parents and three
two-display Preview lifecycles, all exiting 0. Their original mapping-residency
queries remain unavailable; the separate follow-up above supplies one later
scoped observation. Changing live facts and cold/warm differences prevent
isolated allocation or leak-freedom claims. See
[component accounting](../verification/matched-map.md#scoped-ordinary-product-component-accounting-2026-10-24).
Formatting, final all-targets Release Clippy and native corrections pass. The
106 ordinary tests pass on 3126C73B; the later correction changes capture
instrumentation and a native label, with no pure-rule change. Both optimized
test builds take 77 seconds; final product compilation takes 45.28 seconds.
Focused source reviews and affected correction deltas are clean. Original
provider failures, stale-buffer captures and hidden-start accounting failure
are preserved separately; no failed source matrix is retried.

The ordinary profiler follow-up runs installed VSDiagnostics help successfully,
but finds no supplied native-memory CLI configuration or documented snapshot
recipe. The native heap UI path remains unverified and needs a supported
interactive session; no profiler session or IDE is launched. Direct3D 11's
documented device-loss test forces an adapter TDR, affecting other Direct3D apps;
no scoped device-removal hook is established for NetMap's D3D11 device. Actual
device-loss acceptance remains deferred, not replaced by a fake HRESULT test.
See [remaining platform proof](../verification/stage2.md#deferred-unattended-tooling-boundaries).
The remaining acceptance depends on the deferred allocation/collector work and
attended Windows behavior, with scoped ordinary measurement gaps retained.
The approximately 184 versus 144–145 MiB isolated map-contribution objective is
still unmet. Both stages remain incomplete; no UAC, installation or attended
step has run. Continue from the deferred checklist, not another unchanged map
or source sweep. The built installer/ZIP is in
`artifacts/packages/20261024-073148-008-8c5a63d2/`; it was inspected, not installed.

Historical unattended checkpoint (2026-10-24): goal blocked pending the user's return or
an authorized environment change. The same deferred elevation/attended
dependencies remain across the resource/timing, profiler-boundary and current
checkpoint turns. No owned app, profiler or build remains running. Existing
ordinary-token evidence still reports collector access denied (error 5), and
the lower-map-memory objective is unmet. Resume with the consolidated
[deferred checklist](../verification/stage2.md#deferred-until-the-user-returns),
starting with allocation attribution and the real elevated collector/broker
journey. Preserve all failed source cases and scoped evidence; neither stage
is accepted and no requirement is waived. Do not restart unchanged matrices,
repeat integrated review or manufacture substitute passes while these
dependencies are unchanged.

The preceding unattended lifetime batch passes on preserved
optimized test 61160460 in `V:/temp/netmap-lifetime-20261024-d/`. Actual Desktop
disable-before-delivery and repeated recovery coalescing pass at 128x, using real
discovery, preference saves and WorkerW parenting. Accepted pending-save Host
close passes for normal commit and real five-second fallback; last committed
preferences survive the latter byte for byte. The affected Settings Reopen case
also passes. See [Desktop evidence](../verification/stage2.md#desktop-disable-and-delayed-recovery)
and [save-exit evidence](../verification/stage2.md#pending-save-host-exit-and-fallback).
One combined optimized build takes 73 seconds; formatting, all-targets Release
Clippy with the existing dead-code exception and 106 ordinary tests pass, with
20 opt-ins ignored. Focused lifetime review is clean. Product/package D779778C
is unchanged; no owned process/build remains and no UAC or attended step ran.

The preceding visual-family/pending-save batch completes
in `V:/temp/netmap-visual-settings-20261024-c/` on preserved optimized test
D124A0C6. Twelve source/native 1080p pairs complete without case failures;
root inspected all twenty-four full-target images. Geography, outlines, fills
and destination/highlight placement agree in these settled views, with the
recorded establishment-guide/text differences. Actual pending-save/modal
close/reopen passes, including the newer dialog surviving the older OK intent
and actual committed disk preferences. See [visual evidence](../verification/matched-map.md#matched-visual-families-2026-10-24)
and [pending-save evidence](../verification/stage2.md#settings-close-and-reopen-during-an-actual-pending-save).
Formatting, all-targets Release Clippy with the existing dead-code exception
and 106 ordinary tests pass, with 17 opt-ins ignored. Both focused reviews are
clean. Product/package D779778C is unchanged. No owned process/build remains;
no UAC, installation, registry change or attended input was used.

The preceding local-lookup/text/Preview batch remains preserved on F47D775F in
`V:/temp/netmap-acceptance-20261024-b/`; its evidence retains that binary's scope.

Completed lifetime batch ownership: `connection_exploration` delivered the
private Desktop driver/gate/wrapper; `desktop_native` extended the retained
Settings driver/gate/wrapper and existing shutdown observation helpers. Lead
owned shared registrations/hooks, documentation, build and runs. One combined
build and focused review sufficed; no correction rebuild or failed retry. The
roughly twenty-minute batch stayed within the 20–30 minute estimate. Native
Desktop takes 3.52 seconds; the commit case takes 0.51 seconds; the fallback
reaches its existing five-second deadline. These remain pre-storage save and
controlled recovery-message proofs. Actual atomic-commit interruption, Explorer
restart/topology, physical input/DPI and whole-product resources retain their
separate scope. UAC/attended acceptance is deferred; memory acceptance is unmet.

The current completion-evidence audit is finished at
`V:/temp/netmap-integrated-review/current-completion-audit.md`. It accounts for
both specifications, named journeys and all twenty optimization rows without
repeating the completed product review. Its four ordinary-token priorities now
have the scoped results linked above. The lower-memory objective, full matched
larger scenes, complete product/collector totals, physical input and actual
Windows setting delivery remain incomplete. Lead remains the sole builder and
project-document editor.

Completed batch ownership: `map_resource_checks` kept coupled navigation,
temporal rendering and capture corrections together; `desktop_native` owned the
dataset lifetime/availability driver; `hosting_settings` owned provider diagnosis
and the native Categories-label correction; `connection_exploration` owned scoped
component accounting. Lead owned shared seams, builds, runs and integration.
Independent reviews overlapped implementation; correction reviews stayed within
their affected contracts. Two coordinated Rust build rounds were necessary:
native observations exposed a stale capture buffer and a provider association
that a source-only review could not establish. No product architecture or
framework was added. The roughly forty-minute map/dataset integration round
stayed near its revised 35–45 minute estimate; the provider diagnosis exceeded
its initial 10–15 minute standalone estimate and ran alongside that work.

The next useful memory diagnostic is settled: installed WPR VirtualAllocation
with WPA Commit Stack analysis, recorded before first native Device creation.
Root confirms the installed profile list; Microsoft's recording workflow needs
administrator access, so recording is deferred with UAC. No tracing/profiler,
registry/service or installation action was attempted. D124's emitted PDB is
preserved before subsequent builds; Release symbol quality remains unverified.
See [allocation-attribution next step](../verification/matched-map.md#next-allocation-attribution-step).
Do not rerun unchanged failed source arms or infer a cause from coarse counters.

Real shared MMDB loading, two production local origin lookups and Scene work
complete across a genuine map-HWND gap; current version/rows, fitted/nonfitted
view invariants and exact accepted-model Present all pass. The native test exits
0; its wrapper initially rejects Rust's prefixed output. The corrected parser's
exact validation passes against the preserved logs/dataset, without a native
rerun or rewriting the original Passed=false record. The affected existing
Scene/target-gap case also passes. Late origin replies are tested after Ready;
pending id/version guard discrimination remains the pure tests' scope.

Settings' actual Preview command now passes with the packaged SCR and with the
adjacent file absent. The owned saver covers both connected displays and exits
0 on its owned WM_CLOSE; missing-file error delivery leaves Settings usable and
preferences unchanged. An initial harness null-value failure is preserved;
guarded process enumeration and full failure diagnostics precede the passing
run. No Windows saver selection or installation is performed.

The paired blank-presentation/text diagnostic measures 56.52/60.51 MiB private
memory: the actual default DirectWrite overlay adds 3.99 MiB. Its small startup
increment does not explain the earlier approximately 40 MiB map-contribution
shortfall. Geometry/effects/runtime retention remain combined; resource
acceptance stays open. See [text diagnostic](../verification/matched-map.md#production-text-startup-diagnostic-2026-10-24)
and [local/Preview evidence](../verification/stage2.md#local-mmdb-and-origin-results-across-target-replacement).
The updated rust-win32-ui guidance remains mapped onto the established owners.

Completed batch ownership: `map_resource_checks` delivered the existing native
fixture/wrapper and disposable reference capture helpers/wrapper; `desktop_native`
delivered the private Host/Work pending-save fixture and wrapper. Lead owned
shared registrations, integration, documentation, all builds and native runs.
One reference build (91.6 seconds) and one optimized Rust test build (74 seconds)
were sufficient; no correction rebuild or unchanged failed matrix rerun. The
roughly 20-minute batch remained within its 20–30 minute estimate. Native checks
take 23.63 seconds for the twelve images and 0.85 seconds for pending Settings.
Source preparation/readback bounds remain twenty seconds per case. The static
full-turn pairs normalize to the same viewport; they do not prove a gesture.
Physical/system High Contrast, motion, input and resource acceptance remain open.
On 2026-10-24 the user confirmed using the reread updated
rust-win32-ui skill: apply its ownership, native-control, responsiveness and
proportional-verification guidance to existing owners, without architectural
changes merely to match its reference module names or a prototype.

Previous completed batch on 727C2E3E is preserved in
`V:/temp/netmap-discriminating-20261024-a/`: the memory trio and native shutdown
results below retain that binary's scope.

The fresh native control/presentation/full-map trio uses identical imported
active-100/4K facts and 30/40/50-second endpoints. Mean private memory is
2.21/56.76/186.37 MiB. Blank production device/presentation first use adds
54.55 MiB; the full-map residual above it is 129.62 MiB. This is one diagnostic
trio, not independent repetition or allocation-ownership proof. World, geometry,
effects, text and differing frame behavior remain combined in that residual.
See [presentation diagnostic](../verification/matched-map.md#device-and-presentation-diagnostic-2026-10-24).
No renderer redesign is justified yet. The earlier never-map comparison remains
terminal: three native pairs and two reference pairs complete, with reference
treatment 3 failing before sampling. Its unmet private-memory objective and
scope limits remain recorded; do not repeat that unchanged source failure.

The actual Host WM_CLOSE path now passes with a genuinely outstanding WinHTTP
body read: window removal 16 ms, Request cancellation and callback reclamation,
cooperative Work finalization 73 ms. The separate cancellation-ignoring gate
reaches the existing five-second fallback (4.712 ms deadline lateness); process
exit/removal observations are recorded separately. All jobs use Work. The
private plain-loopback setup does not prove HTTPS or dataset commit integrity.
See [shutdown evidence](../verification/stage2.md#close-during-pending-io-and-uncooperative-work).

Completed unattended batch: `map_resource_checks` exclusively owns the resource
fixture/wrapper and adds a `text` diagnostic using the actual production speed
overlay above the blank Device baseline. Use existing Map preparation with no
World or arranged geometry; preserve the prior trio and keep startup attribution
separate from allocation ownership. `connection_exploration` exclusively owns
`app/native_checks.rs`, `app/work/native_checks.rs`, `host/native_lifetime.rs`
and the native-host wrapper. Extend the existing map-target-gap journey to real
local MMDB loading/lookup, versioned availability/origin/Scene acceptance and
replacement presentation, using the retained owned city database. All jobs use
Work; no public discovery, repeated download or product test mode is needed.
Shared contracts, documentation, builds and native runs remain with lead.
Independently, `hosting_settings` exclusively owns `tests/native-settings.ps1`
for a focused opt-in Screen saver Preview journey, bypassing the completed
general Settings loops. Use fresh owned copies of the frozen packaged EXE/SCR
and a missing-SCR case. Invoke only Preview through the real native page/Work
command; identify the exact copied SCR process and close only its owned HWNDs.
Verify async success/failure, retained Settings usability and unchanged saved
preferences. No global input, installation, selection or registry writes.
The batch required two optimized builds: focused review strengthened exact
model observation and prevented accidental public discovery in the local-only
fixture. Script-only corrections addressed prefixed Rust output and nullable
process enumeration. Preserve all failures; do not repeat the successful native
lookup or completed resource matrices merely to obtain another green wrapper.
Keep UAC and attended acceptance deferred. Next substantial unattended work is
the missing matched visual families and remaining memory/component attribution,
or pending-save/file-integrity integration; existing local load/lookup is not
an actual city installation across the gap.

The existing blocked dataset-replacement/restart check also passes on preserved
727C2E3E in `V:/temp/netmap-native-integrity-20261024-a/`. It uses the retained
126,998,165-byte city MMDB, preserves its exact hash, checks old reader/version
and backup recovery after replacement failure, then successful reopen/retry.
The isolated temporary directory is empty afterward. This checks file recovery,
not interruption of an install during native Host shutdown. Older entries below
retain batch history.

Implementation is authorized through both planned stages. On 2026-10-23 the user
explicitly authorized starting Stage 2 while Stage 1 acceptance remains open.
This supersedes the strict implementation sequence, not either stage's acceptance
criteria. Stop repeating unchanged failed reference runs; retain their evidence.
The user will be away: defer every UAC prompt and user-attended check until the
final acceptance checklist. Continue implementation and unattended checks; do
not treat deferred checks as passes or launch another elevation meanwhile.

Current handoff (2026-10-24): both stages' source is integrated. The final
six-specialist review's seven consolidated findings are fixed, with a clean
focused correction delta. Optimized tests, native host transitions, two-target
renderer pixels/lifetime, Settings and installer compilation pass. The current
100-observation resource journey completes all 36 phases and GPU timing batches
without explicit timing gaps; neither stage's complete acceptance is
claimed. [Stage 2 evidence](../verification/stage2.md) records the current binary,
package, checks and remaining work. The batch assignments and earlier build/run
entries below retain investigation history; do not restart completed batches
or unchanged failed reference runs from those entries.

Current unattended acceptance batch: `connection_exploration` owns only
`tests/native-exploration.ps1` (real loopback rows/selection/retention), and
`hosting_settings` owns only `tests/native-settings.ps1` (optional Stage 2 page
journey through the existing harness). Lead owns documentation and runs both
against frozen Release `2C0E2568809BC2DA91DA33E5E612BEB58DB1709983AA971DF6F0364EB55564C5`.
No UAC, topology change, installation or Windows screen saver selection is part
of this batch. The first exploration attempt has a failed UI Automation pattern
precondition; preserve its evidence and inspect native accessibility before
changing the harness. Desktop freshness's focused regression/review and 100
native transitions pass; see Stage 2 evidence. Package the final binary after
the acceptance batch, preserving earlier packages and failed run evidence.
Hosting Settings journey now passes on that frozen binary (selected display,
Cancel/Apply/reset, retained HWND/owner, Screen saver status/actions without
invocation). Exploration proves cell text and live selection through fade but
its subsequent live-grid scan raced row removal. Its harness is being corrected
as one read/selection batch. The diagnostic also found the stock ListView proxy
using zoom text as its accessible name; lead's native annotation fix uses the
existing accessibility owner and has a clean focused review. Final Release
`4C2D3A371FA18A6A12F7288BC7F0E329992DF546F924F45B0FF5AFD3E237295D`
verifies that exact stock-provider name, live selection through fade and clearing
on closure. The native socket driver then receives Windows error 10048 on
same-tuple reconnect; ended/reconnect acceptance remains open. Preserve the failed
run, without repeating unchanged socket-reuse attempts. Formatting, explicit x64
all-targets Release Clippy and installer compilation pass; current package and
scoped native results are recorded in Stage 2 evidence. No UAC or attended check
was launched.
Resumption: current product source and package are frozen. Do not repeat the
completed Settings/100-cycle/resource matrices to re-establish their stated
scope. Remaining unattended integration work is identified in
`V:/temp/netmap-integrated-review/acceptance-gaps.md`: deterministic native
ended/group selection where actual tuple reuse is unavailable, concurrent saver
foreground suspension, and application replies crossing presentation gaps.
Full resource/visual acceptance and the deferred UAC/attended checklist remain
open. The latest exploration script's final change preserves partial evidence;
both script parsers pass, without another native run.

Completed native integration batch (2026-10-24): lead extracts the existing
typed reply acceptance from queue polling into `Application::accept_reply`,
without changing reply behavior. `connection_exploration` exclusively owns new
test-only `app/native_checks.rs` and `host/native_exploration.rs`; lead registers
their modules and one scoped test hook after normal Host/control creation. The
ignored fixture uses accepted Connections/Scene replies, Model/Rows, actual map
hits and native in-process ListView notifications for controlled geography,
ended identity, pending lookup and expiry. It supplies no product fixture mode,
alternate routing/grouping or ad hoc worker. Root alone builds/runs with a bounded
owned-process watchdog. `desktop_native` exclusively owns new test-only
`host/native_foreground.rs` and `tests/native-host-integration.ps1`, reusing that
application fixture for the real `/s` child, actual foreground notifications,
normal and modal-Settings drawing gates. Lead owns optional test-only actual
Present-attempt and successful-frame observations in Map/Renderer/Device; they
are absent from the product binary. Queue delivery across a target gap remains
a separate acceptance item. Lead also removes redundant graphics-constructor
objects that existed only to prove APIs already used by Outlines/Routes. This
removes unused startup work; no measured memory saving is inferred from it.
The focused native-integration review is clean after its observer correction.
Formatting/Clippy pass, optimized suite `10664` passes 106 tests with 12 opt-ins
ignored, and all three selected native checks pass in
`V:/temp/netmap-native-host-integration-20261024-final/`. This covers controlled
geographic/row identity and both split orientations, actual `/s` foreground
suspension/resume in normal and Settings-modal operation, and retained renderer
pixels/two-target lifetime. Final package product hash is
`D779778C0C1AEE9C9D57D518516158B203255DD5BAB68B11087BDA9F61301880`;
the test binary is `C7305C850126DCAE2C64935BB6A1FCE588CA88AE27DFF13BE9C542E5B1351FFB`.
No UAC, installation or attended input was used. See Stage 2 evidence for scope.

Resumption after that deliverable: source and current package are frozen, with
no pending build/native process. The next resource measurement must change its
control: `V:/temp/netmap-integrated-review/map-contribution.md` establishes that
all 18 current visible/hidden private deltas are larger than the reference, but
the warmed baselines and different geography/model lifetimes prevent whole-map
attribution. Root independently verifies those pairs. Do not repeat the unchanged
matrix or infer map savings from lower total process memory.
`V:/temp/netmap-integrated-review/cold-control-seams.md` locates the exact early
reference-capture and native pre-World branches for a fresh never-map control
versus production-map treatment using the existing exported active-100/4K facts.
That changed measurement is prepared only, not implemented/run. Keep the sibling
TinyTorrent2 untouched; any reference fixture edit belongs to the disposable
copy. Remaining endpoint/target-gap and genuinely pending operation checks also
stay open, with UAC/attended acceptance deferred until the user returns.

Current resource batch (2026-10-24): `map_resource_checks` owns only
`src/map/renderer/resource_checks.rs`, `tests/native-map-resources.ps1` and the
disposable reference capture files identified in `cold-control-seams.md`.
Lead owns integration, documentation and all builds/native runs. Settled
measurement contract: fresh never-map and production-map processes import the
same accepted `active-100` facts and establish the same common host per app;
sample at 30, 40 and 50 seconds after that common setup. Treatment must be ready
before the first checkpoint or the run is incomplete. Record actual checkpoint
lateness, UTC, process age, common-setup age and treatment-ready age. No forced
GC, working-set trimming, screenshots, navigation or GPU-query setup before
primary samples. Country MMDB/runtime startup remains common in the reference;
world/model/renderer preparation belongs to treatment. Preserve source and binary
provenance before changing the disposable fixture. First build/run one pair per
application; if the comparison is valid, obtain three independent pairs, with
alternating launch order and no invented numerical acceptance threshold.
Expected work is one implementation/integration round plus focused fixes if
needed, roughly 20–40 minutes including bounded native sampling. This is a
fixture-only change; retain the frozen product/package and previous evidence.

Independent lifetime fixture batch: `connection_exploration` owns only new
test-only `host/native_lifetime.rs`, `app/work/native_checks.rs` and the existing
`app/native_checks.rs` helper. Lead registers their private modules and scoped
Host hook, with a cfgtest observation at the existing Scene acceptance decision.
The fixture keeps the real application Endpoint alive, completes a registered
Work job while the owned map target is absent, then creates a replacement target.
It must prove current/stale Scene delivery counts, retained model/rows/view/clock
and a successful replacement Present. Application remains the sole reply owner;
controlled worker delivery does not establish genuine pending I/O cancellation.
Lead batches its build with the resource fixture and runs only affected opt-ins.
Both focused reviews are clean after removing per-frame diagnostic sampling
from cold rendering. Reference Release capture build and Rust formatting,
Clippy and optimized test compilation pass. Native lifetime/affected exploration
and actual normal/modal saver checks pass on preserved test binary
`5306F59B6DAC26F6EE30597E42CA332894A5411CDD5CAC7FA372E3B72A9B010A`;
evidence is `V:/temp/netmap-cold-contribution-20261024-a/native-lifetime/`.
The frozen product/package remains D779778C. The changed cold comparison is
terminal with three native pairs, two reference pairs and one failed reference
treatment; the fresh comparison above records its unmet private-memory objective.
Reference prechange/current binaries are preserved beside their source and build
provenance. The first sandboxed reference restore failed with NU1301; the
ordinary-token build outside that tool sandbox succeeds. No UAC was used.

Current Stage 2 batch: lead owns startup, Application/Work contracts, Host integration
and all builds. Desktop/tray native operations and exploration native composition
are independent modules with exclusive editing owners. Collection continues to
have one owner; the collector-role seam must reuse it. Keep source snapshots and
map grouping authoritative, and preserve application-lived replies across hosts.
The pending elevated check is now terminal (session 44898, helper exit 1):
`V:/temp/netmap-collector-resources-20261023/result.json` contains measured resource
samples but reports test exit 101. Diagnose the failed assertion before claiming
collection acceptance; no repeated elevation is pending.
Current implementation ownership is split into independent batches; the lead
alone builds and runs native checks against stable inputs. Shared contracts change
only through the lead. Architectural prerequisites settle before dependent work.
At each completed feature batch or integration milestone, one independent
adversarial reviewer challenges its requirements, failure paths, integration,
ownership and material complexity.
Compatible fixes return to the same reviewer within affected scope; widen only
for concrete evidence. Independent implementation may continue while reviewed
inputs stay stable. Reserve `code-review deep` and its six specialists for the
whole integrated plan, then assign fixes to existing owners and rerun affected
checks. Retain concise review outcomes and unresolved risks here.

| Batch | Exclusive editing owner and files | Dependency / completion evidence |
| --- | --- | --- |
| Native collection correctness | Retained `etw_reference` agent: `src/connections.rs`, `src/connections/`, `src/app/work/trace_checks.rs`, `tests/native-trace.ps1` | Keep Snapshot/Publication and worker-launch contracts unchanged unless agreed with lead. Resolve System-context receive evidence without guessed process ownership; exact bounded native traffic and lasting identity/conservation checks. |
| Matched reference fixture | Retained `reference_baseline` agent: disposable `V:/temp/netmap-reference-20261023-a71c/` only | Repair the loaded-scene/fixed-extent fixture and provide one build/run handoff. No edits to TinyTorrent2, no operation of its running engine, no builds or native runs. |
| Matched NetMap resource checks | Fresh `map_resource_checks` agent: `src/map/renderer/resource_checks.rs` and `tests/native-map-resources.ps1` only | Match the reference scene facts, render extents and phases through the production renderer; provide test-only checks and one build/run handoff. Lead registers the test module and alone builds/runs it. No production behavior or dependency changes. |
| Stage 1 adversarial review | Fresh `stage1_review` agent: read-only product inspection; `V:/temp/netmap-stage1-review/review.md` only | Review retained Stage 1 requirements, execution paths, integration, ownership and material complexity against stable product source. Separate defects from missing acceptance evidence; compatible fixes return to this reviewer. |
| Application and native presentation integration | Lead: Application/Work/Host, persistence, resources, project docs and packaging scripts | Own shared interfaces, Release placement correction, integration, sole builds and all native execution. |

The collection owner must not edit application/hosting contracts, and the lead
must not edit collection-owned files while that batch is active. Reference work
has no product-source dependency. Reuse each agent for related follow-ups.

The completed Stage 1 integration review and focused correction delta are at
`V:/temp/netmap-stage1-review/review.md`. Confirmed correction work includes
per-kind destination markers and wide selection rings, capacity for a final
placement write during simultaneous city/settings work, direct native detail
and origin commands, and drawing suspension for inactive display/session.
The completed review also identified transient hover on origin
changes, selected-route rebuild priority and the missing transferring count.
The lead has integrated these seven corrections, with durable marker/count,
worker-admission, origin-hover and presentation-state regressions. The same
reviewer has cleared the affected source contracts. The integrated Release suite
passes 93 tests, with ten native/network opt-ins; the native renderer confirms
three offset directional marker colors and High Contrast ink. Current Release
Settings (including real keyboard input and Origin routing), five-launch exact
placement and foreground navigation/detail-menu journeys pass. See
[correction evidence](../verification/stage1-corrections.md) for scope and paths.
Full stage acceptance remains pending. Matched resource checks are registered test-only
work and do not add a product fixture mode.
The correction review caught and removed a fatal startup dependency on optional
session notifications. Microsoft also documents that the retained flip-model
swap chain cannot return `DXGI_STATUS_OCCLUDED`; native session/display/suspend
facts own drawing availability. This platform applicability correction removes
the unused status-test mechanism, with notification failures shown as monitoring
limitations while the map remains usable.

The repaired reference fixture's Release build passed. Its first 100-peer run
at `V:/temp/netmap-reference-20261023-a71c/artifacts/evidence/Capture-peers-b9ad491f-e5a2-4333-bfd3-adee277c4f59/`
failed its idle-route assertion during a restore callback before the new renderer
was prepared. The readiness correction was rebuilt. The next run at
`V:/temp/netmap-reference-20261023-a71c/artifacts/evidence/Capture-peers-bbddd442-2be1-40e0-9d6b-528c96fd30c1/`
completed 26 fitted memory/GPU phases with zero GPU-counter errors, including
loaded 3840x2160 active scenes, before the source's Europe-zoom settling check
timed out. The partial evidence is preserved. The subsequent run at
`V:/temp/netmap-reference-20261023-a71c/artifacts/evidence/Capture-peers-517a2496-8ee7-4db3-9009-6c71fa8bb01f/`
completed all 36 fitted memory/GPU phases for 100-connection idle, active and
mixed scenes at 1920x1080 and 3840x2160, with zero counter errors. Two source
4K navigation journeys still timed out with pending geometry rebuilds; they
remain failed, independently of the completed fitted matrix.
The XAML image capture was ancestor-clipped. A separate images-only run at
`V:/temp/netmap-reference-20261023-a71c/artifacts/evidence/Capture-peers-52b0c8b2-e13d-4f20-88d9-7e467a61c533/`
passed six full-target readbacks through the unchanged prepared renderer and
its existing device/palette. The inspected 4K active image contains the full
world. These images exclude XAML overlays and physical 4K presentation, and
their allocations occur outside the resource measurements.

The first matched native run at
`V:/temp/netmap-matched-dark-100-20261023/` failed the active 4K Europe-4x warmup
after 26 fitted phases. Shared outline deferrals were invalidating route glow
and repeatedly spending the preparation allowance before remaining rebuilds
could finish. The retained renderer now invalidates glow only when one of its
own paths or halo realizations changes, while preserving the existing view,
model, origin, palette and DPI invalidations. The same independent reviewer
cleared this focused correction. The corrected run at
`V:/temp/netmap-matched-dark-100-glowfix-20261023/` completed all 36 memory/GPU
phases and six image readbacks; active 4K Europe zooms through 128x now settle
under the unchanged deadline. The updated Release build, 93 ordinary tests,
native renderer check and Clippy with the existing dead-code exception pass.
The measured process totals are lower, but isolated map-private reduction and
repeatability remain unproven because resource retention distorts subtraction.
See [matched measurements](../verification/matched-map.md) for actual scopes,
values, image inspection and the remaining acceptance gaps.
The combined 100/200/1000-observation Dark reference batch at
`V:/temp/netmap-reference-20261023-a71c/artifacts/evidence/Capture-peers-81a06b2d-6402-495a-a8ee-f4d8e1597761/`
exited with failure after 356.9 seconds. It completed 60 memory/GPU phases
(all 54 1080p phases and six idle-100 4K phases), then the source's fitted
active-100 4K scene remained rebuild-pending for 610 prepared callbacks and hit
the unchanged 20-second settling deadline. This is a source fitted-scene
failure, in addition to its earlier high-zoom failures. Preserve the partial
results; do not accept them as a completed full matrix. Remaining counts will
use the existing per-count fresh-process entry to avoid accumulating all nine
scenes in one process; source renderer and deadlines remain unchanged.
Session `66705` is terminal. No builds run during resource sampling.
The fresh-process 200-observation source run at
`V:/temp/netmap-reference-20261023-a71c/artifacts/evidence/Capture-peers-eefc98c8-9b76-468f-a3e5-89f20b6b1205/`
also exited with failure, after 315.2 seconds and 32 fitted phases. Its final
mixed-200 4K navigation recovery could not settle at Fit (476 prepared callbacks,
rebuild-pending at 20 seconds). Three failed navigation/recovery records remain
in its captures. Session `93649` is terminal. The incomplete source run is not
an eligible complete matched baseline for the native wrapper.

The native GPU timing milestone is implemented in test-only Device hooks and
the existing resource fixture. One focused independent review is clean; Release
compilation, formatting, Clippy with the existing dead-code exception and 93
ordinary tests pass. The GPU-only native validation at
`V:/temp/netmap-main-gpu-dark-100-20261023/` completed all 54 batches, each with
valid samples; 27 also have pending samples, explicitly excluded from quantiles.
Main D2D drawing is bracketed before
Present, excluding preparation and scanout. Raw GetData preserves S_FALSE;
bounded one-read queries report pending/disjoint/invalid/error gaps explicitly.
Queries run after all memory phases; `-GpuOnly` validates this instrumentation
without repeating those phases or claiming a resource comparison. Product
Release paths are unaffected by these cfg(test) additions.

The user authorized Stage 2 implementation while these acceptance items remain
open. Native timing results
and their scope/coverage limitations are in the matched measurements record.
No production reference renderer is changed and no timed-out navigation is
accepted as passing parity. Full matched acceptance remains open.

The existing 1000-observation Dark reference fixture at
`V:/temp/netmap-reference-20261023-a71c/artifacts/evidence/Capture-peers-a4766e62-f515-41ae-bcc4-b60fac2449f1/`
failed after 135.3 seconds and 24 fitted phases. Its active-1000 fitted 4K
scene retained 146 destinations but remained rebuild-pending for 579 prepared
callbacks through the unchanged 20-second settling deadline. Session `45661`
is terminal; the original source is unchanged and no retry is currently running.
GPU-only session `88261`, test build `76686` and the other failed source sessions
are also terminal. The GPU pass collected
1,742 valid intervals and 58 pending intervals, with no other query failures.
Stage 2 implementation is now authorized; neither stage is accepted yet.

The retained collection owner has extended its existing bounded local-only
native Collector check with before/during/cleanup
process resource samples and actual owned trace buffer statistics. The scope
excludes UI/MMDB/GPU and the short child; observed publication maxima are not
claimed as isolated allocation peaks. There is no new collector, workload or
production publication interface. The existing resource fixture now uses the
same official Windows PSAPI record rather than a handwritten memory ABI.
The ProcessStatus SDK feature is a test-only dev dependency. Both handoffs are
frozen and one focused independent review is clean. Release build `55117`,
Clippy `22791` with the existing dead-code exception, formatting and 93 ordinary
tests pass. The optimized test executable is
`target/x86_64-pc-windows-msvc/release/deps/netmap-91ac044f5449248b.exe`, SHA-256
`9936EE5BA3A79DEBE7562B1769920F49E5420D9E2534490932CC305F550718B4`.
Formatting-only changes followed compilation; no source behavior changed.

The previously authorized elevated local-only Collector resource check completed
in session `44898` (helper 21920 exit 1, test 24152 exit 101), without timeout.
Its result at `V:/temp/netmap-collector-resources-20261023/result.json` records
1,511,424 bytes sampled private increase and 2,482,176 bytes working-set increase,
with sixteen 16 KiB trace buffers. These are sampled process deltas, not isolated
collector allocation peaks or a successful collection acceptance check. Delayed
completed-TCP events exposed lifecycle ordering that leaves controlled bytes
unattributed; the collection owner is fixing that retained behavior. All new UAC
and user-attended checks are deferred until the final checklist as requested.

Stage 2 first integration batch is in progress: native passive desktop/tray
operations, shared-facts multi-display saver hosting and virtual connection
exploration. Lead owns startup, Application/Work/Host and map target integration;
`desktop_native` owns desktop/tray plus .scr packaging; `screensaver_host` owns
`src/host/screensaver.rs`; `connection_exploration` owns `src/app/exploration.rs`
and `src/app/work/scene.rs`; `etw_reference` retains Connections and the local
read-only broker transport. Lead alone builds/runs stable inputs. No Stage 2
runtime acceptance is claimed from source implementation.

The first Stage 2 optimized test suite (session `85413`) passes 100 tests, with
ten native/network opt-ins ignored. It includes the delayed completed-TCP,
transport codec, launch and stable exploration identity regressions. SDK binding
mismatches from the first check were corrected. Product Release build `15892`
passed. Its 1,380,352-byte executable, SHA-256
`73FC172EF92BCFAF49365429BDDBD0CB357DD469895F6E9A80A6757A89109F5C`,
passes unattended native normal map/table commands with 225 ordinary-token rows,
standalone `/c` with five categories and no map, and `/p` parent resize/teardown,
all with clean exits. Evidence: `V:/temp/netmap-stage2-fourth-20261023/result.json`.
Three preceding harness runs failed because the owned target was launched hidden
and its first ShowWindow obeyed STARTUPINFO; the corrected harness explicitly
shows its owned presentation. Preserve those failures; they are not product
visibility regressions. The focused milestone
review is at `V:/temp/netmap-stage2-review/review.md`; review fixes address
standalone `/c` common controls, current rows before location, pending membership,
Escape, filter-only refresh and preserving hover while reconciling row place.
See [Stage 2 evidence and deferred checklist](../verification/stage2.md).

The next integrated batch adds the explicit `--collector` role, same-logon
read-only broker subscription and local fallback, source-epoch reset, bounded
validated process-name caching, normal-host saver foreground suspension and
worker-only monitor/Windows selection facts. Only the user's capture command
requests elevation; startup, saver and preview never do. Broker lifetime follows
remaining subscribers, with bounded initial/reconnect grace and existing cleanup
fallback; it reads canonical committed retention preferences. The independent
review at `V:/temp/netmap-stage2-review/collection-integration.md` found a native
modal-loop delivery defect; it is corrected by posting foreground changes to the
live owned window. No unresolved material source finding remains in that batch.
Coordinator check `10058` and optimized suite `73582` pass: 101 tests, ten native
opt-ins ignored. Release build `84039` passes (1,469,440 bytes, SHA-256
`DCF3497584EB3961FC3C382ACACADAE868D67E2D7FAB4CDD3E16508AD980549B`). The integrated
native smoke passes with 241 ordinary-token rows, standalone configuration and
preview teardown. Elevated transport/runtime acceptance remains deferred.
The desktop harness's unattended 100-cycle path stopped before its first cycle:
the tool sandbox rejected tray IPC, and a normal-token run outside that sandbox
then reached an invalid-handle failure. Both preserved the usable normal map.
The following batch supplies native operation context and split-gutter dragging;
Release `83070` then passes native structural checks: 100 desktop/window cycles
(50 fitted, 50 at 128x), same map HWND, splitter capture/Escape, `/c`, `/p` and
two-display `/s` coverage/owned key dismissal. Actual visual/icon/DPI and settled
resource acceptance remain open. Final six-pass source review produced seven
consolidated findings, all corrected in one batch with a clean six-pass focused
delta. Optimized suite `40488` passes 105 tests (ten native opt-ins ignored), and
Clippy all-targets passes. Release `16594` is 1,539,584 bytes, SHA-256
`E02868EBF9937F69730BCDDAEB3A89FBE204249A908F7252AFC18F252F9A735D`; the full native
hosting journey repeats successfully, as does the Settings draft/search/save/
failure/reflow/restart journey. Two-target native pixels/lifetime and final
packaging pass. The updated matched-resource journey (`49903`) also completes;
its scope remains deterministic map-only testing, not full product-memory or
physical presentation acceptance. Details and evidence paths are in
[Stage 2 integration evidence](../verification/stage2.md).
Reread and adopted the updated Rust Win32 UI skill on user request;
existing project ownership remains authoritative.

The native graphics/collection proof in Development step 1.1 remains open while
independent map/navigation and location work progresses through steps 1.2–1.4.
The lead owns implementation, integration and all builds.
Reference-baseline investigation is read-only delegated work; it may inspect
existing captures/binaries and their launch contracts, but does not edit or build
TinyTorrent2, operate its running instance or use its normal data profile.
ETW source investigation may prepare a disposable native probe under
`V:/temp/netmap-etw-proof/`; the lead alone builds/runs it. It is proof tooling,
not a second application collector, and must leave only its own trace resources
and preserve its result/schema evidence when retired.

Step 1.1 completes only after recording the matched source baseline, a working
native GPU window with DPI/resize/close behavior, and observed TCP/UDP IPv4/IPv6
events, attribution, measured bytes, privilege behavior and owned-session cleanup.
The map port may proceed independently of a collection limitation, but dependent
live behavior must wait for its source proof. Desktop hosting remains stage 2.
Current evidence: [bootstrap checks](../verification/scaffold.md) and the
native hardware GPU window, off-UI geography load and viewport/decoder tests in
[native source evidence](../verification/native-source.md). Full-map memory
acceptance and mixed-DPI checks remain unverified.
[Native source proof](../verification/native-source.md) confirms the elevated
loopback ETW source and an ordinary-token access denial; the remaining source
gates and matched loaded/4K reference baseline are not yet complete. An isolated
empty-map reference has drawn successfully; it is not a loaded-scene comparison.
The geography/viewport port and optimized country outlines are present, including
shared borders, bounded pieces, cropped fill/realization caches and the shared
rebuild allowance. A native capture shows the world; the latest ordinary suite
passes 86 tests with nine explicit native/network/storage checks ignored by default.
Basic navigation now includes anchored wheel/double-click zoom, mouse pan,
capture/cancel handling, keyboard zoom/pan/Fit and bottom-centre native controls.
Live TCP destinations and guides now render through the ported grouping model.
Basic hover/selection, arrow inspection/reveal, inspected-place zoom, descriptions
and a native tooltip are implemented. The map queries Windows contrast/motion
settings; High Contrast uses system background/text colours and solid ink, while
reduced motion uses static marks and timed removal. Native renderer fixtures
verify mixed idle/active sprites, normal pulse scheduling, static deadlines,
expired selected hit rejection and a temporarily undrawable view. The live
inspection journey verifies posted key-message routing, native description text,
zoom and Escape clearing. Source Light/Dark palettes, native Windows accent
colors, country activity shading, retained selection-ring realizations and the
saved speed corner are implemented. The shared native renderer fixture verifies
Light/Dark background readback, active/idle country shading and highlight expiry;
owned app captures show all three speed positions and a compact fitted window.
The retained display review is clean at
`V:/temp/netmap-map-display-review/review.md`. Physical input, tooltip display,
screen-reader use and matched visual/resource parity remain acceptance work; see
[map interaction evidence](../verification/map-interaction.md). Full ETW collection
also remains unfinished. Unused
ported records await their remaining consumers, so warning-free Clippy is not yet
an accepted gate.

The native HWND accessibility proxy now exposes a stable map name/ID, pane role,
keyboard focusability and the current inspection/coverage HelpText. An independent
UIA client verified selected and cleared states; this does not establish screen-
reader or physical-input acceptance. Normal-window placement now loads off-UI
before first show and saves independently of Settings. Its native restart journey
passed normal/maximized bounds, minimized-close restoration and off-screen
recovery; see [window evidence](../verification/window.md). Formal review of this
retained implementation is deferred to the substantial deliverable boundary.
The first Release placement run exposed zero native flags on minimized close;
the lead's WM_SIZE-based restoration correction passed the integrated Release
five-launch journey with exact requested bounds. Native foreground navigation
also passed on the live map. The latest ordinary suite passes 87 tests; nine
native checks remain explicitly opt-in. Unmatched System TCP traffic is now
reported per interval without guessed ownership or loss of captured totals.
The integrated local-only Collector check passed. Matched resource and remaining
platform acceptance still await evidence; earlier narrow passes do not establish
the complete stage.

Bounded native checks for this milestone answer whether the specified ETW source
can observe controlled loopback/external traffic under the current rights, and
whether the required Direct2D/D3D/DXGI mechanisms work on this Windows build.
Connections owns the source check and Renderer owns the graphics check. Stop each
check once its required events/resource lifecycle are demonstrated or a concrete
platform failure is recorded; do not introduce a second collector or renderer.

The earlier plan review is retained at
`V:/temp/inetmap-rust-map-review-20261023-01a1687c/review.md`. New stage reviews
must record their scope and result here before dependent stages are accepted.
The first native-foundation review is at
`V:/temp/netmap-native-foundation-review/review.md`. Its two reply-lifetime
findings have been corrected and its independent delta review is clean. The new
world-rendering review at `V:/temp/netmap-world-review/review.md` is clean after
correcting swap-chain retirement order. Navigation review at
`V:/temp/netmap-navigation-review/review.md` is clean after capture-cursor and
Fit-focused wheel corrections. Native navigation evidence is recorded with the
source proof. The lead continues as the sole product editor/builder; read-only
helpers may inspect dataset/HTTP contracts for the next location work.
City data now downloads/unpacks/validates/installs through registered workers,
with native Location menu commands and status-only progress. Read-only mapped
country/city readers, immutable-file guards and replacement/recovery are present.
Native download/cancel/restart and blocked-replacement/backup recovery checks
passed; full local lookup integration awaits the connection/model work.
City source review and its fixture/storage/cleanup delta are clean at
`V:/temp/netmap-city-review/review.md`. Native proof scripts validate HWND process
ownership and retire handles between runs before cleanup can post Close.

Settings is now being implemented by the lead in its planned owners:
`app/settings.rs` (preferences, defaults, draft validation, catalogue and save
coordination), its private native dialog/storage modules, and Host's narrow
native dialog/control operations. There is one accepted save at a time; the
registered worker finishes a save independently of dialog cancellation. Startup
reads preferences on the geography worker before dependent origin work exists.
The native shell and three lazy pages are present, with search/reset/Apply/OK
paths. Independent six-pass review and its corrective delta are clean at
`V:/temp/netmap-settings-review/review.md`. The owned native journey passes
search, retained raw drafts, hidden/same-focus validation, page/global reset
with Cancel, Apply/OK, failed-save retry, queued close/reopen, real process
restart and repeated resource-lifetime checks. See
[Settings evidence](../verification/settings.md) for exact native scope and
resource samples. Actual keyboard input still needs a foreground-capable
desktop; physical mixed-DPI/work-area transitions, High Contrast/UIA, attribution link action and
precisely held-pending save timing remain acceptance work. Connection effects
and speed/detail consumers remain incomplete; the Settings
shell is not full stage 1 acceptance. Origin startup must consume the accepted
preference read before deciding whether automatic discovery is permitted;
loading or failed reads cannot establish that a saved Manual choice is absent.
Automatic/manual origin is integrated. `app/origin.rs`
owns choice transitions, generations, dataset matching, debounce and retry;
the existing Work owner runs one bounded origin/request/watch worker. Both route
and interface notifications retain a coalesced invalidation outside the reply
queue and invalidate stale origin facts before completions are accepted. Native
registrations and potentially waiting cancellation belong to that worker.
Manual mode and failed preference reads start no discovery. Dataset replacement
reuses the current public address for local lookup. Map rebasing ends the drag
at its current view and uses the existing Host capture/update path. A 30-second
whole discovery deadline uses the same endpoint timer as debounce/backoff.
Independent six-pass review and its corrective delta are clean at
`V:/temp/netmap-origin-review/review.md`. The owned native journey verifies real
public-address discovery/local country lookup, manual supersession, restart and
clean close. See [Origin evidence](../verification/origin.md) for exact scope,
the restricted-environment failure and remaining network-change/native-view
gates. Settings work-area fitting and native narrow/compact page reflow are now
integrated, with clean source review at
`V:/temp/netmap-settings-layout-review/review.md`. The combined isolated journey
at `V:/temp/netmap-origin-layout-native-final/` verifies initial containment,
simulated compact layout, Settings persistence/validation, real origin lookup,
manual supersession and close/restart. The fixture does not change display
settings; physical mixed-DPI, keyboard and accessibility gates remain open.
This is not stage 1 acceptance.
Country acquisition for a fresh checkout is now verified through the pinned
manifest and isolated preparation check. Fit uses a labelled native button, so
no separate glyph font is required. Final distribution and resource acceptance
remain open.

Connections now has its planned pure model and private native TCP table reader.
The lead remains sole editor/builder. The model gives each observation an
application-owned identity, retains completed TCP/expired UDP through publication
and establishment/activity needs, and accounts attributed plus unattributed
bytes before any snapshot coalescing. Source timestamps may correlate only
unambiguous lifetimes; the unusable native connid is not substituted with the
tuple. Table captures retain their interval bounds and partial reads do not
establish absence. This is work in progress, not production collection proof.
Fixed-clock tests cover same-tuple reconnects, late/equal timestamps, startup
overlap, UDP inactivity, visibility boundaries and byte conservation. The owned
native loopback check finds both idle TCP endpoints in IPv4/IPv6 with correct
PIDs and excludes listeners. See [Connections evidence](../verification/connections.md)
for the exact scope and remaining integration gates.
The pure-model review and its merged deltas are retained at
`V:/temp/netmap-connections-model-review/review.md`; current source review is
clean, as is the separate table-reader review at
`V:/temp/netmap-connections-tables-review/review.md`. Final formatting and the
ordinary/native tests passed; Clippy still reports unused code awaiting its
production consumers. Bounded IPv4/IPv6 owner-PID captures retain normalized
endpoints and partial-read evidence. The owned ETW adapter is present, using
verified v2 event prefixes, one raw-QPC clock, a bounded nonwaiting callback queue
and owned controller/consumer lifetimes. Work now registers aggregation and
consumption separately; native consumer ownership passes directly between
workers. Native process censuses use Windows sequence numbers, or
creation times on Windows before 11 build 26100.4770, and conservative
capture bounds, preserving PID-reuse uncertainty for delayed events. Coalesced
snapshots reach Application; a separate registered worker caches current-version
locations and prepares map groups. Collection timestamps survive lookup and UI
delivery, so late results cannot restart establishment age. Unchanged display
facts reuse the prepared model and retained geometry.

The live normal-window path is observed on an ordinary token, including a
controlled external TCP handshake, repeated publication, country destinations,
great-circle guides, marker sprites and clean close. ETW access was denied:
the UI explicitly reports table-only TCP observations with unavailable rates
and UDP. This is an intermediate coverage state, not the final product scope.
The production ETW consumer now decodes process start/end/rundown evidence and
binds it to sequence-number censuses through one process registry. Loss boundaries
survive queued delivery and keep uncertain TCP bytes unattributed. Application
reports coverage, directional rate availability and attribution uncertainty.
The retained source review is clean at
`V:/temp/netmap-process-source-review/review.md`. The latest ordinary suite passes
86 tests, with nine explicit native checks ignored. User-approved elevated runs
passed both bounded production trace checks, including exact own/short-child
IPv4/IPv6 directional bytes, raw QPC and cleanup. Passive physical traffic exposed
System-context incoming TCP events; unique temporal endpoint/process correlation
is now implemented, with reuse/loss/conservation regressions and a passing native
collector rerun. That rerun had a different, low traffic workload and does not
prove high-load attribution. Ordinary execution is still denied ETW access.
Scoped-event correlation and the remaining source
acceptance gates are still unfinished. See
[Connections evidence](../verification/connections.md) for the exact proof limits.
The user's reported NetMap access-error dialog was confirmed in Windows events
for the earlier 16:17 Settings run. An isolated empty-buffer DrawTextW call
reproduces the pointer-0x2 access violation; the current binary's existing guard
prevents it, and its repeated native journey exits normally. Exact attribution
of the historical exception remains inferred without its stack. A native
empty/populated/cleared-label regression was added; see
[crash evidence](../verification/crash-20261023.md).

## Target

NetMap is TinyTorrent2's working connections map, converted to Rust and fed by
the whole PC instead of the torrent engine. Preserve the map's appearance,
projection, navigation, rendering effects, architecture and optimizations.
The person should recognize the same map and be able to move around it in the
same way. The work is a port with a new observation source, followed by new
presentation modes.

The port must use memory efficiently, with retained resources proportionate to
the required map, observations and active presentation targets. Preserve the
complete behavior while removing avoidable allocation, duplication and retention;
Rust alone is not evidence of efficiency. Follow the measurable ownership and
lifetime requirements in [resource acceptance](#resource-acceptance), using the
existing map's measurements as comparative evidence rather than a fixed ceiling.

Deliver it in two stages, in this order:

| Stage | Person's experience | Required result |
| --- | --- | --- |
| 1. Converted map and all PC connections | Open an ordinary movable, resizable Windows window. See live destinations and measured receive/send activity for the PC. Pan, zoom, fit and point at a place to read its facts. | The complete optimized Rust map works with the whole-PC observation source and local geolocation. Its visual and performance parity is verified before more hosting modes are added. |
| 2. Background and screensaver | Put that same map behind desktop icons, use it as a Windows screensaver, or open it as an interactive window. | New hosts consume the existing map and connection facts; they do not create another renderer, projection or collector implementation. |

Stage 1 is a useful deliverable in its own right. Desktop attachment, tray-based
hosting transitions and the screensaver are stage 2 work, not prerequisites for
starting or accepting stage 1. Existing map hit testing and hover descriptions
still belong to the port.

### What all PC connections means

The scope is this Windows PC, across applications, system processes and network
adapters, for IPv4 and IPv6 TCP connections and observed UDP flows. QUIC appears
as UDP traffic; the application does not need to decrypt it to place its remote
endpoint. Existing TCP connections must appear at startup, including idle ones.
Short-lived TCP connections and UDP exchanges observed while monitoring must
not disappear between periodic table reads.

UDP has no TCP-style established/closed state. A UDP destination can only be
known after traffic to or from it has been observed. Show its last-seen time;
use a 30-second inactivity window initially to distinguish successive observed
UDP flows, without describing expiry as proof that a socket closed. An unused
bound UDP socket has no known remote destination. No collector can recover an
unseen exchange that ended before monitoring began.

Short-lived connections remain visible through the configurable
[establishment highlight](#connection-visibility-and-traffic), independently of
their socket lifetime and the byte-measurement interval. Retain completed TCP
and expired UDP observations while that highlight or current measured-activity
presentation still needs them, then remove them after their bytes are accounted
for. Include retained observations in each latest snapshot; selection, delayed
lookup and a hidden window do not extend their deadlines. Describe ended TCP
as ended and UDP by last-seen time. A hidden window resumes at the current age
without replaying expired highlights or old traffic.

The geographic map shows locatable remote destinations. Loopback, LAN,
link-local and unknown-location connections remain in the observation model
and summary counts, with their reason for not being plotted. A listener is a
local endpoint, not a remote connection. Stage 2's connection list exposes these
facts even when there is no geographic marker. NetMap does not record which
program owns a connection.

Each observation has a stable identity. Protocol and full local/remote
endpoints describe its traffic; successive TCP connections can
reuse those endpoints and still remain distinct, including while an ended
observation is retained. Multiple observations at one destination aggregate
visually without losing their identities or double-counting bidirectional
traffic. Activity means measured bytes during a sampling interval, not connection
count or TCP state.
Missing measurements and lost trace events are visible coverage conditions,
not zero traffic. VPN and proxy endpoints are the observable endpoints; the map
does not claim to reveal destinations hidden beyond them.
The scope is host-visible TCP/UDP networking, not named pipes, arbitrary IP
protocols or connections hidden inside a virtual machine's separate network
stack. Host-visible virtual-adapter traffic counts.

### Product and technical constraints

NetMap runs on Windows 10 version 1809 or later and on Windows 11, x64 only. A
native feature that Windows 10 lacks needs a fallback that keeps the fact or the
icon on the map; the frame's rounded corners may be missing there.

Use Rust with Microsoft's `windows` crate, Win32, Direct2D, DirectWrite,
Direct3D 11 and DXGI. Keep one map implementation and one authoritative
observation model. Use native GPU drawing and the existing bundled geography.
TinyTorrent2 remains the reference and is not changed by this work.
Desktop operation must keep memory and idle cost low. Use native OS facilities
without bundling a UI framework, browser engine or async runtime. The accepted
result must satisfy [resource acceptance](#resource-acceptance), including the
collector and all active hosts, rather than inferring memory savings from the
language or executable size.

Stage 1 starts and closes as an ordinary window. Pan/zoom are session-only, as
in TinyTorrent2; save window placement and map-detail choice. Stage 2 adds host
selection and appropriate lifetime rules without changing the map's behavior.

All existing map optimizations are stage 1 requirements. Background/screensaver
hosting is the only planned feature deferral; a
TCP-only or simulated-activity viewer is an intermediate development result,
not the completed whole-PC stage.

### Window and visible states

The window holds only the map: a borderless acrylic window that resizes at its
edges. It has no title bar, menu bar, status bar or buttons. Every command is in
one menu, which a right-click on the map or on the tray icon opens. Esc closes the
window, and the map returns to the desktop. Only Exit stops NetMap. Pointing at a
place, or choosing it with the arrow keys, shows its facts in a small card.

NetMap has three menus, because a menu holds what the person can use at that place:

- The tray icon stands for all of NetMap. Its menu has every command, because the
  window can be closed, and it alone has Move map.
- The window shows a map. Its menu has what changes that map, Desktop background,
  because Windows can hide the tray icon, Close map, and Exit, so nobody has to
  look for the tray icon to stop NetMap. It has no Move map: there the person
  drags the map, and the desktop follows.
- While the map moves on the desktop, its menu has only what changes the look of
  the map, Change shortcut and Back to desktop.

The menus follow Fluent 2. Each always has the same rows, so nothing moves:

- A command starts with a verb. One without anything to do now is disabled, also
  when that changes while the menu is open, and one that asks for more ends with
  an ellipsis. It closes the menu.
- A setting names what it shows. A check mark shows what is on, and a bullet the one choice
  of several. It keeps the menu open, so the person can compare the choices, until
  Esc or a click elsewhere.
- Desktop background has a check mark for each screen. With one screen, the row
  itself has it.
- Rejected: Off beside the screens and a separate background switch, because a
  screen without its check mark already says it; and a check mark on Measure
  speeds, because the person can't clear it.

The map shows places in Cities detail. NetMap ships country data, which places
each connection in its country until there is city data. It downloads the city
data by itself when it has none, and again after a failure when the network
changes. Update city data in the menu is enabled while there is no city data, and
when the server has a newer month. NetMap asks the server for that once an hour,
and only when a month has begun that the data is not from. While data arrives, the
line under the speeds shows the progress in place of the counts. The screen saver
never downloads. Countries detail stays available in the preferences file.

A compact summary reports observed connections, those transferring measured
bytes and those with map locations. Its scope is the accepted whole-PC snapshot;
grouping several connections into one marker does not change those totals.
Receive/send totals include unplottable observations from the same measurement
window. Distinguish currently retained connections from recently completed
traffic in their descriptions; do not label a closed flow as a live socket.

| Condition | What the person sees |
| --- | --- |
| Collection warming up | The world appears immediately; observations/locations arrive as available and rates wait for a valid interval. |
| No current or retained observations | The normal world map and a zero-connection summary; no fabricated markers or animated activity. |
| Origin unavailable | Located destinations remain visible, arcs are omitted and the map describes the missing origin. |
| Some endpoints cannot be located | The valid map remains usable; the summary accounts for unmapped observations. |
| Collection lacks access or has lost events | The map remains usable with an accurate coverage state; incomplete rates are not presented as complete measurements. |
| No city data | Each connection shows in its country. The line under the speeds shows the download, and the counts when there is none. |
| Required map asset is damaged or missing | A concise failure identifies the missing resource; no silent substitute map/provider is used. |

### Connection visibility and traffic

Establishment and traffic are separate signals. A newly observed connection
starts bright, stays at full establishment visibility for Bright for, then
linearly fades to zero over Fade out. Initial defaults are 10 seconds bright
and 20 seconds fading; both are saved. Bright for is a
positive whole number of seconds; Fade out may be zero for immediate removal
after the bright period. Accepting changed durations applies them to existing
highlight ages without restarting an observation or resurrecting a retired one.

Start the establishment clock once, when the observation first enters a
published snapshot. A connection that opens and closes between samples still
gets that first snapshot and highlight. TCP entries already present at startup
use first observation, not an invented original open time; the first datagram
introduces a UDP flow. Traffic, close events, polling, lookup completion,
selection and redraw do not restart the establishment clock. An unlocatable
observation remains represented in the summary, without a fabricated map point.

Nothing on the map moves by itself, because continuous motion disturbs a desktop
background and costs a redraw in every frame. A person who wants motion selects
Moving dots in the menu: in the window, or in the window and on the desktop, at a
slow, medium or fast speed. Medium is the default, half as fast as fast. Dots
then move along each route with measured traffic, the way that most of it goes.
Busier routes carry more dots. They move about 30 times a second over the kept
picture, and also where Windows shows no animations, because the person asked for
them. They stop while nobody can see the map. The screensaver follows the
desktop's choice. The color of a route shows where
most of its traffic goes: the download color when this PC receives more, and the
upload color when it sends more. The color changes only when the other direction
is half again as busy. Total traffic sets the route's thickness, from 1 DIP to
7 DIPs at 5 MiB/s, and its brightness. Rejected: still arrows on the routes,
because they repeat what the color says.
Show stats adds a line under the counts, such as 12% CPU, 3.4% by NetMap. Both are
parts of the time of all logical processors since the sample before. NetMap's part
includes its elevated helper, so the person can see what the moving dots cost. It
is off by default, and does not depend on the dots.
Without moving dots, the map changes at most once with each sample, and the
establishment fade moves with it. While dots move, a line, its light and its dots
take one second to appear, change or disappear, because a sudden change every two
seconds looks broken beside smooth motion. In High Contrast and reduced motion
they still change at once.
Partial collection may still show the bytes actually observed without claiming
complete rates or attribution. Establishment brightness
alone never claims transferred bytes. The establishment highlight may finish
while measured traffic continues.

Destinations still aggregate observations. The establishment visibility of a
group is the maximum of its contributing highlights; directional activity uses
their measured rates. A new connection may brighten a shared destination, but
does not reset older identities or their expiry. Retention alone creates no new
traffic or repeated bytes; bytes captured in the current interval may
still show even if that connection has ended. Once neither establishment nor
current activity contributes, its map trace disappears; completed facts retire under the retention rule above. Hidden
marks are excluded from hit testing and the map's inspection cycle.

Keep High Contrast marks solid and readable. In High Contrast or reduced motion,
replace gradual dimming with timed removal at the same deadline. These temporal effects are the deliberate extension to
the source map; its spatial landing fade, projection and navigation remain.

### Distribution and saved data

Stage 1 distributes the release executable with `assets/world.bin` and required
notices. Keep each asset once; the distribution does
not depend on the sibling TinyTorrent2 checkout or its build outputs. Save city
MMDB, settings and download temporaries under `%LOCALAPPDATA%/NetMap`, not beside
an executable installed in a read-only directory. Save only the chosen window
placement, view, detail, theme, display, move key, origin and visibility durations; live
connection history is not persisted. Screensaver packaging is stage 2 work.

A distribution holds `assets/country.mmdb`, because DB-IP's server can be down or
blocked when NetMap first starts. It holds no city data, which is 15 times as
large. NetMap downloads and unpacks city data to a temporary file and validates
it before installation. Keep the previous
usable dataset on failure and invalidate lookups only when a new version is
installed. Never reload the MMDB or world geometry for each connection sample.

### Setup, sign-in and one running NetMap

Setup asks two questions, and an update shows the current choices. The first is
whether the map is the desktop background when the person signs in. A first
installation leaves it off, also when settings of an uninstalled NetMap have it on.
The second one is on by default and is under
[Privileges and lifecycle](#privileges-and-lifecycle).
Desktop background in the menu shows and changes the same choice, also while the
map is open in a window, and the desktop follows at once. While it is on, the installed
NetMap starts with Windows, and Exit lasts until the next sign-in. While it is
off, NetMap runs only when the person starts it, and the map opens in a window.
A choice in Windows' own startup settings stays until the person turns the
background on again. Copies that Setup did not install never start with Windows.

A person who starts NetMap sees the map in its window, and behind the icons too
when it is the desktop background. Only the start at sign-in, which has the
argument `--sign-in`, opens no window.

One NetMap runs in each sign-in session. Another start opens the map of the one
that runs. While Windows signs a person in, Explorer can refuse the icon or the
map for some seconds. NetMap then tries again out of sight for 15 seconds. If no
display has the map after that, it opens the map in a window. An icon that
Explorer refused appears when Explorer starts again.

### Responsiveness and exit

The map remains responsive while collection, location lookup, public-origin
discovery or dataset installation is pending. Minimized or inactive presentation
stops drawing and resumes with current observations; collection continues
independently. Navigation does not wait for the observation publication interval.

Exit removes visible windows promptly. Application cleanup has an initial
five-second deadline for cooperative completion or initiation of its own-process
termination fallback. Eventual Windows process removal can take longer while
pending I/O completes or is cancelled; it is measured separately. Closing a
desktop-enabled window or dismissing a screensaver follows the stage 2 lifetime
rules rather than stopping a collector still in use.

When Windows shuts down or Setup closes NetMap, NetMap saves the window's place
and ends within the same deadline.

Cancellation, replacement failure or fallback preserves the last committed
settings and a usable dataset. A pending settings choice may not have been
saved. Dataset updates retain the previous usable data until the new reader
opens successfully.

## Stage 2: hosting target

This section specifies the next product stage. None of its Windows hosting
experiments blocks completion of the stage 1 normal window.

### Desktop background

Add explicit window and desktop hosting modes when both exist. One command owns
each transition, whether invoked from the tray or the window menu. Screensaver
activation is a Windows launch/lifetime path using the same compiled map modules.

- A new installation starts with the background off; remember the choice.
  Provide Open map, Desktop background and Exit through the tray. A
  double-click on the tray icon, or Enter, opens the map. A right-click opens the
  menu. A single click does nothing. In
  window mode, the title bar moves the window; dragging inside the map pans it.
- Desktop mode is passive. Icons, icon selection, drag-and-drop, desktop menus
  and ordinary shortcuts remain Explorer's. Do not use global input hooks or
  steal focus to make the wallpaper interactive.
- The map on the desktop stops drawing while other windows cover its screen, and
  resumes within a second when they no longer do. Collection continues.
- The window and the desktop show the same map at the same time. What the person
  does in the window, such as a pan or a zoom, shows on the desktop at once. Only
  the window has the pointed place, its card and the blur behind the map.
- The window and the desktop change with every sample, about every two seconds.
- Move map repositions the map on the desktop. It brings the map in front of
  the icons on the display with the pointer, or else on the main one of those
  that show it, at the same size, with [help](#zoom-and-pan-help) for the mouse
  and Esc. Drag pans, the wheel zooms. Esc, the same key again, or
  turning to another program ends this. A window that was open is then open
  again, and the window that the person used before is in front again.
- Starting NetMap by hand and Open map bring the window in front of all others,
  also when Windows does not let NetMap take the focus.
- A shortcut starts Move map, Win+Ctrl+Alt+M by default. NetMap holds it only
  while at least half of the map is in sight or the desktop has the focus, so
  other programs can use the same keys the rest of the time.
  Change shortcut in the menu takes the next keys pressed: Win, Ctrl or Alt with
  a letter, a digit or F1 to F24, unless another program holds them. An open
  window asks for them itself and keeps its place. Without one, the map on the
  desktop asks.
- The map, its window and its menus follow the theme of Windows, or stay light or
  dark when the person selects that under Theme in the menu.
- Preserve zoom, geographic centre, map detail and the pointed destination
  through a mode change. Resize only constrains the view as the
  existing viewport already does. Clear transient hover and end an active drag
  cleanly before moving hosts. Preserve the normal window's bounds separately.
- Opening or closing the window changes nothing on the desktop. Places merge for
  the size of the first desktop that shows the map, so the window shows the same
  places. Exit
  always shuts down the application. Save window placement, chosen monitor,
  map detail, and the map's zoom and centre, which the next start restores.
- The background map shows on every monitor that the person ticks under Display
  in the menu, and on the primary monitor without a choice. A tick shows where
  the map is: ticking a monitor while the background is off turns it on, and
  clearing the last one turns it off. An unplugged monitor keeps its choice.
  Each monitor shows the whole map at its own size, and all show the same view.
  Independent maps for each monitor are out of scope. Verify mixed DPI, negative
  monitor coordinates, taskbar placement and monitor removal. A display that
  Windows can't describe is left out of the menu and the screen saver. The
  background map tries again until Windows describes it, within the same 15
  seconds.
- Recover desktop attachment after Explorer recreates its windows. Restore
  native window/tray resources as necessary while retaining plain map state.
  Exiting removes only NetMap's windows; the person's existing wallpaper stays
  underneath and becomes visible again.

The [host implementation guidelines](../agents/architecture.md#stage-2-hosts)
own Explorer attachment and native target replacement. This stage is accepted
only after desktop placement, input and DPI work on the target Windows 11 build.

If no display accepts the background map, open the normal window and show a clear
failure through the tray. If only some displays refuse it, leave the window as it
is and name those screens in the message. Do not silently substitute a topmost
overlay, static wallpaper generator or a separate wallpaper engine. Desktop mode
is not accepted until it actually works.

### Windows screensaver

Provide a real Windows-selectable `.scr` entry using the same Rust application
modules. Support full-screen execution, the settings preview parent window and
the configuration entry, which only says that the saver has no options (`/s`, `/p <HWND>` and `/c` forms), with native argument
handling and resource cleanup. Installation/selection is a deliberate user
action through the standard Windows screensaver workflow.

Full-screen mode renders the live map alone. Follow
normal screensaver dismissal on input and leave sign-in-on-resume to Windows.
Preview stays within its supplied parent and does not capture input or start a
second full-screen surface. Do not display false sample traffic in a product
preview when live collection is unavailable.

Use the same dataset/configuration policy in every launch path. Windows may
launch the saver separately from the normal application; live collection follows
the [privilege and lifetime policy](#privileges-and-lifecycle). Cover connected
displays in full-screen mode with a consistent observation feed. Pause
covered/hidden drawing in an already-running application.

Verify Windows settings selection, Preview, full-screen launch, input dismissal,
sign-in-on-resume, display sleep, multi-monitor DPI and preview-window teardown.
The screensaver must not prevent the display from sleeping or replace Windows'
lock/sign-in behavior.

### Traffic facts

Captured traffic remains useful when its connection is unknown. While NetMap has
a connection with the same endpoints, the traffic shows there. Otherwise the
endpoints and observed bytes are an endpoint-traffic observation of their own,
with no invented TCP lifetime. It has bounded idle
retention and reuses the normal map and geolocation pipeline. Missing
measurements must not suppress other known activity in a shared destination.
Under partial coverage, positive captured rates are lower bounds; absent
measurements remain unavailable. Byte conservation includes activity without a
known connection exactly once. Avoid double-counting country and coordinate
representations.

Event ingestion and identity settlement must keep pace independently of the
two-second presentation cadence. Draining native events or resolving a partial
batch must not reset the pending byte interval. Publication retains the worst
coverage across its accumulation passes; a later clean pass cannot erase a gap.
A connection that a later table still lists gets its traffic again from then on.
A table that Windows couldn't read ends no connection and leaves the measured
traffic complete.
Transient trace-statistics failures and old malformed records must not
permanently poison later clean measurement intervals.

## Map parity requirements

The Rust map must preserve the following behavior. Differences needed for PC
connection facts belong in the observation mapping, not scattered renderer forks.

### Origin and viewport

When the origin changes, a nonfitted view keeps the same geographic centre and
zoom. A fitted overview stays fitted
and follows the current origin's central meridian. Finish any active drag at
its current view and clear transient hover before applying the change.

This applies when an origin becomes known, changes or becomes unavailable. Later drag completion must not
restore the view from before that change.

### Projection, placement and navigation

- Use the existing equirectangular projection, origin-centred meridian and
  latitude-dependent horizontal correction. Fit remains the 2:1 full-world
  overview. Preserve small/undrawable-view handling and finite polar bounds.
- Preserve shortest great-circle guides, antimeridian splitting and wrapped
  country copies without drawing an artificial border at the geographic cut.
  Guides represent endpoint locations, not measured network routes.
- Preserve Countries and Cities detail, coordinate grouping, mixed precision,
  country anchors and missing-outline territories. Unknown locations remain
  unknown; they are not placed at zero latitude/longitude.
- Preserve 25-DIP region merging at fitted-map scale, population-based placement,
  D'Hondt reach and population-weighted traffic allocation. Zoom and pan must
  not redistribute observations. Keep country-only placement visibly estimated.
- Show places closer than 4 DIPs as one destination with one light and one arc,
  because their arcs cannot be told apart. It lands at the place with the most
  connections and stays there while that place shows. Its name counts the other
  places, its rates add up, and choosing it chooses all of them. Zooming in
  separates them once the view has rested for 250 ms.
- Draw arcs for the 200 destinations with the most traffic. The others keep
  their lights.
- Port the distribution cases for 90/10 and 50/20/10 populations. The bundled
  places were pruned around TinyTorrent2's 200-connection default; verify larger
  PC connection counts conserve every observation and total rate rather than
  assuming the asset contains an unlimited placement distribution.
- Wheel zoom stays pointer-anchored, including fractional deltas, at 1.25 times
  per notch; double-click zooms one step. Preserve the 1x to 128x range.
- With Ctrl held, a notch zooms a tenth of a step, about 2%, so the person can fit
  the map exactly. QGIS uses the same key, and Shift with the wheel commonly
  scrolls sideways. A touchpad pinch reaches the window as Ctrl with the wheel,
  but without the key, and keeps the normal speed.
- Left-drag pans after the Windows drag distance, with pointer capture and
  the pan cursor only while dragging. Escape/capture loss restores the prior
  view when cancelling. A drag does not inspect a location.
- Zoom never moves the map to hide empty space. The place under the pointer stays
  where it is. With the pointer beyond a pole, that pole stays where it is.
- A pan moves the map up and down at every zoom, until a pole is in the middle
  of the view. Only empty space shows beyond a pole. The world does not repeat
  there, because the places beyond a pole are not the ones a copy would show.
- Repeat the world, with its lights and arcs, to both edges of a view wider than
  one turn of longitude.
- Preserve endless horizontal pan, geographic centre on
  resize and direct input without added easing. Connection/location updates do
  not recenter the view; origin changes follow [Origin and viewport](#origin-and-viewport).
- Preserve Plus/Minus with or without Ctrl, main-keyboard/numpad handling,
  Ctrl+Arrow pan by one eighth of the view, Ctrl+0 Fit,
  arrow-key inspection/reveal, Escape clearing and native context-menu keys.
- Preserve marker-first hit testing: the nearest light within 12 DIPs, then the
  nearest arc within 4 DIPs. Preserve
  descriptions and accessible keyboard help. Pointing enlarges a light and
  leaves its arc unchanged. The mouse zoom, a pan and showing the whole world end
  the pointing. Plus and Minus zoom at the pointed place and keep it. Countries
  themselves do not acquire new hover or selection states.
- Zooming and fitting need no buttons: the wheel, the keys and Ctrl+0 do it.

### Zoom and pan help

The top left corner of the map shows help for what the person does now, and
nothing about the rest:

| The person | The help |
| --- | --- |
| Zooms with the mouse | The zoom level, and Ctrl+Wheel for a fine zoom |
| Zooms with the keyboard | The zoom level, and Ctrl+0 for the whole map |
| Presses the mouse button on a closer view | Drag moves the map, Shift+Drag the window |
| Presses it on the whole world | Drag moves the window |
| Moves the map on the desktop | Drag, Wheel, and Esc to finish |

The help goes 1.5 seconds after the last step, and stays while the person holds
the mouse button. On the desktop, the last row comes back instead, because the
person must always see how to finish. The desktop background itself shows no help.

### Appearance, effects and map-related controls

- Match the existing land, boundary, download, upload and neutral palette roles,
  subdued country activity shading, route brightness profile and marker sizes.
  Start from the current TinyTorrent2 palette rather than inventing a new theme.
- Show each destination as one small light in the text color, with a soft halo,
  and the origin as a plain dot. A pointed light is half again as large. Keep explanatory counts and
  precision in descriptions rather than relying on colour alone; apply the
  [establishment visibility](#connection-visibility-and-traffic) to connection marks.
- Keep the fixed logarithmic rate scale, normalized to 5 MiB/s, and the existing
  strengths. Add only the establishment fade and the moving dots specified above,
  using the same renderer; no arrows or particle system.
- Preserve the 30-DIP destination landing fade, halo strength
  `0.5 * 0.35 * strength^2`, one shared 1.5-DIP Gaussian blur and sharp arc cores.
- Composite arcs and glow together, apply the existing adaptive origin mask over
  40 DIPs and cap that layer at 80% opacity. Preserve the source arc-count formula
  and its eight-to-twenty-arc transition. Keep lights under that layer.
- Show the whole land in the first picture of the map. Later detail replaces the
  old one in place, and only when the view rests.
- Keep widths, marker radii, hit targets and fades in screen-space DIPs under
  nonuniform scale and DPI changes.
- Preserve Light/Dark behavior, High Contrast solid lines without glow/dimming,
  reduced-motion behavior, focus indicators and accessible inspection text.
- Show the speeds with the connection and country counts under them, top right on
  the desktop and bottom right in the window. Show only measured receive/send
  totals and keep unmapped traffic in totals when it is available.
- These numbers and the help stand directly on the map, in two fixed columns with
  an icon before each. Only a thin edge in the background color sets the letters
  apart from the lines. Rejected: a card behind them, because it hides the map
  for what is only a legend.

Torrent selection, seed/leecher identities, Library navigation and torrent
commands are not PC connection concepts. Translate labels and observation roles
at their owner; do not copy those product semantics into the map or import the
whole torrent application to retain its map architecture.
A bidirectional connection remains one observation with both rates. Its arc
takes the color of the larger one.

All [optimization parity requirements](../agents/porting.md#optimization-parity-checklist)
are mandatory in stage 1 alongside these visible behaviors.

## Connection and location facts

Stage 1 combines existing TCP endpoint facts with observed TCP/UDP traffic,
including byte measurements. Initially publish reconciled observations every
two seconds, independently of rendering and input.

### Collection and identity

- Existing IPv4/IPv6 TCP endpoints, including idle ones, appear at startup.
  Connections created or ended during startup reconciliation must not be lost
  or counted twice. Periodic reconciliation settles current TCP state and
  missed close events.
- An observed UDP flow has a remote endpoint only after a datagram supplies it.
  Local socket ownership alone does not establish a destination. Preserve IPv6
  scopes; IPv4-mapped addresses have one consistent identity.
- Each observation has an identity independent of its endpoint tuple. Distinct
  TCP lifetimes (incarnations) remain distinct even when a tuple is reused while
  the ended observation is retained. This also applies to a
  connection first discovered in the startup table. Repeated evidence about one
  incarnation does not create duplicate observations. Late events for an ended
  incarnation must not change the identity, age or end of its live successor;
  their bytes show there. An ended TCP observation stays for two seconds after
  its end, because Windows delivers its last events late.
- Windows lists a connection for minutes after this PC has closed it. Such a row
  keeps a known connection, but it never starts a new one.
- When events were lost, a connection can have been replaced unseen. Its traffic
  from then on shows at its place, but its zero is unknown, until a later table
  lists it. UDP identity describes the
  observed endpoint flow within its inactivity window, not a proven socket
  lifetime; traffic after that inactivity expiry starts a new observation even
  if the preceding flow's establishment highlight has not finished.
- Activity is measured send/receive bytes counted once over the actual elapsed
  monotonic interval. TCP retransmission and lifecycle records are not additional
  independent application transfers. These are observed transport rates and can
  differ from torrent payload rates. Both directions belong to the same
  observation.
- Completed-TCP and UDP observation retention follows
  [the target](#what-all-pc-connections-means), independently of byte intervals.
  Retained ended facts stay in each latest snapshot and remain eligible for
  current-dataset local lookup. After their measured interval, rates become zero
  when coverage remains valid; retention does not replay the final transfer.
  Retiring a completed observation removes lookup and exact-row selection interest
  without indefinite pinning. Fading a live TCP mark does not remove its facts.
  Each observation says whether it is current TCP, retained ended TCP or
  observed UDP. Coalescing presentation snapshots must not lose accepted bytes.
- Loopback, private, LAN, link-local and unknown-location endpoints remain in
  observations and totals with their unplottable reason. NetMap reads no process
  names, so a protected process does not hide its connections.
- Missing rates stay distinct from zero. Connection count and established TCP
  state are not bandwidth measurements. The spoken status distinguishes
  warming up, complete collection, restricted access and observed event loss.
  The map and its card carry no such notice: they show what is known and leave out
  the rest. Setup is where the person reads that administrator rights show more.
  Product activity is never fabricated; deterministic parity fixtures may use
  synthetic rates.

### Privileges and lifecycle

Full collection may require an elevated launch or explicitly provisioned tracing
rights. Stage 1 can use an explicitly elevated application as its initial full
collection path; a normal launch reports insufficient coverage clearly. The
port does not change group membership, install a service or add a collector
process without a demonstrated need.

Setup asks whether NetMap may run as administrator to show traffic for each
connection, because not everyone wants to give a program these rights. Without them
NetMap shows the TCP connections and the total speeds, but no traffic on the lines
and no UDP. The total then comes from the counters of the network adapters. Only
real adapters count, because what a VPN carries passes a real adapter too. These
counters include what the local network and the packets themselves add, so the
total is a little higher than the one measured as administrator. When the person allows it, Setup
registers a scheduled task that runs the collector as administrator, so an
administrator account sees no prompt when NetMap starts. Only administrators can
change the task and the program that it runs. In a folder outside Program Files
other programs can replace that program, so there Setup does not ask and registers
no task.

NetMap never asks for the rights by itself. Without the task it starts with the
total speeds only, and Show traffic for each connection in the menu shows Windows'
own administrator prompt for this one run. A running shared collector needs no prompt.

Interrupted prior runs must not terminate unrelated trace sessions. After sleep
or network changes, collection recovers and reports intervals with missing facts.
Collection startup and shutdown follow [responsiveness and exit](#responsiveness-and-exit).

In stage 2, ordinary-user presentation can consume a read-only, user-restricted
collector feed if collection rights require it. Screensaver preview and dismissal
must not request elevation. The collector implementation remains shared.

### Geolocation and origin

- Use DB-IP City Lite, from the MMDB data family that TinyTorrent2 uses. While
  there is none, use the bundled DB-IP Country Lite. City data holds every country
  that the country data holds, so only one of the two serves at a time.
  Lookups reflect the installed dataset version.
- Include existing attribution and monthly provenance. Endpoint lookup stays
  local. Installing or updating city data retains the previous usable dataset on
  failure.
- TinyTorrent2 gets its public origin address from its engine. NetMap's default
  overview obtains the current public egress address with one HTTPS request to
  https://api64.ipify.org, then geolocates it locally. Run this on startup and a
  debounced route/adapter change, with timeout/backoff on failure, never once per
  remote endpoint. Disclose the public-address request. No remote connection list
  or destination addresses are submitted to the origin provider. The person can't
  set the origin.
- The origin denotes the default-route egress location, not a measured starting
  coordinate for every socket on every adapter. Origin changes follow [the viewport contract](#origin-and-viewport).
  If lookup is unavailable or stale after a network change, keep destinations
  visible and indicate unknown origin instead of drawing misleading arcs. With
  multiple concurrent VPN/proxy routes, report the limitation of one overview
  origin rather than claiming per-connection path knowledge.

ETW privileges/coverage and the real origin path remain early acceptance gates.
Report a concrete platform limitation before changing the target; a TCP-only
or no-rate result does not complete whole-PC support.

## Evidence and implementation gates

The source map has been studied; no Rust renderer or native collector has been
built during planning. Distinguish established behavior from the checks still
needed on this machine:

| Decision | Evidence now | Check before dependent work |
| --- | --- | --- |
| Reuse the model/viewport/renderer structure and every listed optimization | Inspected TinyTorrent2 source, behavior contracts, asset and existing capture journeys. | Pin the ported revision; compare matched Rust scenes and measurements. |
| Direct2D can express the current Win2D mechanisms | Native geometry realization, effect, layer and sprite-batch interfaces exist and have Rust bindings. | Create the required device context and verify effect/bitmap/DPI behavior in the native window. |
| ETW plus tables is the whole-PC source | Microsoft documents TCP/UDP events with endpoint, PID and size facts; tables supply existing TCP endpoints. | Verify schemas, privileges, attribution, rates and event loss with controlled workloads on the target Windows build. |
| A default-route origin can use public-address discovery and local geolocation | The provider documents an IPv4/IPv6 public-address endpoint; TinyTorrent2 already uses the local MMDB data family. | Verify the actual network/proxy route, timeout/failure behavior and refresh without disrupting the view. |
| Desktop and screensaver can consume the accepted map | Existing Explorer-host practice and Windows' screensaver launch model provide integration approaches. | Stage 2 proves the host-specific DPI, privilege, input and lifetime behavior; no claim of working hosting is made before those checks. |

The early native checks settle technical feasibility, not a redesign of the
target. If a check fails, fix its owner or report the concrete product tradeoff;
do not add an alternative implementation that silently becomes the default.

## Resource acceptance

The memory goal is efficient, bounded use for the required behavior and workload,
not a fixed byte count or a claim of globally optimal memory use. Acceptance
requires:

- One authoritative owner for each retained resource, with no known material
  waste from duplication, unused frameworks or repeated allocations on frequent
  paths. Optimize measured costs rather than adding machinery for trivial savings.
- Caches and retained observations justified by a concrete behavior or measured
  responsiveness benefit, with explicit invalidation and retirement. Their bounds
  follow the workload, retention policy, viewport and active targets; this does
  not require arbitrary numeric caps or dropping required connection facts.
- Resources no longer needed are released through the owning lifetime. Account
  for driver/allocator retention and warmup separately from application-owned
  resources; investigate unexplained sustained growth across repeated settled
  navigation and host-lifetime cycles.
- Representative cold, warm, active, idle and repeated-lifetime measurements of
  private bytes, working set, mapped dataset residency and dedicated/shared GPU
  memory. Record the workload, target sizes, process scope and limitations so
  the measurements can be reproduced and regressions investigated.

Matched reference scenes must show no unexplained performance regression.
Keep TinyTorrent2's baseline and report comparisons, including higher native
measurements and differences in runtime/presentation scope. Being above its
private-byte increment is not by itself a failure or proof of avoidable memory.
Moving allocations to another process or memory category is not an optimization.

Distinguish the map's contribution from the complete TinyTorrent2 application's
cost. Report total NetMap memory, including any collector process, and measure
the added cost of live whole-PC collection separately from deterministic map
fixtures. A comparison against unrelated torrent features alone cannot establish
map efficiency. Assess observed costs against retained responsibilities and
lifetime evidence, and record any concrete waste, unexplained growth or missing
measurement as unresolved. An identified inefficiency requires a justified fix;
an unverified area requires evidence rather than an invented target.

Record actual executable size, bundled assets, optional data and runtime
dependencies separately. Resource savings must preserve the required map
behavior, connection coverage and responsiveness.

[Development and verification](../agents/development.md) owns the implementation
sequence, concrete acceptance journeys and measurement procedure.

## Completion criteria by stage

Stage 1 is complete when the ordinary Rust window reproduces TinyTorrent2's map
appearance and navigation, satisfies the
[architecture](../agents/architecture.md) and
[optimization parity requirements](../agents/porting.md#optimization-parity-checklist), and real
whole-PC TCP/UDP observations drive it with truthful rates/location precision.
Existing and short-lived connections, access limitations and event loss have
been checked, including delayed lookup/coalescing, configurable establishment
hold/fade, measured directional activity, retention expiry and no byte replay.
Worker shutdown and late replies follow the
[nonblocking lifetime contract](../agents/architecture.md#background-work-and-shutdown).
The observation source/privilege behavior and default-route origin
are working. Native visual checks, focused tests and matched resource
measurements satisfy [resource acceptance](#resource-acceptance); actual sizes
replace preliminary estimates.

Stage 2 is complete when that accepted map additionally works as an opt-in
desktop background and a native Windows screensaver. Host changes preserve the
view, and Explorer and screensaver lifetime/input rules hold.
Repeated host launches/transitions do not leak
resources or create duplicate observation/renderer implementations. Dismissal
does not wait for native work or terminate a collector still in use elsewhere.

Both stages preserve the original requirement for one authority and elegant,
ordinary code. Any departure from the source map is recorded with its reason
and evidence; it is not hidden by calling an unfinished port lightweight.
