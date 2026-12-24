<p align="center">
  <img src="data/repo/logo.png" width="120" alt="Mote logo">
</p>

<h1 align="center">Mote</h1>

<p align="center">
  A GNOME-native RDP and VNC client for connecting to Linux desktops.
</p>

<p align="center">
  <a href="https://mote.hyprlab.co">Website</a> ·
  <a href="docs/FEATURES.md">Features</a> ·
  <a href="docs/README.md">Documentation</a> ·
  <a href="https://github.com/hyprlab/mote/releases">Releases</a>
  <br>
  <img alt="License: AGPL-3.0" src="https://img.shields.io/badge/license-AGPL--3.0-blue">
</p>

<p align="center">
  <img src="data/repo/screenshot.png" width="900" alt="Mote showing a session beside a group of saved connections, with the other groups in a rail at the side">
  <br>
  <img src="data/repo/screenshot-editor.png" width="900" alt="The Edit Connection dialog with a connection's name, addresses, protocol, port, group and account">
</p>

---

Mote is a remote desktop client for GNOME, designed to connect to Linux
desktops over RDP and VNC. It also connects to Macs through macOS Screen
Sharing, and is available for Linux and macOS. It aims to match Remmina's RDP
and VNC plugins in a GNOME-native interface.

## Features

- Built and tested against GNOME Remote Desktop (Desktop Sharing and Remote
  Login), xrdp and KRdp over RDP, and GNOME Remote Desktop, TigerVNC and
  wayvnc over VNC.
- Macs connect through macOS Screen Sharing, signed in and encrypted, with
  the most compatible settings chosen for the macOS version.
- The remote desktop follows the local scale factor, fractional scaling
  included, and its resolution follows the window with a compatible session.
- Clipboard sharing in both directions: text, rich text, images and files
  over RDP, and text over VNC.
- Encrypted by default: a VNC server that offers no encryption stops the
  connection before the password goes out, unless the connection allows it.
- RDP H.264 decoding through FFmpeg or OpenH264, with RemoteFX as the
  fallback, and wayvnc's Open H.264 over VNC.
- Multiple monitors, sound, the microphone and a shared folder, with remote
  sessions that support them.
- SSH tunnels, RD Gateway, Wake-on-LAN and automatic reconnection.
- Import `.rdp` and `.vnc` files or Remmina profiles, or find servers on the
  local network with Scan Network.
- Settings per connection, with defaults that suit a Linux RDP or VNC server.

**[All features →](docs/FEATURES.md)**

## Installing

The Flatpak is the recommended way to install Mote. It works on any
distribution, on x86_64 and aarch64, and updates come from a signed repository:

```sh
flatpak install --user --from https://mote.hyprlab.co/flatpak/co.hyprlab.Mote.flatpakref
```

On Fedora you can install the RPM from its signed dnf repository instead, and
it updates with the rest of the system:

```sh
sudo curl -fsSLo /etc/yum.repos.d/mote.repo https://mote.hyprlab.co/rpm/mote.repo
sudo dnf install mote
```

The Debian and Ubuntu package, AppImages, the macOS app, direct `.flatpak`
downloads and the beta channel are covered in
[docs/INSTALLING.md](docs/INSTALLING.md). To build Mote yourself, see
[docs/BUILDING.md](docs/BUILDING.md).

## Documentation

| | |
| --- | --- |
| [Features](docs/FEATURES.md) | The full feature list |
| [Keyboard shortcuts](docs/KEYBOARD_SHORTCUTS.md) | Every shortcut, and how the keyboard goes to a session and comes back |
| [Installing](docs/INSTALLING.md) · [Building](docs/BUILDING.md) | Packages, the macOS app, the beta channel and building from source |
| [Roadmap](docs/ROADMAP.md) | The servers Mote is tested against, the sections it is built in, and Remmina parity |
| [Contributing](docs/CONTRIBUTING.md) · [Credits](docs/CREDITS.md) | How to contribute, and the people who have |
| [Release notes](docs/RELEASE_NOTES.md) · [Releasing](docs/RELEASING.md) | What changed in each release, and what a release page says |

## Privacy

Mote sends no telemetry or analytics. Passwords are kept in the desktop's
Secret Service (GNOME Keyring or KWallet), or the Keychain on macOS, never in
the connection files. Scan Network contacts the local network only when you
ask, and Cisco's OpenH264 is downloaded only from Settings. Mote looks for newer
versions of itself on mote.hyprlab.co, sending nothing about you or your
connections: on Linux until you turn that off in Settings, and on macOS only if
you allow it when asked.

## AI notice

Mote is built by a human maintainer who uses generative AI as a development
tool. The maintainer decides what gets built, reviews the results, tests every
release and signs off on everything that ships. The app itself contains no AI
and makes no requests to AI services.

The app icon was made by Jason M (hyprlab) in Blender.

Bug reports and pull requests are welcome whether or not AI tools were
involved, and everything merged is reviewed by a person.

## Contributing

Mote is maintained by Hyprlab with the help of the open source community. Bug
reports, feature requests, design feedback, translations and code are all
welcome. Everyone who has translated it is named in the About window and in
[CREDITS.md](docs/CREDITS.md).

Translating needs no Rust knowledge ([po/README.md](po/README.md)), and a
report that something is wrong, awkward or missing is worth as much as a
patch. **[How to contribute →](docs/CONTRIBUTING.md)**

## Contact & support

- Website: [mote.hyprlab.co](https://mote.hyprlab.co)
- Issues: [github.com/hyprlab/mote/issues](https://github.com/hyprlab/mote/issues)
- Email: [hyprlab@proton.me](mailto:hyprlab@proton.me)
- Security issues: see [SECURITY.md](docs/SECURITY.md)
- [Buy me a coffee](https://buymeacoffee.com/hyprlab)

## License

Mote is free software, licensed under the **GNU Affero General Public License
v3.0 or later** ([AGPL-3.0-or-later](LICENSE)).

© 2026 Hyprlab
