# SkateVI — macOS / IronMac Port Plan

Base: `upstream/pr-5` (`feat/prop-physics-revamp-0.14`, which includes `upstream/main` PR #3 replay editor + `ps_pad.cpp` PlayStation HID + prop physics + trick HUD).

## 1. Native macOS / Linux Generator Pipeline (Zero Wine)

All offline asset and world-data generators are native Rust + Python 3:
- **`tools/vise-skate-gen`** (Rust, links `vicerpf-core` + `svwc`): builds natively on macOS ARM64 & Linux with Rust 1.98.1 after a 5-line Unix `FileExt::read_exact_at` + default binary name + `--compress none` patch.
- **`vicerpf`** (`0x000NULL/vicerpf` @ `582b5ab`, MIT, Rust): builds natively via `cargo build --release` for `ramps` / `previews` / `park-rails` glTF conversion.
- **`xex_image`** (`runtime/xex-image`), **`skate-xma`** (`becaring/SK8V/rust/skate-xma`), **`skate_rail_census`** (`tools/gen/skate_rail_census`): all pure Rust, compile natively on macOS ARM64 / Linux.
- **`tools/skate3/*.py`**: pure Python 3 (`xiso.py`, `prepare-skate.py`, `convert-skate-data.py`, `prepare-skate-audio.py`, `prepare-audio-tuning.py`) with `numpy` + `Pillow`.
- **`macos/setup-mac.sh`**: native POSIX/macOS orchestrator replacing `setup.ps1` / `install.ps1` / `Setup - Player.cmd`.

Uncompressed worldcache tiles (`--compress none`) are natively supported by both `src/world_cache_core.hpp` and `runtime/skatev-runtime/src/tiles.rs` (`h.compression == 0`), bypassing Windows `cabinet.dll` `CreateDecompressor(LZMS)` which can stub/fail under Wine.

## 2. In-Game Binaries (Cross-Compiled for WinMac / VISE x64)

GTA 6 runs as a Windows x64 process under IronMac / WinMac with VISE (`vise_core.dll`):
- **`SkateVRuntime.dll`** (`runtime/`): Rust workspace cross-compiled to `x86_64-pc-windows-msvc` (via `cargo-xwin`) or `x86_64-pc-windows-gnu`.
- **`vise-skate.asi`** (`src/*.cpp`): C++20 DLL with ~40 MSVC `__try`/`__except` SEH blocks and `/MT` static CRT (zero `VCRUNTIME140.dll` dependency). Cross-compile with `clang-cl` + `xwin` (preserves native MSVC SEH + ABI + `#pragma comment(lib, ...)`).
- Pre-baking `props.svpm` natively via `setup-mac.sh` and installing it into `plugins/skate/cache/props.svpm` prevents `prop_bake_job.rs` from spawning `vise-skate-gen.exe` inside Wine at game launch.

## 3. Universal Controller Support (DualSense First-Class + Xbox / DS4 / Generic)

IronMac exposes controllers to GTA 6 via:
- **IronMac Native DualSense** (`WINMAC_DUALSENSE=1`): owns **XInput slot 0** with native macOS IOKit rumble, adaptive triggers, touchpad, and `WINMAC_PROMPTS=auto|ps|xbox`.
- **Wine `xinput1_4.dll`**: maps Xbox Series/One/360, DualShock 4, DualSense (when native DualSense is off), and generic gamepads to XInput slots 0–3.
- **`ps_pad.cpp` HID fallback**: direct Sony HID reader for DualSense (`0x0CE6`), DualSense Edge (`0x0DF2`), and DS4 (`0x05C4`, `0x09CC`, `0x0BA0`) over USB & Bluetooth when XInput has no pad.

Port changes planned in `src/plugin_entry.cpp` + `vise-skate.ini`:
1. Keep `pad_source=auto` default (SDL3 if loaded -> XInput -> Sony HID fallback) so IronMac Native DualSense AND Wine XInput (Xbox/DS4/generic) work out of the box without fighting IOKit handles.
2. Add `pad_prompts=auto|playstation|xbox` INI key. In `auto` mode, detect PlayStation prompts when:
   - `WINMAC_DUALSENSE=1` (IronMac native DualSense owning XInput slot 0) or `WINMAC_PROMPTS=ps`, OR
   - `source == "PlayStation (HID)"` or SDL3 vendor `0x054C`, OR
   - One-shot VID `0x054C` probe on XInput connect (without keeping a competing HID read thread open).
3. Ensure `pspad::set_wanted(false)` whenever XInput/SDL3 is active so the HID thread stays parked and never contends with IronMac's DualSense IOKit bridge.

## 4. WinMac / macOS Runtime Items to Verify in Live Testing

- **`hud_overlay.cpp`** (`WS_EX_LAYERED` Win32 window + GDI/DWM/WIC): verify visibility over Metal borderless window; ensure clean fallback (`hud_overlay=0`) if macOS compositor clips layered child windows.
- **`audio_out.cpp`** (WASAPI + XAudio2): verify CoreAudio routing under Wine; default to whichever backend has lowest latency and zero crackle.
- **`pose.cpp`** & **`board.cpp`**: verify GTA 6 1.0.2.1 offsets and VISE TLS slot 2 compatibility under WinMac.
