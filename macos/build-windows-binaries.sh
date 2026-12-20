#!/usr/bin/env bash
# Cross-compile vise-skate.asi (clang-cl + xwin + lld-link, /MT static CRT) and
# SkateVRuntime.dll (Rust x86_64-pc-windows-msvc + shared xwin + lld-link, +crt-static)
# on Linux or macOS.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$HOME/.rustup/toolchains/1.98.1-x86_64-unknown-linux-gnu/bin:$PATH"

XWIN_DIR="${XWIN_DIR:-$HOME/.xwin}"
XWIN_CACHE="${XWIN_CACHE:-$HOME/.xwin-cache}"
OUT_DIR="${OUT_DIR:-$REPO_ROOT/build/win-release}"
BUILD_DIR="${BUILD_DIR:-$REPO_ROOT/build/win-cmake}"
VISE_SDK_DIR="${VISE_SDK_DIR:-}"
BUILD_ASI=1
BUILD_RUNTIME=1

usage() {
  cat <<'EOF'
Usage: macos/build-windows-binaries.sh [--vise-sdk <DIR>] [--out <DIR>] [--asi-only] [--runtime-only]

Env overrides:
  XWIN_DIR       Path to xwin splat root (default: ~/.xwin)
  VISE_SDK_DIR   Path to VISE sdk/include containing vise.h (auto-detected if unset)
  OUT_DIR        Output directory for built binaries (default: build/win-release)
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --vise-sdk) VISE_SDK_DIR="$2"; shift 2 ;;
    --out) OUT_DIR="$2"; shift 2 ;;
    --asi-only|--plugin-only) BUILD_RUNTIME=0; shift ;;
    --runtime-only) BUILD_ASI=0; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown arg: $1" >&2; usage; exit 2 ;;
  esac
done

mkdir -p "$OUT_DIR"

if [[ ! -d "$XWIN_DIR/crt" || ! -d "$XWIN_DIR/sdk" ]]; then
  echo "[SkateVI] Splating Windows CRT+SDK via xwin into $XWIN_DIR..."
  xwin --accept-license --cache-dir "$XWIN_CACHE" --arch x86_64 splat --output "$XWIN_DIR"
fi

CLANG_CL="$(command -v clang-cl || command -v clang-cl-19 || true)"
LLD_LINK="$(command -v lld-link || command -v lld-link-19 || true)"
LLVM_LIB="$(command -v llvm-lib || command -v llvm-lib-19 || true)"
if [[ -z "$CLANG_CL" || -z "$LLD_LINK" ]]; then
  echo "ERROR: clang-cl and lld-link are required." >&2
  exit 1
fi

