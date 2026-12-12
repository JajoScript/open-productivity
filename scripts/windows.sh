#!/usr/bin/env bash
# Ejecuta cargo de Windows desde WSL sobre este repositorio.
#
# Uso: scripts/windows.sh <subcomando de cargo> [argumentos]
#   scripts/windows.sh run
#   scripts/windows.sh test --locked
#   scripts/windows.sh build --release
#
# El canal de Rust sale de rust-toolchain.toml. El destino de compilación queda en la
# carpeta local de Windows, fuera de OneDrive y de la carpeta de WSL.
set -euo pipefail

usage() {
    echo "Uso: scripts/windows.sh <subcomando de cargo> [argumentos]" >&2
    echo "Ejemplos: scripts/windows.sh run | test --locked | build --release" >&2
}

fail() {
    echo "error: $*" >&2
    exit 1
}

case "${1:-}" in
    "")
        usage
        exit 2
        ;;
    -h | --help)
        usage
        exit 0
        ;;
esac

if [[ -z "${WSL_DISTRO_NAME:-}" ]] && ! grep -qi microsoft /proc/sys/kernel/osrelease 2>/dev/null; then
    fail "este script solo funciona desde WSL. En Windows, usa cargo directamente."
fi

command -v cmd.exe >/dev/null 2>&1 \
    || fail "no se encuentra cmd.exe. Revisa que WSL tenga activada la interoperabilidad con Windows."

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

CHANNEL=$(sed -n 's/^channel *= *"\(.*\)" *$/\1/p' "$ROOT/rust-toolchain.toml")
[[ -n "$CHANNEL" ]] || fail "no se pudo leer el canal de rust-toolchain.toml."

# La carpeta de perfil de Windows se pide desde una carpeta de Windows, para que cmd.exe
# no intente usar una ruta de WSL como directorio actual.
WIN_PROFILE=$(cd /mnt/c && cmd.exe /c "echo %USERPROFILE%" 2>/dev/null | tr -d '\r' | tail -n 1)
[[ -n "$WIN_PROFILE" ]] || fail "no se pudo obtener la carpeta de perfil de Windows."
WIN_PROFILE_WSL=$(wslpath -u "$WIN_PROFILE")

CARGO="$WIN_PROFILE_WSL/.cargo/bin/cargo.exe"
[[ -x "$CARGO" ]] \
    || fail "no se encuentra cargo.exe en la carpeta .cargo/bin del perfil de Windows. Instala Rust para Windows con rustup."

# Destino de compilación en Windows. WSLENV pasa la variable al proceso de Windows
# conservando las que ya estuvieran definidas.
export CARGO_TARGET_DIR="${WIN_PROFILE}\\AppData\\Local\\open-productivity-target"
WSLENV_NEW="CARGO_TARGET_DIR"
if [[ -n "${OPEN_PRODUCTIVITY_HOME:-}" ]]; then
    # El sufijo /p convierte la ruta de WSL a la de Windows.
    WSLENV_NEW+=":OPEN_PRODUCTIVITY_HOME/p"
fi
export WSLENV="${WSLENV_NEW}${WSLENV:+:$WSLENV}"

MANIFEST=$(wslpath -w "$ROOT/Cargo.toml")

SUBCOMMAND=$1
shift

cd "$WIN_PROFILE_WSL"
exec "$CARGO" "+$CHANNEL" "$SUBCOMMAND" --manifest-path "$MANIFEST" "$@"
