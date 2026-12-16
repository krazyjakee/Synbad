<p align="center">
  <img src="../assets/logo.svg" alt="Synbad" width="520">
</p>

# Synbad user guide

A walkthrough for installing Synbad, pairing two machines, and sharing
input across them. If you're looking for the technical design, see
[ARCHITECTURE.md](ARCHITECTURE.md) and [SECURITY.md](SECURITY.md).

## What Synbad does

Synbad lets you share one keyboard, mouse, and clipboard across two or
more computers on the same LAN. You move the cursor off the edge of one
screen and it appears on another — same as the open-source Synergy /
Deskflow Core that Synbad supervises underneath.

Synbad adds:

- A modern Rust GUI for the screen layout.
- **LAN auto-discovery** — machines find each other automatically over
  mDNS. No IP entry, no cloud account.
- **LAN config sync** — change the screen layout on any machine and the
  change replicates to every other paired peer, peer-to-peer over the
  LAN.
- **Encrypted, authenticated transport** between paired peers — see
  [SECURITY.md](SECURITY.md).

## Install

Download Synbad on both computers from the
[latest release](https://github.com/krazyjakee/Synbad/releases/latest).

| System | Package |
|---|---|
| Windows x64 | MSI installer |
| macOS | Apple silicon (aarch64) or Intel (x86_64) DMG |
| Linux x86-64 | Debian / Ubuntu package or AppImage |

Open Synbad after installation. Mac releases bundle Deskflow Core.
Windows and Linux fetch Core on first start. Check the
[runtime requirements](../README.md#runtime-dependencies-deskflow-core)
and allow time for the first download. For a source installation and
login service setup, see the [platform scripts](../dist/README.md).

## Connect your first two computers

These controls describe the redesigned desktop in this source tree. Older
releases use **Dashboard** and **Peers** for **Overview** and **Computers**.
In version 0.1.14 choose **Pair** in **Peers**, compare the codes, then
choose **Accept** on both computers. On the receiving computer choose
**Use as server** beside the paired keyboard source. For duplicate default
names on that version, stop Synbad and its background service before
editing a fresh profile. In `config.toml`, give `server_name` and the matching
local screen's `name` the same unique value. Restart Synbad.

1. Open Synbad on both computers. If sharing is paused, select **Resume
   sharing**. Use **Start sharing** if the background service is off.
2. Give each computer a different name under **Settings**. Choose
   **Save changes**. Short names such as `Desk` and `Studio` work well.
3. Choose **Add computer** on Overview. In **Computers**, find the other
   computer and select **Pair** on one side.
4. Compare the entire verification code on both screens. Only choose
   **Codes match · Accept** on both computers if the codes are identical
   and you expected this request. Otherwise choose **Decline** or press Esc.
5. On the computer that will **receive** input, select **Use its keyboard**
   next to the paired computer with the physical keyboard and mouse. On
   that source computer choose **Use this keyboard** if it was receiving
   input previously.
6. Open **Layout** and arrange the screens. Save your changes, then test
   moving the pointer across a linked edge. Check **Overview** for the
   current keyboard source and linked computers.

## Arrange screens

Paired computers appear automatically. Drag the tiles together or choose
the screen to move, a neighboring screen and **Left**, **Right**, **Above**
or **Below**. A mint line marks a linked edge. Zoom, pan and **Fit screens**
only change your view. Use **Manual screens** for additional named tiles.

Choose **Discard** to return to saved settings. When another computer
changes the configuration while you are editing, **Load latest** discards
your draft. **Overwrite** replaces those incoming settings with your draft.

## Everyday controls

- **Pause sharing** stops input and audio until you resume, including after
  restarting Synbad. **Activity** shows service state, per-computer layout
  sync results, restart controls and searchable logs.
- **Audio** is optional. Review **Computer access** before enabling it on
  both computers. The default route includes every paired computer. Select
  your microphone or a loopback device for input and choose an output
  device. Device and routing changes save automatically. Volume saves when
  you release the slider. See [Audio](AUDIO.md) for platform details.
- **Settings** contains clipboard sharing, computer name, startup, a
  session theme and software updates. **Advanced settings** includes the
  manual role, server address, Core port, executable override and generated
  configuration previews.
- **Computers** shows paired computers even while offline. **Forget**
  removes trust. Remove the corresponding tile separately in **Layout**.
- Closing the window keeps Synbad running when the tray is available.
  Choose **Show Synbad** or **Quit Synbad** from the macOS menu bar or
  Linux panel. On Windows, click the notification icon to reopen the
  window or right-click for the menu. On Wayland, the desktop may highlight
  the minimized window for you to select. Quitting stops sharing. If the
  tray fails to start, closing the window quits Synbad.

## Automatic reconnection

A client retries when its server is unavailable. Synbad terminates a Core
that has not connected within 30 seconds. After five consecutive failures
the retry interval starts at 60 seconds and doubles up to five minutes.
**Retry now** and **Restart sharing** reset the retry budget.

## Troubleshooting

| Symptom | Likely cause | Where to look |
|---------|--------------|---------------|
| Peer doesn't appear in the discovered list | mDNS blocked on the LAN, or both machines on different VLANs / VPNs | Check that both computers are awake on the same LAN, then use **Computers → Refresh** |
| Pairing fails with "session timed out" | Firewall is blocking TCP/24850 (default service port) | Open the port, or set a different `service_port` in `~/.config/synbad/config.toml` |
| Pairing fails with "user declined" | One side hit Decline (often: code mismatch) | Try again from a known-trusted network |
| Core crashes immediately on Start | Runtime or Core startup failure | **Activity → Core log** and persistent `core.log` and `daemon.log` in Synbad's local data directory |
| Configs out of sync between peers | A peer is offline or the firewall is blocking TCP/24851 (sync port) | Wait for the peer to come back; sync resumes automatically |
| Want to forget a paired peer | Use **Computers → Forget** | Pair again before using sync or audio |
| Want to rotate this machine's identity | Stop `synbadd`, delete `~/.config/synbad/identity/`, restart | Every peer must re-pair with you afterward |

## Files Synbad reads/writes

`core.log` captures both Core output streams, and `daemon.log` records
watchdog, exit and retry decisions. Each log is capped at 2 MiB with three
backups (`.1`–`.3`), for at most 8 MiB per log. A GUI-launched daemon also
has a capped `synbadd.log`. Logs live under `~/.local/share/synbad/` on
Linux, `~/Library/Application Support/dev.synbad.synbad/` on macOS,
or `%LOCALAPPDATA%\synbad\synbad\data\` on Windows (XDG overrides apply).

```text
~/.config/synbad/
    config.toml             user-editable settings (role, ports, screens)
    config.versions.json    Lamport stamps used by config sync (do not edit)
    trusted-peers.json      paired peers (public keys only — no secrets)
    identity/
        machine-id          stable UUID
        ed25519.secret      private key, mode 0600
        ed25519.public      public key

~/.local/share/synbad/
    bin/<tag>/deskflow-core fetched Core binary
    synergy.conf            generated layout (regenerated from config.toml)
    deskflow.ini            generated QSettings INI for the Core
    synbadd-<user>.sock     GUI ↔ daemon IPC (Unix)
```

On Windows, replace `~/.config/synbad/` with
`%APPDATA%\synbad\synbad\` and the socket with the named pipe
`\\.\pipe\synbadd-<user>`.

## Uninstalling

See [`dist/README.md`](../dist/README.md).
