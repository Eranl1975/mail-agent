#!/usr/bin/env bash
# ──────────────────────────────────────────────────────────────────────────────
# Mail Agent — one-command setup for macOS and Linux.
#
# Usage:
#   bash scripts/setup.sh          # from project root
#   curl -sSL <raw-url> | bash     # remote bootstrap (future)
#
# Installs (if missing):
#   - Python 3.10+
#   - Git
#   - Node.js 22+
#   - Rust (via rustup)
#   - Platform libraries (WebKitGTK, GTK3, libsecret, etc. on Linux)
#   - Python packages: fpdf2, markdown
#   - npm dependencies
#   - macOS icon.icns (generated from icon.png)
# ──────────────────────────────────────────────────────────────────────────────

set -euo pipefail

# ── Helpers ──────────────────────────────────────────────────────────────────

STEP=1
TOTAL=9

step()  { printf "\n\033[36m[%d/%d] %s\033[0m\n" "$STEP" "$TOTAL" "$1"; STEP=$((STEP + 1)); }
ok()    { printf "  \033[32m[OK]\033[0m %s\n" "$1"; }
skip()  { printf "  \033[90m[SKIP]\033[0m %s — already installed\n" "$1"; }
warn()  { printf "  \033[33m[WARN]\033[0m %s\n" "$1"; }
fail()  { printf "  \033[31m[FAIL]\033[0m %s\n" "$1"; }

has() { command -v "$1" &>/dev/null; }

PROJECT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$PROJECT_ROOT"

OS="$(uname -s)"

echo ""
echo "============================================="
echo "  Mail Agent — Setup ($OS)"
echo "============================================="
echo "  Project: $PROJECT_ROOT"
echo ""

# ── Detect package manager ───────────────────────────────────────────────────

PKG_MGR=""

if [[ "$OS" == "Darwin" ]]; then
    if has brew; then
        PKG_MGR="brew"
    else
        step "Installing Homebrew (macOS package manager)"
        /bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
        # Add to PATH for this session
        if [[ -f /opt/homebrew/bin/brew ]]; then
            eval "$(/opt/homebrew/bin/brew shellenv)"
        elif [[ -f /usr/local/bin/brew ]]; then
            eval "$(/usr/local/bin/brew shellenv)"
        fi
        PKG_MGR="brew"
        ok "Homebrew installed"
    fi
elif [[ "$OS" == "Linux" ]]; then
    if has apt-get; then
        PKG_MGR="apt"
    elif has dnf; then
        PKG_MGR="dnf"
    elif has pacman; then
        PKG_MGR="pacman"
    else
        warn "No supported package manager found (apt/dnf/pacman)."
        warn "You may need to install dependencies manually."
    fi
fi

# ── 1. Python ────────────────────────────────────────────────────────────────

step "Checking Python 3.10+"

PYTHON_CMD=""
for candidate in python3 python; do
    if has "$candidate"; then
        ver="$("$candidate" --version 2>&1 | grep -oP '\d+\.\d+' | head -1)"
        major="${ver%%.*}"
        minor="${ver#*.}"
        if [[ "$major" -ge 3 && "$minor" -ge 10 ]]; then
            PYTHON_CMD="$candidate"
            break
        fi
    fi
done

if [[ -n "$PYTHON_CMD" ]]; then
    skip "Python ($PYTHON_CMD — $($PYTHON_CMD --version 2>&1))"
else
    echo "  Installing Python..."
    case "$PKG_MGR" in
        brew)   brew install python@3.12 ;;
        apt)    sudo apt-get update && sudo apt-get install -y python3 python3-pip python3-venv ;;
        dnf)    sudo dnf install -y python3 python3-pip ;;
        pacman) sudo pacman -Sy --noconfirm python python-pip ;;
        *)      fail "Please install Python 3.10+ manually"; exit 1 ;;
    esac
    PYTHON_CMD="python3"
    ok "Python installed"
