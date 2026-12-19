#!/usr/bin/env bash
# SkateVI (Mac / IronMac) native asset generator & VISE installer skeleton.
# Runs all Rust + Python 3 generators natively on macOS ARM64 / Linux (zero Wine).
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: macos/setup-mac.sh --game <GTA6_DIR> --vise <VISE_DIR> [--skate-iso <SKATE3_ISO_OR_DIR>] [--out <GEN_DIR>] [--world-data] [--install]

Options:
  --game <dir>        Path to GTA VI 1.0.2.1 game folder (contains game_scarlett_master.exe + RPFs)
  --vise <dir>        Path to VISE folder (contains vise_core.dll; e.g. <IronMac>/target/vise)
  --skate-iso <path>  Path to your own Skate 3 Xbox 360 ISO or extracted disc folder
  --out <dir>         Generated output directory (default: ./generated)
  --world-data        Also build world-cache (--compress none), map-rails, entity-bounds, prop-bake
  --install           Copy generated data/runtime/plugin into <VISE_DIR>/plugins/skate/
  -h, --help          Show this help
EOF
}

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

GAME_DIR=""
VISE_DIR=""
SKATE_ISO=""
GEN_DIR="$REPO_ROOT/generated"
WORLD_DATA=0
DO_INSTALL=0
JOBS="$(sysctl -n hw.logicalcpu 2>/dev/null || nproc 2>/dev/null || echo 4)"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --game) GAME_DIR="$2"; shift 2 ;;
    --vise) VISE_DIR="$2"; shift 2 ;;
    --skate-iso) SKATE_ISO="$2"; shift 2 ;;
    --out) GEN_DIR="$2"; shift 2 ;;
    --world-data) WORLD_DATA=1; shift ;;
    --install) DO_INSTALL=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown argument: $1" >&2; usage; exit 2 ;;
  esac
done

check_tool() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "ERROR: missing required tool: $1" >&2
    exit 1
  fi
}

check_tool cargo
check_tool python3

echo "[SkateVI] Repo: $REPO_ROOT"
echo "[SkateVI] Out:  $GEN_DIR (jobs=$JOBS)"

# 1. Build native vise-skate-gen
echo "[SkateVI] Building native vise-skate-gen..."
(cd "$REPO_ROOT/tools/vise-skate-gen" && cargo build --release --locked)
GEN_BIN="$REPO_ROOT/tools/vise-skate-gen/target/release/vise-skate-gen"

# 2. Build native xex_image
echo "[SkateVI] Building native xex_image..."
(cd "$REPO_ROOT/runtime" && cargo build --release -p xex-image)
XEX_BIN="$REPO_ROOT/runtime/target/release/xex_image"

# 3. Validate inputs before running generators
if [[ -z "$GAME_DIR" || ! -d "$GAME_DIR" ]]; then
  echo "ERROR: --game <GTA6_DIR> is required and must exist." >&2
  exit 1
fi

export VISE_SKATE_GAME="$GAME_DIR"
export VISE_SKATE_GENERATED="$GEN_DIR"
mkdir -p "$GEN_DIR/data" "$GEN_DIR/world" "$GEN_DIR/work" "$GEN_DIR/mods/stream/vise_skate"

# 4. Optional Skate 3 disc conversion (native Python 3 + native xex_image + native skate-xma)
if [[ -n "$SKATE_ISO" ]]; then
  echo "[SkateVI] Skate 3 disc conversion stage ready: $SKATE_ISO"
  echo "          (Requires pinned donor tools + skate-xma binary; run tools/skate3/prepare-skate.py)"
fi

# 5. Native world-data generation (uses --compress none on macOS/Linux to bypass Windows cabinet.dll)
if [[ "$WORLD_DATA" -eq 1 ]]; then
  echo "[SkateVI] Generating prop-bake, world-cache (--compress none), map-rails, entity-bounds..."
  "$GEN_BIN" prop-bake --jobs "$JOBS" --out "$GEN_DIR/data/props.svpm"
  "$GEN_BIN" world-cache --compress none --jobs "$JOBS" --out "$GEN_DIR/world/worldcache"
  "$GEN_BIN" map-rails --jobs "$JOBS" --out "$GEN_DIR/world/rails_prebake"
  "$GEN_BIN" entity-bounds --vehicles --out "$GEN_DIR/world/bounds"
fi

# 6. Install into VISE target folder
if [[ "$DO_INSTALL" -eq 1 ]]; then
  if [[ -z "$VISE_DIR" || ! -d "$VISE_DIR" ]]; then
    echo "ERROR: --vise <VISE_DIR> is required for --install." >&2
    exit 1
  fi
  echo "[SkateVI] Installing into $VISE_DIR/plugins/skate/..."
  mkdir -p "$VISE_DIR/plugins/skate/data" "$VISE_DIR/plugins/skate/cache" "$VISE_DIR/plugins/skate/world"
  [[ -f "$GEN_DIR/data/props.svpm" ]] && cp -f "$GEN_DIR/data/props.svpm" "$VISE_DIR/plugins/skate/cache/props.svpm"
  echo "[SkateVI] Install stage complete."
fi

echo "[SkateVI] Done."
