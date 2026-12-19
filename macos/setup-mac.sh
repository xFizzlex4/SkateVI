#!/usr/bin/env bash
# SkateVI (Mac / IronMac) — Full Native Asset Generator & VISE Installer
# Runs all Rust + Python 3 generators natively on macOS ARM64 / Linux (zero Wine).
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: macos/setup-mac.sh --game <GTA6_DIR> [--vise <VISE_DIR>] [--skate-iso <ISO_OR_DIR>] [--out <GEN_DIR>] [--world-data] [--install]

Options:
  --game <dir>        Path to GTA VI 1.0.2.1 game folder (contains game_scarlett_master.exe + RPFs)
  --vise <dir>        Path to VISE folder (contains vise_core.dll; e.g. <IronMac>/target/vise)
  --skate-iso <path>  Path to your own Skate 3 Xbox 360 ISO or extracted disc folder
  --out <dir>         Generated output directory (default: ./generated)
  --bin-dir <dir>     Directory holding cross-built vise-skate.asi & SkateVRuntime.dll (default: ./build/win-release)
  --world-data        Also build world-cache (--compress none), map-rails, entity-bounds, prop-bake
  --install           Back up <VISE_DIR> and install plugins/vise-skate.asi, plugins/skate/**, mods/stream/vise_skate/**
  --stance <R|G>      Regular (default) or Goofy stance
  -h, --help          Show this help
EOF
}

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$HOME/.rustup/toolchains/1.98.1-x86_64-unknown-linux-gnu/bin:$PATH"

GAME_DIR=""
VISE_DIR=""
SKATE_ISO=""
GEN_DIR="$REPO_ROOT/generated"
BIN_DIR="$REPO_ROOT/build/win-release"
WORLD_DATA=0
DO_INSTALL=0
STANCE="Regular"
JOBS="$(sysctl -n hw.logicalcpu 2>/dev/null || nproc 2>/dev/null || echo 4)"

VICERPF_REV="582b5abee574c5a748728199322627dd7914d8ef"
DONOR_REV="cb7968930f14dad38457e98720d1a274e469eec2"
SK8V_REV="6a1a6e2e369d1bc11382636400ed2b9d99a58142"
NAMES_URL="https://raw.githubusercontent.com/rpfexplorer/ViceViewerVI/17fe80068866f52c231811d343f04b64ed1c5d6b/names.txt.gz"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --game) GAME_DIR="$2"; shift 2 ;;
    --vise) VISE_DIR="$2"; shift 2 ;;
    --skate-iso) SKATE_ISO="$2"; shift 2 ;;
    --out) GEN_DIR="$2"; shift 2 ;;
    --bin-dir) BIN_DIR="$2"; shift 2 ;;
    --world-data) WORLD_DATA=1; shift ;;
    --install) DO_INSTALL=1; shift ;;
    --stance) STANCE="$2"; shift 2 ;;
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
check_tool git
check_tool python3
check_tool curl

TOOLS_BUILD="$REPO_ROOT/build/native-tools"
WORK_DIR="$GEN_DIR/work"
UPSTREAM_DIR="$WORK_DIR/upstream"
VENV_DIR="$TOOLS_BUILD/venv"
mkdir -p "$TOOLS_BUILD" "$GEN_DIR/data" "$GEN_DIR/world" "$WORK_DIR" "$UPSTREAM_DIR" "$GEN_DIR/mods/stream/vise_skate"

echo "[SkateVI] Repo: $REPO_ROOT"
echo "[SkateVI] Out:  $GEN_DIR (jobs=$JOBS)"

# 1. Build native vise-skate-gen
echo "[SkateVI] [1/6] Building native vise-skate-gen..."
(cd "$REPO_ROOT/tools/vise-skate-gen" && cargo build --release --locked)
GEN_BIN="$REPO_ROOT/tools/vise-skate-gen/target/release/vise-skate-gen"

# 2. Build native vicerpf CLI (0x000NULL/vicerpf @ pinned rev)
echo "[SkateVI] [2/6] Building native vicerpf @ ${VICERPF_REV:0:7}..."
VICERPF_SRC="$TOOLS_BUILD/vicerpf"
if [[ ! -d "$VICERPF_SRC/.git" ]]; then
  git clone --no-checkout https://github.com/0x000NULL/vicerpf.git "$VICERPF_SRC"
fi
(cd "$VICERPF_SRC" && git fetch --quiet origin "$VICERPF_REV" 2>/dev/null || true; git checkout --quiet "$VICERPF_REV" && cargo build --release)
VICERPF_BIN="$VICERPF_SRC/target/release/vicerpf"
export VISE_SKATE_VICERPF="$VICERPF_BIN"

# 3. Build native xex_image & skate_rail_census
echo "[SkateVI] [3/6] Building native xex_image & skate_rail_census..."
(cd "$REPO_ROOT/runtime" && cargo build --release -p xex-image)
XEX_BIN="$REPO_ROOT/runtime/target/release/xex_image"
(cd "$REPO_ROOT/tools/gen/skate_rail_census" && cargo build --release --target-dir "$WORK_DIR/skate_rail_census/target")
CENSUS_BIN="$WORK_DIR/skate_rail_census/target/release/skate_rail_census"
export VISE_SKATE_CENSUS="$CENSUS_BIN"

# 4. Prepare Python 3 venv (numpy + Pillow) for Skate 3 disc conversion
ensure_venv() {
  if [[ ! -x "$VENV_DIR/bin/python" ]]; then
    echo "[SkateVI] Creating Python 3 venv at $VENV_DIR..."
    python3 -m venv "$VENV_DIR"
    "$VENV_DIR/bin/pip" install --quiet --upgrade pip numpy Pillow
  fi
}

# 5. Optional Skate 3 Xbox 360 ISO extraction & conversion (native Python 3 + native xex_image + native skate-xma)
if [[ -n "$SKATE_ISO" ]]; then
  echo "[SkateVI] [4/6] Converting Skate 3 disc natively from $SKATE_ISO..."
  ensure_venv
  # Stage pinned SK8V (rust/skate-xma) & donor engine tools
  SK8V_DIR="$UPSTREAM_DIR/SK8V"
  if [[ ! -d "$SK8V_DIR/rust/skate-xma" ]]; then
    mkdir -p "$SK8V_DIR"
    curl -fsSL "https://github.com/becaring/SK8V/archive/${SK8V_REV}.tar.gz" | tar -xz --strip-components=1 -C "$SK8V_DIR"
  fi
  (cd "$SK8V_DIR/rust/skate-xma" && cargo build --release)
  SKATE_XMA_BIN="$SK8V_DIR/rust/skate-xma/target/release/skate-xma"

  DONOR_DIR="$UPSTREAM_DIR/skate-3-rust-engine-donor"
  if [[ ! -d "$DONOR_DIR/tools/asset_pipeline" ]]; then
    mkdir -p "$DONOR_DIR"
    curl -fsSL "https://github.com/SK8-ENGINE/skate-3-rust-engine/archive/${DONOR_REV}.tar.gz" | tar -xz --strip-components=1 -C "$DONOR_DIR"
  fi

  "$VENV_DIR/bin/python" -B "$REPO_ROOT/tools/skate3/prepare-skate.py" \
    --skate "$SKATE_ISO" \
    --out "$GEN_DIR/skate-data" \
    --work "$WORK_DIR/skate3" \
    --donor "$DONOR_DIR" \
    --decoder "$SKATE_XMA_BIN" \
    --xex-tool "$XEX_BIN"
else
  echo "[SkateVI] [4/6] Skipping Skate 3 disc conversion (pass --skate-iso <ISO_OR_DIR> to run)."
fi

# 6. Validate GTA VI game folder and run native vise-skate-gen asset/world generators
if [[ -z "$GAME_DIR" || ! -d "$GAME_DIR" ]]; then
  echo "ERROR: --game <GTA6_DIR> is required and must exist." >&2
  exit 1
fi

# Stage ViceViewerVI names list if missing
NAMES_TXT="$WORK_DIR/names.txt"
if [[ ! -f "$NAMES_TXT" ]]; then
  echo "[SkateVI] Fetching ViceViewerVI names.txt.gz..."
  curl -fsSL "$NAMES_URL" | gunzip -c > "$NAMES_TXT"
fi
export VICERPF_NAMES="$NAMES_TXT"
export VISE_SKATE_GAME="$GAME_DIR"
export VISE_SKATE_GENERATED="$GEN_DIR"

echo "[SkateVI] [5/6] Generating boards, ramps, previews, park-rails..."
"$GEN_BIN" board-zdr
"$GEN_BIN" board-models
"$GEN_BIN" ramp-models
"$GEN_BIN" previews
"$GEN_BIN" park-rails

if [[ "$WORLD_DATA" -eq 1 ]]; then
  echo "[SkateVI] Generating prop-bake, world-cache (--compress none), map-rails, entity-bounds..."
  "$GEN_BIN" prop-bake --jobs "$JOBS" --out "$GEN_DIR/data/props.svpm"
  "$GEN_BIN" world-cache --compress none --jobs "$JOBS" --out "$GEN_DIR/world/worldcache"
  "$GEN_BIN" map-rails --jobs "$JOBS" --out "$GEN_DIR/world/rails_prebake"
  "$GEN_BIN" entity-bounds --vehicles --out "$GEN_DIR/world/bounds"
fi

# 7. Install into IronMac/target/vise/ with automatic backup (preserving patched VISE core/menu)
if [[ "$DO_INSTALL" -eq 1 ]]; then
  if [[ -z "$VISE_DIR" || ! -d "$VISE_DIR" ]]; then
    echo "ERROR: --vise <VISE_DIR> is required for --install." >&2
    exit 1
  fi
  BACKUP_DIR="${VISE_DIR%/}.backup-$(date +%Y%m%d-%H%M%S)"
  echo "[SkateVI] [6/6] Backing up $VISE_DIR -> $BACKUP_DIR..."
  cp -a "$VISE_DIR" "$BACKUP_DIR"

  mkdir -p "$VISE_DIR/plugins/skate/data" "$VISE_DIR/plugins/skate/cache" "$VISE_DIR/plugins/skate/world" "$VISE_DIR/mods/stream/vise_skate"
  [[ -f "$BIN_DIR/vise-skate.asi" ]] && cp -f "$BIN_DIR/vise-skate.asi" "$VISE_DIR/plugins/vise-skate.asi"
  [[ -f "$BIN_DIR/SkateVRuntime.dll" ]] && cp -f "$BIN_DIR/SkateVRuntime.dll" "$VISE_DIR/plugins/skate/SkateVRuntime.dll"

  # Write vise-skate.ini with Mac-friendly defaults (pad_source=auto, pad_prompts=auto)
  cp -f "$REPO_ROOT/vise-skate.ini" "$VISE_DIR/plugins/vise-skate.ini"
  if [[ "$STANCE" == "Goofy" ]]; then
    echo "; Stance: Goofy" >> "$VISE_DIR/plugins/vise-skate.ini"
  fi

  # Copy generated data, pre-baked props.svpm, worldcache, board ZDRs, and Skate 3 data
  cp -af "$GEN_DIR/data/." "$VISE_DIR/plugins/skate/data/" 2>/dev/null || true
  [[ -f "$GEN_DIR/data/props.svpm" ]] && cp -f "$GEN_DIR/data/props.svpm" "$VISE_DIR/plugins/skate/cache/props.svpm"
  [[ -d "$GEN_DIR/world/worldcache" ]] && cp -af "$GEN_DIR/world/worldcache" "$VISE_DIR/plugins/skate/world/"
  [[ -d "$GEN_DIR/world/rails_prebake" ]] && cp -af "$GEN_DIR/world/rails_prebake" "$VISE_DIR/plugins/skate/world/"
  [[ -d "$GEN_DIR/world/bounds" ]] && cp -af "$GEN_DIR/world/bounds" "$VISE_DIR/plugins/skate/cache/"
  [[ -d "$GEN_DIR/skate-data" ]] && cp -af "$GEN_DIR/skate-data/." "$VISE_DIR/plugins/skate/"
  cp -af "$GEN_DIR/mods/stream/vise_skate/." "$VISE_DIR/mods/stream/vise_skate/" 2>/dev/null || true
  echo "[SkateVI] Installed into $VISE_DIR (IronMac VISE core/menu preserved; backup at $BACKUP_DIR)."
fi

echo "[SkateVI] Done."
