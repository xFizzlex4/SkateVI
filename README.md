# SkateVI

SkateVI is a macOS port of [vise-skate](https://github.com/xdyujx/vise-skate). It lets you skate with Skate 3's
feel (pushing, flick tricks, grinds, bails) on the streets of GTA VI, running on Apple Silicon Macs through
WinMac or IronMac with [VISE](https://github.com/letilav0/VISE) installed.

Controllers work, including the DualSense and standard XInput or SDL gamepads. With `pad_prompts=auto` in
`vise-skate.ini`, button prompts switch between PlayStation and Xbox style depending on the controller you use.
Skating has no keyboard controls.

This is an offline, single-player fan project. It is not connected to Rockstar Games, Take-Two Interactive or
Electronic Arts.

## No game files included

This repository contains source code and scripts only. It does not include any GTA VI or Skate 3 files, and it
does not include prebuilt plugins.

To use SkateVI you need your own copies of:

- **GTA VI** (Xbox Series version 1.0.2.1), installed for WinMac or IronMac, with VISE installed
- **Skate 3 for Xbox 360**, as an ISO or as an extracted disc folder that contains `default.xex`

The setup script builds the mod's data from those files on your own Mac. Please don't share the generated files.

## Requirements

For building and setup you need:

- Xcode Command Line Tools (`xcode-select --install`)
- [Rust](https://rustup.rs) with the `x86_64-pc-windows-msvc` target (`rustup target add x86_64-pc-windows-msvc`).
  The runtime pins Rust 1.98.1 in `runtime/rust-toolchain.toml`.
- LLVM, for `clang-cl`, `lld-link` and `llvm-lib` (`brew install llvm`)
- [xwin](https://github.com/Jake-Shadle/xwin), CMake and Ninja (`brew install cmake ninja`)
- `git`, `python3` and `curl` (setup creates a Python venv with numpy and Pillow)
- About 5 GB of free disk space

If LLVM is installed through Homebrew but not on your `PATH`, add it first, for example
`export PATH="$(brew --prefix llvm)/bin:$PATH"`.

## Build and install

1. Clone this repository:

   ```bash
   git clone -b mac-port https://github.com/xFizzlex4/SkateVI.git
   cd SkateVI
   ```

2. Build the Windows plugin and runtime (`vise-skate.asi` and `SkateVRuntime.dll`). They are written to
   `build/win-release/`:

   ```bash
   macos/build-windows-binaries.sh
   ```

   The first run uses xwin to download the Windows CRT and SDK headers into `~/.xwin`, which means accepting
   Microsoft's license terms. If no VISE SDK is found, the script downloads the VISE v0.8.0 SDK headers into
   `~/.cache/vise-sdk-0.8.0`. You can point it at your own copy with `--vise-sdk <dir>` or `VISE_SDK_DIR`.
   Other options are `--out <dir>`, `--asi-only` and `--runtime-only`. Run
   `macos/build-windows-binaries.sh --help` to see them.

3. Close the game, then generate the mod data from your own game files and install it into your VISE folder:

   ```bash
   macos/setup-mac.sh \
     --game "/path/to/GTA VI" \
     --skate-iso "/path/to/Skate 3.iso" \
     --vise "/path/to/VISE" \
     --world-data \
     --install
   ```

   - `--game` is the GTA VI game folder, the one that contains `game_scarlett_master.exe` and the RPF files.
   - `--skate-iso` is your Skate 3 ISO or extracted disc folder. Without it, the Skate 3 data is not generated.
   - `--vise` is the VISE folder, the one that contains `vise_core.dll` and `plugins/`. It is required with
     `--install`.
   - `--world-data` also builds the world collision, rail and prop data. Leave it out if you only want to
     regenerate the boards, ramps and park data.
   - `--install` backs up the VISE folder next to itself (with a timestamp) and then copies in
     `plugins/vise-skate.asi`, `plugins/skate/`, `plugins/vise-skate.ini` and `mods/stream/vise_skate/`.
     Your existing VISE core and menu files are left in place.

   Other options are `--out <dir>` (generated files, default `./generated`), `--bin-dir <dir>` (where the
   built plugin and runtime are, default `./build/win-release`) and `--stance Regular|Goofy`. Run
   `macos/setup-mac.sh --help` for the full list.

4. Start the game and load story mode. Stand somewhere flat, on foot, then hold **LB** and press **D-pad left**
   to take out the board. [CONTROLS.md](CONTROLS.md) covers the rest of the controls.

## Settings

Settings live in `plugins/vise-skate.ini` inside your VISE folder. They are read when the game starts, so
restart the game after changing one. See [docs/configuration.md](docs/configuration.md) for the settings and
logs, and [CONTROLS.md](CONTROLS.md) for controls and common fixes.

The Windows setup scripts and docs from upstream vise-skate are still in the repository
([docs/setup.md](docs/setup.md), [docs/building.md](docs/building.md)). On a Mac, use the scripts in `macos/`
instead.

## Credits and license

SkateVI is based on [vise-skate](https://github.com/xdyujx/vise-skate) by xdyujx. Thanks to the upstream authors
and to everyone credited in [NOTICE](NOTICE), including SK8V, the Skate engine projects and VISE.

The project is under the MIT license, see [LICENSE](LICENSE), except `runtime/` and `tools/skate3/`, which are
under the Apache License 2.0 ([runtime/LICENSE](runtime/LICENSE)).
