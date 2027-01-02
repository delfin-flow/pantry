#!/bin/sh
# pantry — install, upgrade and uninstall the pantry binary.
#
#   curl -fsSL https://raw.githubusercontent.com/delfin-flow/pantry/main/install.sh | sh
#   curl -fsSL .../install.sh | sh -s -- --version v0.4.0
#   curl -fsSL .../install.sh | sh -s -- --uninstall
#
# Installs to ${PANTRY_BIN_DIR:-$HOME/.local/bin}/pantry, checks the release sha256
# before installing, and adds guarded PATH blocks to the login shell's rc file (~/.profile
# for bash/sh, ~/.zshrc for zsh; PANTRY_PROFILE_FILE overrides) for its bin dir and for
# ~/.local/share/soar/bin (the Soar package bin dir). It also tells you when `soar` — the
# dependency pantry delegates release-asset packages to — is not on PATH.
# --uninstall removes the binary and pantry's own PATH block from every rc file it may
# have been written to; the soar block and ~/.local/share/soar stay (soar is a separate tool).
#
# Lifecycle rules: runs serialize on a state lock (flock), the install dir is resolved
# with `readlink -f` (symlinked dirs are one dir), and every state transition is appended
# to an audit log in $XDG_STATE_HOME/pantry/install.log.
#
# Needs: curl, sha256sum, readlink, flock. Installs without root; set PANTRY_BIN_DIR for
# another dir.
set -eu

REPO="delfin-flow/pantry"
BIN_DIR="${PANTRY_BIN_DIR:-$HOME/.local/bin}"
STATE_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/pantry"
LOCK_FILE="$STATE_DIR/install.lock"
LOG_FILE="$STATE_DIR/install.log"

usage() {
    cat <<'EOF'
usage: install.sh [--version <vX.Y.Z>] [--uninstall] [--with-soar] [--help]

  --version <vX.Y.Z>  install that release instead of the latest
  --uninstall         remove the pantry binary and its PATH block
  --with-soar         print the soar install instructions (pantry never pipes a
                      remote installer; soar is verified from its own release)
  --help              show this text

PATH blocks are written to the login shell's rc file: ~/.profile for bash/sh,
~/.zshrc (at the end, so it outranks earlier PATH prepends) for zsh.

environment:
  PANTRY_BIN_DIR      install directory (default: $HOME/.local/bin)
  PANTRY_PROFILE_FILE rc file to write the PATH blocks to (default: shell-derived)
EOF
}

original_args="$*"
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

# --- lifecycle: state lock + audit log -------------------------------------------------
mkdir -p "$STATE_DIR"
if ! command -v flock >/dev/null 2>&1; then
    echo "error: flock is required (util-linux) to serialize installer runs" >&2
    exit 1
fi
exec 9>"$LOCK_FILE"
if ! flock -n 9; then
    echo "error: another pantry install/uninstall is running (lock: $LOCK_FILE)" >&2
    exit 1
fi

log() {
    printf '%s %s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ 2>/dev/null || echo unknown-time)" "$*" >> "$LOG_FILE" 2>/dev/null || true
}
log "start: args=[$original_args] uninstall=$uninstall with_soar=$with_soar bin_dir=$BIN_DIR"

# Login shell name (basename), from the passwd entry, falling back to $SHELL, then sh.
login_shell=""
if command -v getent >/dev/null 2>&1; then
    login_shell=$(getent passwd "$(id -un)" 2>/dev/null | cut -d: -f7 || true)
fi
if [ -z "$login_shell" ]; then
    login_shell="${SHELL:-/bin/sh}"
fi
shell_name="${login_shell##*/}"
[ -n "$shell_name" ] || shell_name=sh

# Target rc file: zsh does not read ~/.profile, and interactive zsh sources ~/.zshrc last
# (so appending there outranks any earlier PATH prepend). bash/sh keep ~/.profile.
if [ -n "${PANTRY_PROFILE_FILE:-}" ]; then
    profile="$PANTRY_PROFILE_FILE"
elif [ "$shell_name" = "zsh" ]; then
    profile="$HOME/.zshrc"
else
    profile="$HOME/.profile"
fi

# Canonical install directory: symlinked paths resolve to one directory (readlink -f),
# so PATH blocks and duplicate detection compare canonical paths.
mkdir -p "$BIN_DIR"
BIN_DIR_CANONICAL="$(readlink -f "$BIN_DIR" 2>/dev/null || printf '%s' "$BIN_DIR")"

