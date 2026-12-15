# Raven

Raven is a small Windows utility for playing dark games. It adjusts your display's gamma curve so you can see into shadows, draws a crosshair overlay on top of any game, and includes a few Roblox-specific options. It doesn't inject anything into the game or touch its files.

## About this project

Raven is a personal project, and honestly a pretty niche one. I made it for myself because I wanted two things when playing dark games like ARMO on Roblox: a gamma / fullbright style filter to see into shadows, and a customisable crosshair overlay like the paid crosshair apps offer, without paying for it. It does those two jobs and a few Roblox tweaks, and nothing more. It is not meant to be a big or polished product, so don't expect a roadmap or support. It is free to use, and if it helps you too, that's great.

## Features

**Display filter**
Brightness, contrast, gamma, shadow and highlight controls applied through the Windows gamma ramp. It works in any game and in fullscreen. On NVIDIA cards there is also a Digital Vibrance slider for stronger colours. You can save presets for each game and switch between them with a hotkey, from the tray menu or from the Presets list, and share a whole game's presets with friends as a short code they paste into Raven. Changes can fade in over a split second, a small message appears on screen when you use a hotkey, and a panic hotkey puts your screen back to normal. Raven warns you if Windows HDR is on, because the filter can't work then.

**Crosshair overlay**
Choose from the built-in library or design your own from layers: lines, dots, circles and your own PNG images, each with its own colour, opacity, outline and offset. Layers can pulse, spin or breathe, and the designer has undo and redo. Share a crosshair as a short code (it carries the creator's name and your layer names) and import one by pasting it, or save it as a PNG picture. The overlay doesn't take clicks and stays on top of the game. It is hidden from screenshots and recordings by default, and you can turn that off in Settings → General.

**Roblox**
- Toggle a set of allowlisted FastFlags (Vulkan renderer, DPI scaling, grass, textures, anti-aliasing and more). Raven writes them to the Bloxstrap or Corestrap configuration.
- Turn on NVIDIA Smooth Motion for Roblox. Raven sets it on the driver profile and sets it again automatically whenever Roblox updates. Smooth Motion is only available on NVIDIA RTX 40 and 50 series cards. Raven disables the option on other GPUs.
- Turn on NVIDIA Ultra Low Latency for Roblox to cut input lag. It needs the DirectX 11 renderer, so it can't be combined with Smooth Motion, which needs Vulkan. Works on any NVIDIA GPU.

**Updates**
Raven checks GitHub for new releases. When one is available it asks whether you want to install it.

## Requirements

- Windows 10 (version 2004 or later) or Windows 11
- For FastFlags: Bloxstrap or Corestrap
- For Smooth Motion: an NVIDIA RTX 40 or 50 series GPU with a current driver

## Installation

Download `Raven_x.x.x_x64-setup.exe` from the [latest release](../../releases/latest) and run it. It installs for your user account only, so you don't need admin rights. You'll get a Start menu shortcut and a desktop shortcut.

Closing the window quits Raven, which also puts your screen back to normal. If you want it to keep your filter and crosshair running in the system tray after you close the window, turn on **Keep running when closed** in Settings → General. The tray icon reopens Raven, switches presets or exits it.

Raven closes any other copy of itself when it starts, so an old version left in the tray can't fight over your screen colours.

Two actions ask for administrator permission. One is turning Smooth Motion on or off, because it changes the NVIDIA driver profile. The other is unlocking the full gamma range, a one-time registry change that lets the filter reach stronger values.

## Hotkeys

All hotkeys work while a game has focus.

| Shortcut | Action |
|---|---|
| `Ctrl` `Alt` `N` | Turn the display filter on or off |
| `Ctrl` `Alt` `1`–`9` | Load a preset for the current game |
| `Ctrl` `Alt` `PgUp` / `PgDn` | Switch to the previous or next game |
| `Ctrl` `Alt` `↑` / `↓` | Raise or lower gamma |
| `Ctrl` `Alt` `C` | Show or hide the crosshair |
| `Ctrl` `Alt` `0` | Panic: turn the filter off and restore the screen |

## Settings

Settings and presets are stored in `%APPDATA%\Raven\settings.txt`. Uninstalling Raven leaves this file in place, so reinstalling keeps your setup.

## Building from source

Raven is written in Rust. The interface uses [GPUI](https://www.gpui.rs), the UI framework behind Zed, so there is no web view and no Node.js.

You need [Rust](https://rustup.rs) (stable, MSVC toolchain) and Visual Studio Build Tools with the "Desktop development with C++" workload.

```sh
cargo run            # run a debug build
cargo build --release
cargo test
```

The installer is built with [NSIS](https://nsis.sourceforge.io) from `installer.nsi`, and the release workflow signs it for the in app updater.
