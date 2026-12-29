#!/usr/bin/env bash
# Arma el paquete descargable de un ejecutable ya compilado.
#
# Uso: scripts/package.sh <windows|linux> <ruta del ejecutable> <carpeta de salida>
#   scripts/package.sh linux target/release/open-productivity dist
#   scripts/package.sh windows target/release/open-productivity.exe dist
#
# Genera en la carpeta de salida:
#   open-productivity-<versión>-windows-x64.zip
#   open-productivity-<versión>-linux-x64.tar.gz
# La versión sale de Cargo.toml. Lo usan el flujo release.yml y una persona.
set -euo pipefail

fail() {
    echo "error: $*" >&2
    exit 1
}

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" || $# -ne 3 ]]; then
    echo "Uso: scripts/package.sh <windows|linux> <ruta del ejecutable> <carpeta de salida>" >&2
    [[ $# -eq 3 ]] && exit 0
    exit 2
fi

PLATFORM=$1
EXE=$2
OUT=$3

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

VERSION=$(sed -n '/^\[workspace\.package\]/,/^\[/{s/^version *= *"\([^"]*\)".*/\1/p}' "$ROOT/Cargo.toml")
[[ -n "$VERSION" ]] || fail "no se pudo leer la versión de Cargo.toml."

case "$PLATFORM" in
    windows) NAME="open-productivity-$VERSION-windows-x64"; EXE_NAME="open-productivity.exe" ;;
    linux) NAME="open-productivity-$VERSION-linux-x64"; EXE_NAME="open-productivity" ;;
    *) fail "plataforma desconocida: $PLATFORM (usa windows o linux)." ;;
esac

[[ -f "$EXE" ]] || fail "no existe el ejecutable: $EXE"

STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
DIR="$STAGE/$NAME"
mkdir "$DIR"

cp "$EXE" "$DIR/$EXE_NAME"
cp "$ROOT/LICENSE" "$DIR/LICENSE"
cp "$ROOT/crates/app/assets/fonts/OFL.txt" "$DIR/LICENSE-fuentes-OFL.txt"

if [[ "$PLATFORM" == "windows" ]]; then
    cat >"$DIR/LEEME.txt" <<TXT
Open Productivity $VERSION para Windows

Uso: descomprime la carpeta donde quieras y abre open-productivity.exe.
No necesita instalación. Funciona en Windows 10 (versión 1903) o posterior.

Windows puede mostrar "Windows protegió su PC" porque el ejecutable no está firmado.
Pulsa "Más información" y luego "Ejecutar de todas formas".

Los datos quedan en %LOCALAPPDATA%\\open-productivity. Para borrarlos, borra esa carpeta.

Licencia: LICENSE (GPL-3.0-or-later).
Fuentes incluidas: LICENSE-fuentes-OFL.txt (SIL Open Font License 1.1).
TXT
    # El texto lleva saltos de línea de Windows para que el Bloc de notas lo muestre bien.
    sed -i 's/$/\r/' "$DIR/LEEME.txt"
else
    cat >"$DIR/LEEME.txt" <<TXT
Open Productivity $VERSION para Linux (x86-64)

Uso: descomprime, entra en la carpeta y ejecuta ./open-productivity
No necesita instalación.

Necesita glibc 2.35 o más nueva (Ubuntu 22.04, Debian 12, Fedora 36 o posteriores).
Al arrancar pide libxcb, libxkbcommon y libxkbcommon-x11. Según tu escritorio carga
después libwayland-client y libwayland-egl (Wayland), libvulkan y libEGL (gráficos).
En Ubuntu y Debian:
  sudo apt install libxcb1 libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libwayland-egl1 libvulkan1 libegl1
Para elegir carpetas usa xdg-desktop-portal; sin él, la aplicación pide escribir la ruta.

Los datos quedan en ~/.local/share/open-productivity y las preferencias en
~/.config/open-productivity (o donde indiquen XDG_DATA_HOME y XDG_CONFIG_HOME).

Licencia: LICENSE (GPL-3.0-or-later).
Fuentes incluidas: LICENSE-fuentes-OFL.txt (SIL Open Font License 1.1).
TXT
fi

mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)

if [[ "$PLATFORM" == "linux" ]]; then
    chmod 755 "$DIR/$EXE_NAME"
    chmod 644 "$DIR/LICENSE" "$DIR/LICENSE-fuentes-OFL.txt" "$DIR/LEEME.txt"
    chmod 755 "$DIR"
    ARCHIVE="$OUT/$NAME.tar.gz"
    rm -f "$ARCHIVE"
    # Sin dueño ni fecha de este equipo, para que el paquete no dependa de quién lo arma.
    tar --owner=0 --group=0 --numeric-owner --sort=name -C "$STAGE" -cf - "$NAME" | gzip -n -9 >"$ARCHIVE"
else
    ARCHIVE="$OUT/$NAME.zip"
    rm -f "$ARCHIVE"
    PY=$(command -v python3 || command -v python || true)
    [[ -n "$PY" ]] || fail "se necesita python3 para armar el .zip."
    "$PY" - "$STAGE" "$NAME" "$ARCHIVE" <<'PY'
import os, sys, zipfile
stage, name, archive = sys.argv[1:4]
with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    for entry in sorted(os.listdir(os.path.join(stage, name))):
        z.write(os.path.join(stage, name, entry), f"{name}/{entry}")
PY
fi

echo "$ARCHIVE"