# One guarded, marked block per directory: a POSIX sh `case` that prepends the dir to PATH
# only when it is not there yet. The marker line is what `--uninstall` greps for.
ensure_block() {
    marker="$1"
    dir_expr="$2"
    if [ -f "$profile" ] && grep -qF "$marker" "$profile"; then
        echo "setup: $profile already puts $dir_expr on PATH"
        log "path-block present: $profile ($dir_expr)"
        return 0
    fi
    if [ -f "$profile" ] && [ -s "$profile" ]; then
        printf '\n' >> "$profile"
    fi
    {
        printf '%s\n' "$marker"
        printf 'case ":$PATH:" in\n'
        printf '  ":%s:"*) ;;\n' "$dir_expr"
        printf '  *) PATH="%s:$PATH" ;;\n' "$dir_expr"
        printf 'esac\n'
    } >> "$profile"
    echo "setup: appended $dir_expr to PATH in $profile"
    log "path-block added: $profile ($dir_expr)"
}

if [ "$uninstall" = 1 ]; then
    bin="$BIN_DIR_CANONICAL/pantry"
    if [ -e "$bin" ]; then
        rm -f "$bin"
        echo "removed $bin"
        log "uninstalled binary: $bin"
    else
        echo "no binary at $bin"
        log "uninstall: no binary at $bin"
    fi
    removed_block=0
    for rc in "$HOME/.profile" "$HOME/.bashrc" "$HOME/.zshrc" \
              "$HOME/.zprofile" "$HOME/.zshenv" ${PANTRY_PROFILE_FILE:+"$PANTRY_PROFILE_FILE"}; do
        [ -f "$rc" ] || continue
        if grep -q '^# pantry binary directory (pantry setup)$' "$rc"; then
            sed -i '/^# pantry binary directory (pantry setup)$/,/^esac$/d' "$rc"
            echo "removed the pantry PATH block from $rc"
            log "path-block removed: $rc"
            removed_block=1
        fi
    done
    [ "$removed_block" = 1 ] || echo "no pantry PATH block found"
    echo "note: the soar package bin block and ~/.local/share/soar stay"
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
            log "failed: could not determine the latest release (got '$version')"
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

if command -v install >/dev/null 2>&1; then
    install -m 0755 "$tmp/$asset" "$BIN_DIR_CANONICAL/pantry"
else
    cp "$tmp/$asset" "$BIN_DIR_CANONICAL/pantry"
    chmod 0755 "$BIN_DIR_CANONICAL/pantry"
fi
echo "installed $BIN_DIR_CANONICAL/pantry ($version)"
log "installed binary: $BIN_DIR_CANONICAL/pantry ($version)"

add_path_block() {
    ensure_block "$1" "$2"
}

add_path_block "# soar package bin (pantry setup)" '$HOME/.local/share/soar/bin'

case "$BIN_DIR_CANONICAL" in
    "$HOME"/*) bin_expr="\$HOME/${BIN_DIR_CANONICAL#"$HOME"/}" ;;
    *) bin_expr="$BIN_DIR_CANONICAL" ;;
esac
add_path_block "# pantry binary directory (pantry setup)" "$bin_expr"

if command -v soar >/dev/null 2>&1; then
    echo "soar: $(soar --version 2>/dev/null | head -1)"
    log "soar present"
elif [ "$with_soar" = 1 ]; then
    echo "error: --with-soar does not pipe a remote installer — pantry verifies its own" >&2
    echo "       artifacts and will not execute an unverified remote script." >&2
    echo "       install soar yourself from its release (pinned version + checksum):" >&2
    echo "         https://github.com/pkgforge/soar/releases" >&2
    echo "       then re-run this installer." >&2
    log "refused: --with-soar (no remote installer piping)"
    exit 1
else
    echo "note: soar is not on PATH — pantry hands release-asset packages to it"
    echo "      (soar install / soar update); until then that channel is unavailable"
    echo "      install soar from its release (pinned version + checksum):"
    echo "      https://github.com/pkgforge/soar/releases"
fi
case "$shell_name" in
    zsh)  echo "activate now: source $profile (or open a new terminal)" ;;
    bash|sh) echo "activate now: source $profile (or open a new login shell)" ;;
    *)
        echo "activate now: export PATH=\"$BIN_DIR_CANONICAL:\$PATH\" (or open a new login shell)"
        ;;
esac
if [ -z "${PANTRY_PROFILE_FILE:-}" ] && [ "$shell_name" != zsh ] && [ "$shell_name" != bash ] && [ "$shell_name" != sh ]; then
    echo "note: $shell_name may not read $profile — add the PATH blocks to its rc file manually"
fi

echo
log "done: version=$version"
if ! "$BIN_DIR_CANONICAL/pantry" audit; then
    echo "note: the audit failed — run 'pantry audit' later" >&2
    log "audit failed after install"
fi
