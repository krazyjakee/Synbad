# Deskflow Core

## Patched macOS Core

Synbad builds Deskflow v1.17.0 at commit
`44bd69fdc8df726909f35b7efeeebc554bfde1c5` with two patches applied in order.

[`teardown.patch`](teardown.patch) joins the socket worker and macOS event thread before screen
destruction, replaces the Carbon buffer before its owning thread exits,
makes worker shutdown idempotent, and rejects events before
the Carbon queue is initialized. Socket removal remains safe after shutdown,
including cancellation while a callback holds the worker's cleanup locks.
The patch also disables forced Ninja response files on macOS, where Apple's
archiver does not accept that Windows-oriented upstream workaround.
The Carbon-loop timeout uses a numeric constant compatible with current
Clang's C++20 checks. The macOS deployment target is upstream's 12.0 baseline.
Core builds select Xcode 16.4 / macOS SDK 15.5 and verify the SDK stamp in
both executables. The older deployment target alone does not prevent the
macOS 26 SDK's Carbon input-dispatch regression
([upstream report](https://github.com/input-leap/input-leap/issues/2367)).

[`stream-buffer.patch`](stream-buffer.patch) reclaims the consumed prefix
when a read needs to merge chunks and at least half the first chunk has
been consumed. Without this, reading a four-byte header followed by
successive 4096-byte blocks can retain the entire stream. The
`core-teardown-tests` target also runs the buffer regressions when
`SYNBAD_CORE_TESTS=ON`.

`dist/macos/build-core.sh` builds native arm64 or x86_64 split executables.
The Core and its GPL license ship beside the daemon; the release also includes
the complete patched source archive. Deskflow remains GPL-2.0-or-later;
Synbad communicates with it as a separate process.

Apple Silicon selects the native Core and updater archive even if the current
Synbad process runs under Rosetta. Old version-only upstream Core caches are
ignored on macOS. An upgrade from an older updater that replaces only Synbad's
Rust executables downloads the versioned, checksummed patched Core release asset.

## Windows x64

Windows uses upstream binaries. The resolver verifies the v1.17.0 MSI
checksum and reads the embedded `cab1.cab` directly. Only the client,
server, OpenSSL and Visual C++ runtime DLLs are extracted. When changing
the pin, verify the cabinet file IDs and runtime dependencies against
the new package. To test a downloaded MSI on any platform, run

```sh
SYNBAD_DESKFLOW_MSI=/path/to/deskflow-1.17.0.0_win64.msi \
  cargo test -p synbadd windows_msi::tests::upstream_msi -- --ignored
```