fi

# ── 2. Git ───────────────────────────────────────────────────────────────────

step "Checking Git"

if has git; then
    skip "Git ($(git --version))"
else
    echo "  Installing Git..."
    case "$PKG_MGR" in
        brew)   brew install git ;;
        apt)    sudo apt-get install -y git ;;
        dnf)    sudo dnf install -y git ;;
        pacman) sudo pacman -Sy --noconfirm git ;;
        *)      fail "Please install Git manually"; exit 1 ;;
    esac
    ok "Git installed"
fi

# ── 3. Node.js ───────────────────────────────────────────────────────────────

step "Checking Node.js 22+"

NODE_OK=false
if has node; then
    NODE_VER="$(node --version | tr -d 'v')"
    NODE_MAJOR="${NODE_VER%%.*}"
    if [[ "$NODE_MAJOR" -ge 22 ]]; then NODE_OK=true; fi
fi

if $NODE_OK; then
    skip "Node.js (v$NODE_VER)"
else
    echo "  Installing Node.js 22 LTS..."
    case "$PKG_MGR" in
        brew)   brew install node@22 && brew link --overwrite node@22 ;;
        apt)
            # NodeSource PPA for up-to-date Node
            if ! has curl; then sudo apt-get install -y curl; fi
            curl -fsSL https://deb.nodesource.com/setup_22.x | sudo -E bash -
            sudo apt-get install -y nodejs
            ;;
        dnf)
            curl -fsSL https://rpm.nodesource.com/setup_22.x | sudo bash -
            sudo dnf install -y nodejs
            ;;
        pacman) sudo pacman -Sy --noconfirm nodejs npm ;;
        *)      fail "Please install Node.js 22+ from https://nodejs.org/"; exit 1 ;;
    esac
    ok "Node.js installed"
fi

# ── 4. Rust ──────────────────────────────────────────────────────────────────

step "Checking Rust (rustc 1.80+)"

RUST_OK=false
if has rustc; then
    RUST_VER="$(rustc --version | grep -oP '\d+\.\d+\.\d+' | head -1)"
    RUST_MAJOR="${RUST_VER%%.*}"
    RUST_REST="${RUST_VER#*.}"
    RUST_MINOR="${RUST_REST%%.*}"
    if [[ "$RUST_MAJOR" -ge 1 && "$RUST_MINOR" -ge 80 ]]; then RUST_OK=true; fi
fi

if $RUST_OK; then
    skip "Rust ($RUST_VER)"
else
    echo "  Installing Rust via rustup..."
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable
    source "$HOME/.cargo/env"
    ok "Rust installed"
fi

# ── 5. Platform-specific system libraries ────────────────────────────────────

step "Checking platform system libraries"

if [[ "$OS" == "Darwin" ]]; then
    # macOS: Xcode CLT provides everything needed
    if xcode-select -p &>/dev/null; then
        skip "Xcode Command Line Tools"
    else
        echo "  Installing Xcode Command Line Tools..."
        xcode-select --install 2>/dev/null || true
        warn "A dialog may have appeared. Install CLT, then re-run this script."
    fi

elif [[ "$OS" == "Linux" ]]; then
    echo "  Installing system libraries for Tauri..."
    case "$PKG_MGR" in
        apt)
            sudo apt-get update
            sudo apt-get install -y \
                libwebkit2gtk-4.1-dev \
                libgtk-3-dev \
                libayatana-appindicator3-dev \
                librsvg2-dev \
                libssl-dev \
                libsecret-1-dev \
                build-essential \
                cmake \
                pkg-config
            ;;
        dnf)
            sudo dnf install -y \
                webkit2gtk4.1-devel \
                gtk3-devel \
                libappindicator-gtk3-devel \
                librsvg2-devel \
                openssl-devel \
                libsecret-devel \
                gcc gcc-c++ \
                cmake \
                pkg-config
            ;;
        pacman)
            sudo pacman -Sy --noconfirm \
                webkit2gtk-4.1 \
                gtk3 \
                libappindicator-gtk3 \
                librsvg \
                openssl \
                libsecret \
                base-devel \
                cmake \
                pkgconf
            ;;
        *)
            warn "Cannot auto-install system libraries. See Tauri docs for your distro."
            ;;
    esac
    ok "System libraries installed"
