# Windows Mobile Shell

A gesture-driven Metro UI shell in Windows 11 Fluent style built with **Rust** and **Slint**, targeting **Windows 11 ARM64** touchscreen phones and tablets (with a built-in Linux simulator mode for desktop development).

## Key Features

- **Metro Live Tiles Start Card**: Translucent Windows 11 Bloom cobalt tiles inspired by Windows 10 Mobile Lumia, with live clock updates, tile resizing (`Small`, `Medium`, `Wide`), reordering, pinning, and JSON layout persistence.
- **1-Card-Per-App Workspace Model**:
  - Start (Metro Grid) is permanently locked at index `0` and cannot be killed.
  - Opening an app creates a card to the right of Start.
  - Active app cards automatically move to the rightmost (frontmost) position.
- **Gesture Navigation**:
  - **Swipe up on Start bottom sheet**: Opens **All Apps** with live search and Pin/Unpin to Metro grid.
  - **Swipe up from any App Card**: Returns to the Start Metro Grid card.
  - **Swipe up and hold on the bottom bar**: Opens **Recent Apps** overview (swipe app cards up or tap Close to kill; Start card is locked).
  - **Swipe right on the bottom bar**: Cycles through open workspace cards.
- **Responsive Phone & Tablet Form Factors**:
  - **Phone**: Defaults to portrait vertical Metro grid, adapts to landscape. Quick Settings pulls down full-width from the top.
  - **Tablet**: Defaults to landscape horizontal Metro grid, adapts to portrait. Quick Settings pulls down from the top-right as a floating panel.
- **Hybrid Platform Layer**:
  - **Windows 11 ARM64 (`aarch64-pc-windows-msvc`)**: Discovers Windows Start Menu `.lnk` shortcuts + inbox apps, launches via `ShellExecuteW`/`Command`, focuses via `EnumWindows` + `SetForegroundWindow`, terminates via `TerminateProcess`, and reads live battery via `GetSystemPowerStatus`.
  - **Linux Simulator**: Interactive simulated app cards for local development and testing.

## Keyboard Shortcuts (Development & Accessibility)

- `F1`: Phone Portrait (`412x860`)
- `F2`: Phone Landscape (`820x412`)
- `F3`: Tablet Landscape (`1180x760`)
- `F4`: Tablet Portrait (`760x1080`)
- `Alt + Right` / `Alt + Left`: Switch workspace cards
- `Alt + Up`: Toggle Recent Apps overview
- `Esc`: Dismiss open overlays or return to Start

## Running on Windows 11 (ARM64 & AMD64)

Download `windows-mobile-shell-win11-arm64.zip` (for ARM64) or `windows-mobile-shell-win11-amd64.zip` (for x86_64/AMD64) from GitHub Actions artifacts and extract `windows-mobile-shell.exe`:

```powershell
# Default on Windows 11: fullscreen shell with auto Phone/Tablet orientation detection
.\windows-mobile-shell.exe

# Full Shell Mode: hides the default Windows taskbar (restored automatically on exit)
.\windows-mobile-shell.exe --shell

# Windowed testing presets on desktop
.\windows-mobile-shell.exe --phone
.\windows-mobile-shell.exe --tablet
```

## Running Locally on Linux (Simulator)

```bash
cargo test
cargo run              # Phone portrait default
cargo run -- --tablet  # Tablet landscape default
```

## Building for Windows 11 ARM64

Automated via `.github/workflows/build-windows-arm64.yml` targeting `aarch64-pc-windows-msvc`.
