# Connection exploration prototype

> **Removed on 2026-12-24.** NetMap is only the map now, so it no longer has the table, the process tree or the filters.
> This plan stays as the record of the removed design. The
> [software specification](rust-map.md) owns the current behavior.

Question: how should NetMap expose temporary filters, process grouping and
traffic volume without filling the map with text or repeating process totals?

The interactive primary source is on branch
`prototype/connection-filters-20261024`, at
`src/host/connection-filters.prototype.html`. The working preview is the ignored
`artifacts/prototypes/connection-filters.html`; double-click it, or serve that
folder with `python -m http.server 8766 --bind 127.0.0.1`. It contains illustrative
facts and memory-only interactions. The user selected **B for F4 Table mode**.
F2 remains Map and F3 remains Map + Table. Implement its native process tree and
connection table with Gozler-style hide/reveal/menu behavior, rather than adding
a sidebar to every map mode.

- **A — Compact toolbar:** flexible search, Filter and a small grouping combo.
  Active criteria appear only when needed, with Clear. Ordinary program rows
  drill into endpoint and connection lists with Back; no custom group headers.
- **B — Process tree:** optional native tree beside the table in F4; selecting a process
  can include descendants. A real tree requires validated parent process
  instances, not matching names or a reused parent PID.
- **C — Traffic investigation:** task presets and a narrow filter pane for more
  detailed exploration.

Map selection continues to select a geographic scope in Map + Table mode. F4's
temporary search, activity, protocol, country and process criteria narrow its
table, and remain independent of the map's geographic selection. Criteria are
visible; Clear remains reachable for an empty result. Hidden
software is a separate saved exclusion with an explicit restoration list.
Grouping and sorting change presentation, never connection identity or totals.
Separate local ports are distinct connections even when executable and remote
endpoint match. Process totals appear once in the process summary; expanded
connection rows show their own totals. Traffic columns follow Program immediately
so they remain visible in a narrow window. Search `Codex` in the prototype to inspect
the repeated-endpoint example.

Menus hold current-view commands and immediate actions. Settings holds persistent
preferences and occasional maintenance. Location discovery is automatic; manual
coordinates are a fallback, and city-data maintenance belongs on that page.
The prototype keeps advanced origin fields out of the default flow.

Traffic scale proposal: a shared maximum dot count, constant pixel size and a
power-of-two byte quantum with a meaningful floor. Raise the quantum when the
budget would be exceeded; lower it only after sustained low traffic for the
connection fade interval. A small legend shows the approximate current value.
Existing dots retain their original meaning; zero measured bytes earn no dots.
Sub-dot byte remainders accumulate, but suspended views do not replay a backlog.
Settings > Connections contains the proposed maximum-dot preference. The preview
offers load scenarios and an accelerated clock to judge scale stability.

Implementation remains native Win32: edit/combo/toolbar controls, the existing
virtual connection list and an optional TreeView. Prototype HTML is not shipped
as the application's UI. Grouping must respect native virtual-list limitations
and the existing observation/process authorities; the prototype does not decide
that implementation mechanism.

## Selected native behavior

F4 shows the process pane and connection table; F2 and F3 retain their existing
compositions. The process pane contains only processes contributing observations
and their verified ancestors, with an explicit unidentified-owner choice. A
process selection can include its descendants. Parent links require stable
process-instance identities and native creation-time evidence; unavailable parent
facts remain unknown. Process actions retain the existing instance validation.

The process pane's hide button, edge reveal button and checked View > Process
pane command share one visibility transition. Hiding preserves selection and
expansion; focus moves to the table only if it was inside the hidden pane.
Revealing preserves unrelated focus; focus on the disappearing reveal button
moves to the table. Searching temporarily expands matching ancestry; clearing
search restores the previous collapsed branches. A captured divider drag adjusts
the requested width in DIP, temporarily clamped to the available window.
Visibility and desired width restore through the existing window-placement owner, separately from
editable Settings and temporary filters.

Use Goz's `docs/DESIGN.md:770` and
`src/app/main_window/filters.rs` for the shared hide/reveal command; use
`src/app/main_window/update.rs:396–474` for layout-before-focus ordering and its
Inspector drag handling for the divider. The native TreeView buffering/styles
come from `src/win/controls/folder_tree.rs`; filesystem operations and checkbox
semantics do not belong in NetMap's process tree.

Search and grouping use prepared data on the existing scene worker. Native list
callbacks read ready cells; typing cannot trigger process opens or collection
scans in a control notification. Superseded query results cannot replace the
current query's rows. Programs, process instances and connections are separate
presentation choices over the same observations, without duplicating captured
totals. Clear removes temporary criteria and does not restore excluded software.

The initial wrapping toolbar and expandable group-row mockup were rejected.
The revised layout removes the empty-criteria/result bands, keeps counts in the
status bar, moves software restoration into Settings and uses plain native-list
drilldown. Checked at 1440 and 760 pixel viewports; the Impeccable layout detector
reported no findings. The selected B composition is now implemented with native
controls; the preview remains the design reference rather than shipped UI.

## Implementation checkpoint

Verified ancestry, pipe v5, the native F4 composition, table criteria and pane
restoration are implemented. Application query generation and scene preparation
share the existing worker; window placement v2 restores the pane independently of
Settings and accepts the previous format. Focused query regressions, both hidden
native exploration journeys and Release all-target Clippy pass. One integrated
review and its affected-fix review are clean. The
[verification checkpoint](../verification/user-bugs.md#review-fixes-checkpoint-2026-10-24)
records artifact identity and observed scope. No fresh UAC or physical desktop
acceptance is claimed.

The review fixes preserve ownerless TCP table rows without inventing a process
or downgrading coverage solely for PID 0. These rows remain separate from
endpoint-only measured traffic, and both representations survive the versioned
broker protocol. Traffic now includes measured bytes even when a rate is
unavailable. Escape works from the exploration controls, and keyboard process
menus anchor to their selected native row.