fi

# ── 6. Generate macOS icon.icns (if on macOS) ───────────────────────────────

step "Checking application icons"

ICNS_PATH="$PROJECT_ROOT/src-tauri/icons/icon.icns"
PNG_SRC="$PROJECT_ROOT/src-tauri/icons/icon.png"

if [[ -f "$ICNS_PATH" ]]; then
    skip "icon.icns already exists"
elif [[ "$OS" == "Darwin" && -f "$PNG_SRC" ]]; then
    echo "  Generating icon.icns from icon.png..."
    ICONSET_DIR="$(mktemp -d)/MailAgent.iconset"
    mkdir -p "$ICONSET_DIR"

    # Generate all required sizes using sips (built into macOS)
    for size in 16 32 64 128 256 512; do
        sips -z $size $size "$PNG_SRC" --out "$ICONSET_DIR/icon_${size}x${size}.png" >/dev/null 2>&1
    done
    for size in 32 64 256 512 1024; do
        half=$((size / 2))
        sips -z $size $size "$PNG_SRC" --out "$ICONSET_DIR/icon_${half}x${half}@2x.png" >/dev/null 2>&1
    done

    iconutil -c icns "$ICONSET_DIR" -o "$ICNS_PATH"
    rm -rf "$(dirname "$ICONSET_DIR")"
    ok "icon.icns generated"
else
    warn "icon.icns missing and cannot be generated on $OS."
    warn "Build on macOS first, or provide icon.icns manually."
fi

# ── 7. Python packages ──────────────────────────────────────────────────────

step "Installing Python packages (fpdf2, markdown)"

"$PYTHON_CMD" -m pip install --quiet --upgrade pip 2>/dev/null || true
"$PYTHON_CMD" -m pip install --quiet fpdf2 markdown
ok "Python packages installed"

# ── 8. npm dependencies ─────────────────────────────────────────────────────

step "Installing npm dependencies"

if [[ -d "$PROJECT_ROOT/node_modules" ]]; then
    skip "node_modules already exists (run 'npm ci' manually to refresh)"
else
    npm ci 2>&1 | tail -1
    ok "npm dependencies installed"
fi

# ── 9. Health check ─────────────────────────────────────────────────────────

step "Running health check"

ALL_OK=true

check_tool() {
    local name="$1"
    local cmd="$2"
    if result=$(eval "$cmd" 2>&1); then
        printf "  \033[32m%s:\033[0m %s\n" "$name" "$result"
    else
        printf "  \033[31m%s:\033[0m NOT FOUND\n" "$name"
        ALL_OK=false
    fi
}

check_tool "Python"  "$PYTHON_CMD --version"
check_tool "Git"     "git --version"
check_tool "Node.js" "node --version"
check_tool "npm"     "npm --version"
check_tool "Rust"    "rustc --version"
check_tool "Cargo"   "cargo --version"

echo ""
echo "============================================="
if $ALL_OK; then
    printf "  \033[32mSetup complete!\033[0m\n"
    echo ""
    echo "  Next steps:"
    echo "    1. Run email sync:    $PYTHON_CMD scripts/sync_gmail.py"
    echo "    2. Build desktop app: npm run build"
    echo "    3. Run desktop dev:   npm run dev"
else
    printf "  \033[33mSetup completed with warnings.\033[0m\n"
    echo "  Some tools may need manual installation."
    echo "  Close and reopen your terminal, then re-run this script."
fi
echo "============================================="
echo ""
