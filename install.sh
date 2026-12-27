#!/bin/sh
# pantry — install, upgrade and uninstall the pantry binary.
#
#   curl -fsSL https://raw.githubusercontent.com/delfin-flow/pantry/main/install.sh | sh
#   curl -fsSL .../install.sh | sh -s -- --version v0.4.0
#   curl -fsSL .../install.sh | sh -s -- --uninstall
#
# Installs to ${PANTRY_BIN_DIR:-$HOME/.local/bin}/pantry, checks the release sha256
# before installing, and adds guarded PATH blocks to ~/.profile for its bin dir and for
# ~/.local/share/soar/bin (the Soar package bin dir). It also tells you when `soar` — the
# dependency pantry delegates release-asset packages to — is not on PATH (or installs it
# with --with-soar).
# --uninstall removes the binary and pantry's own PATH block; the soar block and
# ~/.local/share/soar stay (soar is a separate tool).
#
# Needs: curl, sha256sum. Installs without root; set PANTRY_BIN_DIR for another dir.
set -eu

REPO="delfin-flow/pantry"
BIN_DIR="${PANTRY_BIN_DIR:-$HOME/.local/bin}"

usage() {
    cat <<'EOF'
usage: install.sh [--version <vX.Y.Z>] [--uninstall] [--with-soar] [--help]

  --version <vX.Y.Z>  install that release instead of the latest
  --uninstall         remove the pantry binary and its PATH block
  --with-soar         also install soar (pantry's release-asset dependency) if missing
  --help              show this text

environment:
  PANTRY_BIN_DIR      install directory (default: $HOME/.local/bin)
EOF
}

version=""
uninstall=0
with_soar=0
while [ $# -gt 0 ]; do
    case "$1" in
        --version)
            shift
            [ $# -gt 0 ] || { echo "error: --version needs a value" >&2; exit 2; }
            version="$1"
            ;;
        --version=*)
            version="${1#--version=}"
            ;;
        --uninstall)
            uninstall=1
            ;;
        --with-soar)
            with_soar=1
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "error: unknown argument '$1'" >&2
            usage >&2
            exit 2
            ;;
    esac
    shift
done

profile="$HOME/.profile"

# One guarded, marked block per directory: a POSIX sh `case` that prepends the dir to PATH
# only when it is not there yet. The marker line is what `--uninstall` greps for.
ensure_block() {
    marker="$1"
    dir_expr="$2"
    if [ -f "$profile" ] && grep -qF "$marker" "$profile"; then
        echo "setup: $profile already puts $dir_expr on PATH"
        return 0
    fi
    if [ -f "$profile" ] && [ -s "$profile" ]; then
        printf '\n' >> "$profile"
    fi
    {
        printf '%s\n' "$marker"
        printf 'case ":$PATH:" in\n'
        printf '  *":%s:"*) ;;\n' "$dir_expr"
        printf '  *) PATH="%s:$PATH" ;;\n' "$dir_expr"
        printf 'esac\n'
    } >> "$profile"
    echo "setup: appended $dir_expr to PATH in $profile"
}

# Adds a block for `dir` (checked against the current PATH) printing `expr`.
add_path_block() {
    marker="$1"
    dir="$2"
    expr="$3"
    case ":$PATH:" in
        *":$dir:"*)
            echo "setup: $dir is already on PATH"
            return 0
            ;;
    esac
    ensure_block "$marker" "$expr"
}

if [ "$uninstall" = 1 ]; then
    bin="$BIN_DIR/pantry"
    if [ -e "$bin" ]; then
        rm -f "$bin"
        echo "removed $bin"
    else
        echo "no binary at $bin"
    fi
    if [ -f "$profile" ] && grep -q '^# pantry binary directory (pantry setup)$' "$profile"; then
        sed -i '/^# pantry binary directory (pantry setup)$/,/^esac$/d' "$profile"
        echo "removed the pantry PATH block from $profile"
    fi
    echo "note: the soar package bin block in $profile and ~/.local/share/soar stay"
    exit 0
fi

need() {
    command -v "$1" >/dev/null 2>&1 || {
        echo "error: $1 is required" >&2
        exit 1
    }
}
need curl
need sha256sum
need uname

case "$(uname -m)" in
    x86_64|amd64) arch=x86_64 ;;
    aarch64|arm64) arch=aarch64 ;;
    *)
        echo "error: unsupported architecture $(uname -m)" >&2
        exit 1
        ;;
esac

if [ -z "$version" ]; then
    version=$(curl -fsSL --connect-timeout 10 -o /dev/null -w '%{url_effective}' \
        "https://github.com/$REPO/releases/latest" | sed 's|.*/tag/||')
    case "$version" in
        v[0-9]*) ;;
        *)
            echo "error: could not determine the latest release (got '$version')" >&2
            exit 1
            ;;
    esac
fi

asset="pantry-$arch-linux"
base="https://github.com/$REPO/releases/download/$version"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM

echo "downloading $base/$asset"
curl -fsSL --connect-timeout 10 --max-time 300 -o "$tmp/$asset" "$base/$asset"
curl -fsSL --connect-timeout 10 --max-time 60 -o "$tmp/$asset.sha256" "$base/$asset.sha256"
(cd "$tmp" && sha256sum -c "$asset.sha256")

mkdir -p "$BIN_DIR"
if command -v install >/dev/null 2>&1; then
    install -m 0755 "$tmp/$asset" "$BIN_DIR/pantry"
else
    cp "$tmp/$asset" "$BIN_DIR/pantry"
    chmod 0755 "$BIN_DIR/pantry"
fi
echo "installed $BIN_DIR/pantry ($version)"

soar_bin="$HOME/.local/share/soar/bin"
add_path_block "# soar package bin (pantry setup)" "$soar_bin" '$HOME/.local/share/soar/bin'

case "$BIN_DIR" in
    "$HOME"/*) bin_expr="\$HOME/${BIN_DIR#"$HOME"/}" ;;
    *) bin_expr="$BIN_DIR" ;;
esac
add_path_block "# pantry binary directory (pantry setup)" "$BIN_DIR" "$bin_expr"

if command -v soar >/dev/null 2>&1; then
    echo "soar: $(soar --version 2>/dev/null | head -1)"
elif [ "$with_soar" = 1 ]; then
    echo "soar is not on PATH — installing it from its own installer"
    curl -fsSL https://raw.githubusercontent.com/pkgforge/soar/main/install.sh | sh
else
    echo "note: soar is not on PATH — pantry hands release-asset packages to it"
    echo "      (soar install / soar update); until then that channel is unavailable"
    echo "      install soar: curl -fsSL https://raw.githubusercontent.com/pkgforge/soar/main/install.sh | sh"
    echo "      or re-run this script with --with-soar"
fi
echo "activate now: export PATH=\"$BIN_DIR:\$PATH\" (or open a new login shell)"

echo
if ! "$BIN_DIR/pantry" audit; then
    echo "note: the audit failed — run 'pantry audit' later" >&2
fi
