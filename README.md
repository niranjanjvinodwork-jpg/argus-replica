# Argus Replica

A brand-new, clean-room **Windows 11-style Task Manager** built from scratch in Rust (`eframe`/`egui` + `sysinfo` + native Windows APIs) under the **MIT License**.

- **Zero original files** copied from `Ray-lea/Argus`.
- **Tiny footprint:** ~5 MB stripped release binary (`opt-level = "s"`, `lto = "fat"`, `panic = "abort"`, `strip = true`).
- **Low CPU & RAM load:** adaptive sampling automatically throttles down to 5 seconds when unfocused/paused, reuses collector buffers, and flushes history to disk every 30 samples.

## Features

- **Processes:** Apps, Flat List, and Process Tree views; live search by name/PID; sortable columns; **End task** & **End process tree** (children first); right-click **Priority**, **Efficiency Mode (EcoQoS)**, and **Save rule**.
- **Performance:** Live sparklines for CPU (overall + per-core bars), frequency, temperature (when reported by hardware sensors), Memory & Swap, Disk throughput & partition usage, Network RX/TX rates, and GPU slot.
- **History:** Rolling timeline with selectable ranges (1 min, 5 min, 30 min, All) — click anywhere on the chart to inspect the busiest processes at that moment.
- **Ports & Network:** Active TCP/UDP endpoints with port/IP/process search (`GetExtendedTcpTable` / `GetExtendedUdpTable` on Windows; `/proc/net` on Linux).
- **File & Folder Locks:** Drag and drop any file or folder into the window (or enter a path) to see locking processes and end them (`RmStartSession` Restart Manager on Windows; `/proc/*/fd` on Linux).
- **Services:** Browse and search system services (Windows SCM / Linux `systemd`).
- **Startup Apps:** Inspect startup entries (`HKCU`/`HKLM\...\Run` on Windows; `~/.config/autostart` on Linux).
- **Settings & Rules:** Dark/Light Windows 11 Fluent theme, active & background refresh rates, history limit, and persistent auto-apply Priority/Efficiency Mode rules.

## Build

```bash
# Run unit tests
cargo test --locked

# Build optimized release binary
cargo build --release --locked
```

On GitHub, push to `main` or run **Actions → Build Windows x64** to download `argus-replica.exe`.
