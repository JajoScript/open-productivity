# Open Productivity

Aplicación de escritorio de productividad. Es local: funciona sin cuenta ni nube obligatoria, y está pensada para Linux y Windows.

## Estado

En desarrollo. La versión 0.1 permite crear un workspace (una carpeta elegida por ti), abrirlo y recordarlo para la siguiente vez, y elegir idioma, tema y primer día de la semana. Todavía no tiene módulos de productividad.

## Requisitos

**Linux**

- [rustup](https://rustup.rs). La versión de Rust se toma de `rust-toolchain.toml`, así que rustup la descarga sola.
- Bibliotecas de desarrollo:
  - Ubuntu: `sudo apt install build-essential pkg-config libfontconfig-dev libwayland-dev libxkbcommon-dev libxcb1-dev libxkbcommon-x11-dev libvulkan1`
  - Fedora: `sudo dnf install gcc pkgconf-pkg-config fontconfig-devel wayland-devel libxkbcommon-devel libxcb-devel libxkbcommon-x11-devel vulkan-loader mesa-vulkan-drivers`

**Windows**

- [rustup](https://rustup.rs) para Windows.
- Visual Studio 2022 o Build Tools, con la carga de trabajo "Desarrollo para el escritorio con C++" y el SDK de Windows.

## Ejecutar

```sh
cargo run -p open-productivity-app
```

En Windows, desde PowerShell o el símbolo del sistema, el mismo comando.

## Probar sin tocar datos reales

La variable `OPEN_PRODUCTIVITY_HOME` cambia las carpetas de datos y de configuración por una carpeta que elijas. Así puedes probar sin usar tus datos reales.

```sh
# Linux
OPEN_PRODUCTIVITY_HOME="$(mktemp -d)" cargo run -p open-productivity-app
```

```powershell
# Windows (PowerShell)
$env:OPEN_PRODUCTIVITY_HOME = "$env:TEMP\open-productivity-prueba"
cargo run -p open-productivity-app
```

## Comprobaciones

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

El repositorio tiene un flujo de CI en GitHub Actions (`.github/workflows/ci.yml`) que ejecuta estas comprobaciones en Ubuntu y en Windows.

## Workspace

Un workspace es una carpeta con:

- `workspace.json`: identificador, nombre y versión del formato.
- `notes/` y `attachments/`: carpetas para el contenido.
- `data/`: reservada para los datos. Todavía está vacía.

La base de datos activa **no** está en el workspace. Queda en la carpeta de datos local de la aplicación:

- Linux: `~/.local/share/open-productivity/workspaces/<id>/open-productivity.db`
- Windows: `%LOCALAPPDATA%\open-productivity\workspaces\<id>\open-productivity.db`

Las preferencias de cada equipo (`preferences.json`) están en la carpeta de configuración local: `~/.config/open-productivity/` en Linux y `%LOCALAPPDATA%\open-productivity\` en Windows.

> Aviso: como `data/` todavía está vacía y la base activa no está en el workspace, copiar la carpeta del workspace aún no respalda tu configuración ni tus datos.

## Selector de carpetas en Linux

El selector usa `xdg-desktop-portal`. Si no está disponible, como ocurre en WSL, la aplicación muestra un campo para escribir la ruta.

## Compilar para Windows desde WSL

`scripts/windows.sh` ejecuta el `cargo.exe` de Windows sobre este mismo repositorio, para probar en Windows sin cambiar de sistema:

```sh
scripts/windows.sh run
scripts/windows.sh test --locked
scripts/windows.sh build --release
```

Todo lo que va después del subcomando se pasa a cargo. El script necesita WSL con la interoperabilidad activada, y `cargo.exe` instalado con rustup en el perfil de Windows. Los archivos de compilación se guardan en `%USERPROFILE%\AppData\Local\open-productivity-target`.

## Estructura

- `crates/core`: reglas y datos (workspaces, preferencias, base de datos). No depende de la interfaz y tiene sus pruebas.
- `crates/app`: aplicación con su interfaz.
- `docs/slices`: plan de versiones y de cortes verticales.
- `scripts/`: utilidades de desarrollo.
- `.github/workflows/`: integración continua.

## Licencia

GPL-3.0-or-later. Consulta [LICENSE](LICENSE).
