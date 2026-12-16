# Synbad desktop redesign

[Review the native interface](native/index.html) across six views, three
window sizes and both themes. The gallery also includes first launch,
advanced settings, pairing, offline and error states, and the website.
These Linux captures use simulated devices and service responses.
See [verification results](VERIFICATION.md) for tests with real daemons
and outstanding hardware checks.

Open [the interactive design preview](index.html) locally. The preview
uses fictional devices and local controls. Pairing, sharing, audio,
saving, device discovery and update operations are simulations. The
screenshots below come from that preview. The separate gallery shows the compiled application.

The [original audit](../audit/index.html) preserves the earlier Home
concept and captures of the previous native app.

## Workflow inventory and implementation

| Previous workflow | New location and behavior | Source | Issues |
|---|---|---|---|
| Dashboard, status chips and footer | [Overview](Overview.png) shows the saved desk, active pointer, linked computers, clipboard, audio and sync. Start, pause, resume and retry are available across pages. | [Navigation and state](../../crates/synbad-gui/src/app/views.rs) | #120, #122, #124 |
| Peers, pairing, keyboard role and revocation | [Computers](Computers.png) shows discovered and offline computers, explicit verification, keyboard selection and confirmed forgetting. IDs, ports and fingerprints expand on demand. | [Computers](../../crates/synbad-gui/src/app/computers.rs) | #121, #125 |
| Layout canvas and manual screens | [Layout](Layout.png) supports drag, fit, zoom, pan, relative placement, individual monitor outlines, linked edges and removal. | [Editor](../../crates/synbad-gui/src/layout_editor.rs) | #118, #126 |
| Audio bridge | [Audio](Audio.png) separates outgoing and incoming devices, gains, reset, refresh, routes and status. Signaling port and loopback help remain available. | [Preferences](../../crates/synbad-gui/src/app/preferences.rs) | #127, #130 |
| Settings and update check | [Settings](Settings.png) shows computer name, clipboard, startup, close behavior, session theme, keyboard choice and updates. [Advanced](Advanced.png) retains manual role, Core port, address, executable override and both previews. | [Preferences](../../crates/synbad-gui/src/app/preferences.rs), [updater](../../crates/synbad-gui/src/update.rs) | #121, #127 |
| Core log and troubleshooting | [Activity](Activity.png) contains process detail, restart, per-computer sync outcomes, log filtering and copy. Log lines use a bounded buffer. | [IPC](../../crates/synbad-gui/src/ipc_thread.rs) | #122, #129 |
| Apply, Revert and incoming configuration | Save and Discard appear for edits. Acknowledgements, remote conflicts and audio changes have distinct handling. | [Changes](../../crates/synbad-gui/src/app/changes.rs) | #119 |
| Window, tray and single instance | Window and tray share a two-screen icon. Tray Show, Updates and Quit, close-to-tray, second launch and update relaunch remain available. | [Theme](../../crates/synbad-gui/src/app/theme.rs), [tray](../../crates/synbad-gui/src/tray.rs) | #123 |

## Verification plan

1. Check for active builds, including Caskade, before each command. Run
   Synbad checks one at a time only when no other project is compiling.
   Run the GUI tests, then check the tray build. Exercise both close behaviors and
   single-instance activation.
2. Compare native views with these previews at 640 × 420, 900 × 600 and
   1040 × 720. Test both themes, keyboard focus, enlarged text, long names,
   unavailable devices and long failure messages. Check all dialogs.
3. Connect two clean profiles, resolve duplicate names, decline a request,
   verify matching codes, choose a keyboard and cross screen boundaries.
   Disconnect and reconnect. Verify sync failure persists until recovery.
4. Reproduce draft discard, failed save, remote conflict, monitor hotplug,
   layout deletion and the audio slider case from the audit. Confirm live
   device state, actual write counts and saved values after relaunch.
5. Repeat the idle launch and 600-event log measurements from the audit
   before claiming performance improvements. Check impact on a real GPU.

The [website](../../site/index.html) and the supervisor watcher are implemented locally. The [user guide](../USER-GUIDE.md) covers the
new controls.
