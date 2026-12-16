# Synbad verification · 16 December 2026

[Native gallery](native/index.html) · [Workflow inventory](README.md) · [Original audit](../audit/index.html)

The changes and captures are local. The GUI captures show the compiled Linux
app driven by fictional IPC data on Xvfb. The website examples are from
Chromium. The real daemon checks below used separate temporary profiles.
Nothing in the gallery requires a network connection.

## Test scope

Check for active builds, including Caskade, before each command. Run Synbad
checks serially only when no other project is compiling.

- `cargo test --locked --workspace` passed 167 tests, including all 22 GUI
  tests. One pre-existing integration test that restarts an installed daemon
  was ignored. Cargo reported unused manifest entries and the audio device
  probe logged JACK and ALSA warnings.
- Built the release GUI without a tray and the debug GUI with tray support.
  `cargo fmt --all -- --check` and Clippy with warnings denied passed for
  the changed Rust crates. Checked both tray configurations with Clippy.
- The GUI regression suite covers deletion, geometry, save rejection,
  discard, concurrent changes, rename, audio acknowledgements, log bounds,
  per-computer sync errors, client status and all six pages at three sizes
  in both themes.
- Under X11, Close hid the tray build. Show and second launch restored it.
  Quit and no-tray Close each issued one shutdown request. Enter left
  pairing requests unanswered. Esc declined two queued requests in order.
  A sync failure remained visible after six seconds and a repaint.
- Removing a remote tile and discarding restored both tiles and links.
  The subsequent automated monitor update preserved them. After trust
  revocation, removal and save left the local tile with no stale links.
- Two real daemons in an isolated Linux network discovered each other,
  declined a pairing, retried, compared matching codes, paired, synced a
  layout and propagated a rename to both links, discovery and saved peer
  metadata. Core was paused. Only a verified sync frame can update a
  paired name. The existing identity, key and local role survive a rename.
- The assembled site resolved five installer links against v0.1.14 release
  metadata. Chromium at 320, 375 and 1280 CSS pixels in light and dark
  modes with reduced motion reported no horizontal overflow, broken images,
  missing section targets or layout shift. Tab reached Download. External
  scripts were blocked during this check. The four first-party files total
  10,466 bytes versus 15,351 bytes at the local base revision.

## Measurements

These are local samples. Hardware, network and renderer differences affect
the results. The GUI used a Linux release build on Xvfb with software GL.
The log timing used a temporary instrumented copy during implementation.
Timing ends after dialog drawing and excludes GPU presentation.

| Workload | Earlier audit | Local result |
|---|---|---|
| Start after 18.2 seconds idle, autostart off | 7.37 s | 7.3 ms to launch stub in one run, one launch after repeated clicks |
| Hidden log, 600 events 10 ms apart, 900 × 600 | 1,200 updates per run | 1 update in each of two runs |
| Open log, 1,000 entries | Median 0.51–0.53 ms, p95 0.73–0.74 ms | 40 and 39 updates, medians 0.184 and 0.181 ms, p95 0.274 and 0.354 ms |
| Input gain 100% to 200% | 23 IPC requests | One IPC request on release, one config replacement in a separate real-daemon run |

The log harness sampled about 118 MiB RSS. Process CPU was 0.7–1.0% hidden
and 25.8–26.8% open on software GL. Activity polls at 150 ms intervals.
The idle sample recorded six updates in six seconds, versus three in the
earlier audit. After a ten-second warm-up, two further six-second samples recorded two updates and one update respectively.
For gain, the wider slider required 45 increments across 155 pixels with
about 25 ms between moves. The real daemon was paused. An inotify watch
counted atomic replacements of config.toml. The final 200% value survived
a daemon restart and the unrelated clipboard draft stayed unsaved.

### Watcher response times

Same Linux host and debug profile before and after. Core was stopped.
Each sample wrote the target three times, waited 8 ms, then timed one IPC
round trip. Twenty samples per operation and target, in milliseconds.

| Target and operation | Previous median / p95 | Updated median / p95 |
|---|---|---|
| Configuration · GetStatus | 86.20 / 93.93 | 0.30 / 0.42 |
| Configuration · Stop | 86.38 / 93.40 | 0.32 / 0.41 |
| Unrelated file · GetStatus | 86.44 / 94.27 | 0.36 / 0.47 |
| Unrelated file · Stop | 86.35 / 93.45 | 0.38 / 0.49 |

A separate lifecycle test ran a test Core. Atomic replacement and repair
each produced one restart. Deletion, malformed input, an audio-only write
and an unrelated sidecar produced none.

## Remaining acceptance work

Exercise physical keyboard and pointer crossing, monitor hotplug, real
audio devices and streaming, update installation and relaunch in a
disposable environment, high DPI and assistive technology, GPU and
tray performance, and tests on Wayland, Windows and macOS. Repeat the
first-use walkthrough with new users. Check actual packages on each OS
and the published website when a deployment is authorized.
