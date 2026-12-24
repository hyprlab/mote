# Features

The full list. The [README](../README.md) carries a shorter one, and
[ROADMAP.md](ROADMAP.md) says how each part was built and tried.

## Servers

- **Linux machines first:** built and tested against GNOME Remote Desktop
  (Desktop Sharing and Remote Login), xrdp and KRdp over RDP, and GNOME
  Remote Desktop, TigerVNC and wayvnc over VNC. KRfb and x11vnc are checked
  too ([the servers](ROADMAP.md#servers)).
- **GNOME Remote Login:** server redirection, the handover from the login
  screen to the user's session, works as GNOME Remote Desktop expects.
- **Mac compatibility:** tested against macOS Screen Sharing over VNC,
  signed in and encrypted. Mote chooses the most compatible settings for
  the macOS version on its own.
- **Remmina parity:** the aim is to match Remmina's RDP and VNC plugins in a
  GNOME-native interface ([what that covers](ROADMAP.md#remmina-parity)).

## Display

- **Sharp on HiDPI displays:** the remote desktop follows the local scale
  factor, fractional scaling included.
- **Dynamic resizing:** the remote resolution follows the window with a
  session that allows it, and is scaled to fit where it doesn't.
- **Fixed resolution:** a session can keep a resolution of its own, a common
  one or any width and height, whatever size its window has. Chosen per
  connection, and changed from the session's menu.
- **Scaling modes:** resize the remote desktop, fit it to the window, or
  show one remote pixel per device pixel, chosen per connection.
- **Multiple monitors:** fullscreen on all monitors, with a screen per
  monitor where the server supports it.
- **Where a session lives:** beside the connection list in the main window,
  in a window of its own, or fullscreen, where the header at the top edge
  covers the desktop or pushes it down, as set in Settings.

## Speed

- **Fast:** RDP H.264 decoding through FFmpeg or OpenH264, with RemoteFX as
  the fallback, and VNC through wayvnc's Open H.264. No work is performed on
  the main thread that the display does not need.
- **OpenH264 from Cisco:** a system without an H.264 decoder can download
  Cisco's build from Settings, checked against Cisco's published hash
  ([H.264](BUILDING.md#h264)).
- **A small memory footprint:** the target is below 500MB. Expect around
  350MB with the RPM or Debian package.

## Sharing

- **Clipboard sharing in both directions:** text, rich text, images and
  files over RDP, and text over VNC, with the option to turn it off.
- **Sound and microphone:** playback and the microphone over RDP, each
  turned on or off per connection.
- **Shared folders:** one folder per connection, on servers that open the
  device channel (xrdp).

## Security

- **Encrypted by default:** a VNC server that offers no encryption stops the
  connection before the password goes out. This can be overridden on a
  per-connection basis.
- **VNC encryption:** RSA-AES, VeNCrypt and TLS, and Apple's SRP sign-in for
  macOS Screen Sharing.
- **Certificate trust on first use:** the fingerprint is shown, and a
  warning appears when a known server's certificate changes.
- **Passwords in the keyring:** the desktop's Secret Service (GNOME Keyring
  or KWallet), or the Keychain on macOS, never in the connection files.

## Network

- **SSH tunnels:** with keys from the SSH agent, the usual way into a Linux
  machine that exposes only SSH.
- **RD Gateway** support.
- **Wake-on-LAN:** wake the computer before connecting, with built-in fault
  tolerance.
- **Automatic reconnection** after a dropped network.
- **Other addresses:** a connection can hold the same computer's other
  addresses, such as its name on a VPN, and tries them in order.
- **Scan Network:** lists the RDP and VNC servers on the local networks,
  only when asked.

## Connections

- **Settings per connection** with defaults that suit a Linux RDP or VNC
  server, and New Connection Defaults in Settings.
- **Groups:** a rail beside the connection list shows one group at a time,
  each with a color, and initials, an emoji or an image. Connections and
  groups are moved by dragging.
- **Quick Connect:** a session to an address without a saved connection,
  which can be saved while the session is open.
- **Avatars:** a robot, an image or an emoji for each connection.
- **The connection list:** search across every group, last-used order, and
  a search field that takes `host[:port]` or `vnc://host[:port]` to connect
  at once.
- **Import and export:** `.rdp` and `.vnc` files, and Remmina's profiles.
- **Commands** run before connecting and after disconnecting.

## Sessions

- **Keyboard grab:** GNOME's own shortcuts go to the session while it has
  the keyboard, and Right Ctrl alone lets go
  ([Keyboard shortcuts](KEYBOARD_SHORTCUTS.md#in-a-session)).
- **Send Keys:** Ctrl+Alt+Delete, Super, Alt+Tab, Print Screen and
  Ctrl+Alt+F1 to F12.
- **View Only, screenshots** and the keyboard layout sent to the server.

## Platforms

- **Linux:** Flatpak, Fedora and Debian packages and AppImages, on x86_64
  and aarch64 ([Installing](INSTALLING.md)).
- **macOS:** an app for Macs with Apple silicon, from the same code.
- **Updates:** a newer version shows as an icon in the rail. The Flatpak, the
  AppImage and the macOS app install it from there; the Fedora and Debian
  packages say how. The checks can be turned off.
- **Translations:** French and Italian so far ([Credits](CREDITS.md)).