if [[ "$BUILD_ASI" -eq 1 ]]; then
  if [[ -z "$VISE_SDK_DIR" ]]; then
    for cand in "$HOME/.cache/vise-sdk-0.8.0" "$REPO_ROOT/../VISE/sdk/include" "/workspace/wh47-vise/VISEforMac/sdk/include" "/workspace/wh59-vise/src/sdk/include"; do
      if [[ -f "$cand/vise.h" ]]; then
        VISE_SDK_DIR="$cand"
        break
      fi
    done
  fi
  if [[ -z "$VISE_SDK_DIR" || ! -f "$VISE_SDK_DIR/vise.h" ]]; then
    VISE_SDK_DIR="$HOME/.cache/vise-sdk-0.8.0"
    mkdir -p "$VISE_SDK_DIR"
    echo "[SkateVI] Fetching VISE v0.8.0 (ABI 1.8) SDK headers into $VISE_SDK_DIR..."
    for f in vise.h vise.hpp vise_game.hpp vise_natives.hpp; do
      curl -fsSL "https://raw.githubusercontent.com/letilav0/VISE/v0.8.0/sdk/include/$f" -o "$VISE_SDK_DIR/$f"
    done
  fi
  if [[ -z "$VISE_SDK_DIR" || ! -f "$VISE_SDK_DIR/vise.h" ]]; then
    echo "ERROR: vise.h not found. Pass --vise-sdk <dir> or set VISE_SDK_DIR." >&2
    exit 1
  fi

  echo "[SkateVI] Cross-building vise-skate.asi with $CLANG_CL + $LLD_LINK (/MT static CRT)..."
  CXXFLAGS_XWIN="--target=x86_64-pc-windows-msvc -fms-compatibility -fms-extensions -Wno-pragma-pack -Wno-nonportable-include-path -Wno-ignored-attributes /imsvc $XWIN_DIR/crt/include /imsvc $XWIN_DIR/sdk/include/ucrt /imsvc $XWIN_DIR/sdk/include/um /imsvc $XWIN_DIR/sdk/include/shared /MT /O2 /EHsc /utf-8"
  LDFLAGS_XWIN="/LIBPATH:$XWIN_DIR/crt/lib/x86_64 /LIBPATH:$XWIN_DIR/sdk/lib/ucrt/x86_64 /LIBPATH:$XWIN_DIR/sdk/lib/um/x86_64 /OPT:REF /OPT:ICF"

  cmake -S "$REPO_ROOT" -B "$BUILD_DIR" -G Ninja \
    -DCMAKE_SYSTEM_NAME=Windows \
    -DCMAKE_SYSTEM_PROCESSOR=AMD64 \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_C_COMPILER="$CLANG_CL" \
    -DCMAKE_CXX_COMPILER="$CLANG_CL" \
    -DCMAKE_LINKER="$LLD_LINK" \
    -DCMAKE_AR="${LLVM_LIB:-llvm-lib}" \
    -DCMAKE_CXX_FLAGS="$CXXFLAGS_XWIN" \
    -DCMAKE_EXE_LINKER_FLAGS="$LDFLAGS_XWIN" \
    -DCMAKE_MODULE_LINKER_FLAGS="$LDFLAGS_XWIN" \
    -DCMAKE_SHARED_LINKER_FLAGS="$LDFLAGS_XWIN" \
    -DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded \
    -DVISE_SDK_DIR="$VISE_SDK_DIR"

  cmake --build "$BUILD_DIR" --target vise_skate_asi
  cp -f "$BUILD_DIR/vise-skate.asi" "$OUT_DIR/vise-skate.asi"
  echo "[SkateVI] Built $OUT_DIR/vise-skate.asi"
fi

if [[ "$BUILD_RUNTIME" -eq 1 ]]; then
  echo "[SkateVI] Cross-building SkateVRuntime.dll (x86_64-pc-windows-msvc + xwin + lld-link, +crt-static)..."
  (
    cd "$REPO_ROOT/runtime"
    export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER="$LLD_LINK"
    export CC_x86_64_pc_windows_msvc="$CLANG_CL"
    export CXX_x86_64_pc_windows_msvc="$CLANG_CL"
    export AR_x86_64_pc_windows_msvc="${LLVM_LIB:-llvm-lib}"
    export CFLAGS_x86_64_pc_windows_msvc="--target=x86_64-pc-windows-msvc /imsvc $XWIN_DIR/crt/include /imsvc $XWIN_DIR/sdk/include/ucrt /imsvc $XWIN_DIR/sdk/include/um /imsvc $XWIN_DIR/sdk/include/shared"
    export RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+crt-static -L native=$XWIN_DIR/crt/lib/x86_64 -L native=$XWIN_DIR/sdk/lib/ucrt/x86_64 -L native=$XWIN_DIR/sdk/lib/um/x86_64"
    cargo build --release --target x86_64-pc-windows-msvc -p skatev-runtime
  )
  cp -f "$REPO_ROOT/runtime/target/x86_64-pc-windows-msvc/release/SkateVRuntime.dll" "$OUT_DIR/SkateVRuntime.dll" 2>/dev/null || \
    cp -f "$REPO_ROOT/runtime/target/x86_64-pc-windows-msvc/release/skatev_runtime.dll" "$OUT_DIR/SkateVRuntime.dll"
  echo "[SkateVI] Built $OUT_DIR/SkateVRuntime.dll"
fi

ls -lh "$OUT_DIR"
