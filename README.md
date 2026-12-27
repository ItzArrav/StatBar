# StatBar

A tiny Rust always-on-top widget (0.86 MB) that shows **CPU %, RAM % and temperature** in the top-right corner of the screen. No taskbar button, no install.

## Download

**[Download StatBar for Windows](https://github.com/ItzArrav/StatBar/releases/latest/download/statbar.exe)** — single `.exe`, just run it. Windows 10/11 64-bit. Unsigned, so SmartScreen may warn once (**More info → Run anyway**).

## Usage

- Double-click the widget → click-through mode (clicks pass through, stays visible)
- Right-click the widget → hide it (run `statbar.exe` again to show it)
- Run `statbar.exe` a second time → brings the existing widget back (single instance)

## Temperature

CPU temperature needs `LibreHardwareMonitorLib.dll` next to the exe. Without it the temp segment shows `--°C`. Download the DLL from LibreHardwareMonitor and drop it beside `statbar.exe`.

## Build

```bat
cargo build --release
```

Requires the Rust stable GNU toolchain with MinGW (`windres`/`ld`) on PATH (or WinLibs gcc first on PATH).
