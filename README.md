# WallFit

**100% offline** portrait ↔ landscape wallpaper reframing and redrawing studio for **Windows** and **Android**, powered by **Tauri v2** (React + TypeScript + native multithreaded Rust image engine).

## Features

- **5 Offline Fitting & Redrawing Modes**
  - **Seamless Fade**: Samples inner border strips, extrapolates a smooth 2D directional field with corner blending, and cosine-feathers the photo into the margins.
  - **Ambient Blur**: Cover-fits and fast-blurs the source photo into a color-graded backdrop, with selectable **Soft Feather** or **Elevated Card** (rounded corners + drop shadow + hairline rim).
  - **Texture Extend**: Coarse-to-fine PatchMatch exemplar synthesis with reflected initialization and Protect Subject mask exclusion.
  - **Seam Carve**: Rubinstein Forward-Energy seam removal/insertion with auto-saliency + Protect Subject mask lock and hybrid Seamless Fade handoff above `Max Stretch`.
  - **Smart Crop**: Saliency- and mask-guided auto-focus cover crop with interactive framing.
- **Interactive Canvas & Protect Subject Brush**: Drag/pinch-to-pan, scroll/pinch-to-zoom, and paint/erase protected regions so people or focal objects are never distorted or cloned into margins.
- **Display Presets & Safe-Zone Guides**: Auto-detects `This Device`, built-in desktop & phone presets, custom `W×H` with saved presets (`localStorage`), Portrait ↔ Landscape swap, Before/After split slider, and Windows taskbar / Android lock-screen safe-zone overlays.
- **Full-Resolution Offline Export**: PNG (lossless), JPEG (quality slider), and WebP (lossless) with EXIF auto-orientation, optional unsharp mask, and anti-banding dither.
  - **Windows**: Native Save File dialog defaulting to `Pictures`.
  - **Android**: Saves directly to `Pictures/WallFit` via `MediaStore` (zero storage permissions needed on Android 10+) or shares via the Android share sheet.

## Development & Build Commands

### Prerequisites
- Node.js 20+ & npm
- Rust (`rustup`, `cargo`)
- For Android APK builds:
  - JDK 21 (`JAVA_HOME`)
  - Android SDK + NDK (`ANDROID_HOME`, `NDK_HOME`)
  - Rust target `aarch64-linux-android`

### Run Desktop Dev Mode
```powershell
npm install
npm run tauri dev
```

### Run Rust Engine Tests & Typecheck
```powershell
npm run typecheck
cd src-tauri
cargo test --release
```

### Build Windows Desktop App
```powershell
npm run tauri build
```

### Build Android APK (PowerShell)
```powershell
$env:JAVA_HOME = "C:\Users\advai\AppData\Local\Android\jdk-21"
$env:ANDROID_HOME = "C:\Users\advai\AppData\Local\Android\Sdk"
$env:NDK_HOME = "$env:ANDROID_HOME\ndk\27.3.13750724"
npx tauri android build --apk --debug --target aarch64
```

To sideload the generated debug APK onto an Android device with USB debugging enabled:
```powershell
adb install -r "src-tauri\gen\android\app\build\outputs\apk\universal\debug\app-universal-debug.apk"
```
