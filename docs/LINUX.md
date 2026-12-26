# Floppa Studio on Linux (Arch, CachyOS)

Built and tested in the cloud on plain Arch (branch `linux`).

## Install

Update the system first, then install the downloaded package:

    sudo pacman -Syu
    sudo pacman -U floppa-studio-linux-x86_64.pkg.tar.zst

Remove it again: `sudo pacman -R floppa-studio`. It installs to `/opt/floppa-studio`, starts with `floppa-studio`
or from the app menu, and keeps its settings in `~/.config/floppa-studio` (a normal OBS Studio is not touched).

## Bring your setup over from Windows

Floppa Studio asks at its first start, later it is in the menu Tools (or a right click on the app's icon):
`floppa-studio-import-windows` (Rust, `import/src/drive.rs`) looks on every Windows drive, also closed ones, for Floppa
Studio (installed or unpacked) and OBS Studio, and copies the chosen one: scenes, sources, pictures, sounds, videos, stream
alerts, profiles and outputs with their stream keys. The Windows drive is opened read only. The setup that was here before is
kept as `~/.config/floppa-studio/obs-studio.backup-...`. Screens, windows and cameras have to be picked once again; what else
could not come along is listed at the end and in `import-report.txt`.

## What is different from Windows

- **Game picture:** there is no game capture hook. Use Screen Capture or Window Capture (PipeWire). Your desktop
  asks which screen or window to share.
- **AMD encoding:** VAAPI (Settings, Output, Advanced mode, video encoder "FFmpeg VAAPI H.264"). It needs the
  Mesa drivers.
- **Audio:** PulseAudio sources, which work with PipeWire.
- **Per-app audio capture:** not available.
- **Filters and plugins from Windows** (for example Advanced Masks) do not come along. The importer lists them.
- **Stream chat:** install the Linux build of Floppa StreamChat for the native chat and alerts.

## Input overlay: keys in every window

Without extra rights the overlay only sees keys while an X11 window is focused (most Proton games are), and it
does not show the mouse wheel, mouse movement or side buttons. For everything in every window:

    sudo usermod -aG input $USER

Then log out and in. Know what this means: every program you run can then read your keyboard and mouse, not only
Floppa Studio. Undo it with `sudo gpasswd -d $USER input`.

## Browser sources stay empty

Turn off Settings, Advanced, Sources, browser hardware acceleration, then restart Floppa Studio.

## Updates

The app reads `floppastudio.pages.dev/linux.json` (and `linux-beta.json` with beta versions on), downloads the
package from the GitHub release `linux-<version>`, checks its SHA-256 and installs it with pacman, which asks for
your password. Test versions go only to `linux-beta.json`.

## Not tested on real hardware yet

AMD encoding, screen and window capture, audio devices, webcam, the `input` group path, a Wayland session and the
update from one Linux version to the next.

## Build it

    gh workflow run build.yml --ref linux -f platform=linux            # build and test
    gh workflow run build.yml --ref linux -f platform=linux -f release=true   # and publish a pre-release
