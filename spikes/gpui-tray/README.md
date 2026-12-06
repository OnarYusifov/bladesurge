# Spike: a tray icon and a GPUI popup on Windows

This spike is for issue #4. The branch is not merged. The spike has no visual design (#11), and it does not touch Riot Client.

## What it does

- It adds a tray icon (a blue square).
- A left click on the icon opens a popup next to the icon. The popup has no title bar. It shows three rows with synthetic names: `Main#EUW`, `Smurf#TR`, `Alt#EUW`.
- The popup closes when it loses the focus. A second click on the icon also closes it.
- A right click on the icon shows a native menu with **Quit**.
- The program has no taskbar button. It continues to run when no window is open.

## Run it

Rust 1.100.0 or newer is necessary. The first build downloads the Zed repo (about 430 MB) and needs about 4 GB in `target/`.

```powershell
cd spikes/gpui-tray
cargo run --release
```

The release program has no console. To see the log lines, use the debug build:

```powershell
cargo run
```

To stop the program, right-click the tray icon and select **Quit**.

The argument `--demo-cycle` opens the popup at the start and closes it after 2 seconds. Use it only to measure the memory. The popup is a topmost window, so it shows above a full-screen game.

## Packages

| Package | Version | Why |
|---|---|---|
| `gpui` | git, `zed-industries/zed` at `344bcda06a42` | The UI. The crates.io release 0.2.2 has no `QuitMode::Explicit` |
| `gpui_platform` | the same commit | Starts the Windows platform of GPUI |
| `tray-icon` | 0.28.0 | The tray icon. Its `menu` module (`muda` 0.22.2) gives the native menu |
| `futures` | 0.3 | A channel from the tray callbacks to a GPUI task |
| `windows` | 0.62 | The DPI of the monitor at the tray icon |
