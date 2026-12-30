# Open Productivity

Aplicación de escritorio de productividad. Es local: funciona sin cuenta ni nube obligatoria, y está pensada para Linux y Windows.

## Estado

Versión 0.2.0. Incluye:

- **Workspaces:** una carpeta elegida por ti, que puedes llevar a otro equipo.
- **Tareas:** grupos y subgrupos, fecha y hora, repetición, subtareas, marcas de urgente e importante, y avance (Por hacer, En curso, Hecho).
- **Listas:** Hoy, Entrada, Programadas, Todas y una por grupo.
- **Vistas:** cada lista se puede ver como lista, Eisenhower, Semana (salvo Hoy) o Kanban, y recuerda la que elegiste.
- **Creación rápida:** una tarea con su fecha y grupo escrita en una línea.
- **Búsqueda:** por título, nota o subtarea, sin distinguir mayúsculas ni acentos.
- **Paleta de comandos:** encuentra y ejecuta las acciones de la aplicación.
- **Deshacer**, resumen de pendientes y atrasadas en Inicio, y exportación de las tareas a JSON.
- **Ajustes:** idioma (español e inglés), tema, movimiento y primer día de la semana.

Los demás módulos de productividad se irán sumando.

## Descargar y usar

Los ejecutables salen de la página de [publicaciones](https://github.com/JajoScript/open-productivity/releases) del repositorio. No necesitan instalación ni compilar. Cada publicación trae `SHA256SUMS.txt` para comprobar la descarga (`sha256sum --check SHA256SUMS.txt` en Linux, `Get-FileHash` en PowerShell).

**Windows 10 (versión 1903) o posterior, de 64 bits**

1. Descarga `open-productivity-<versión>-windows-x64.zip` y descomprímelo donde quieras.
2. Abre `open-productivity.exe`.

El ejecutable no está firmado, así que Windows SmartScreen puede mostrar "Windows protegió su PC". Pulsa "Más información" y luego "Ejecutar de todas formas". Si el aviso aparece al descomprimir, en las propiedades del `.zip` marca "Desbloquear" antes de extraerlo.

**Linux (x86-64)**

```sh
tar -xzf open-productivity-<versión>-linux-x64.tar.gz
cd open-productivity-<versión>-linux-x64
./open-productivity
```

Está compilado en Ubuntu 22.04 y pide glibc 2.35 o más nueva (Ubuntu 22.04, Debian 12, Fedora 36 o posteriores). Al arrancar necesita libxcb, libxkbcommon y libxkbcommon-x11; después, según tu escritorio, carga libwayland-client y libwayland-egl (Wayland), libvulkan y libEGL (gráficos, con el controlador de tu tarjeta). Casi todo escritorio ya las trae. Si falta alguna de las tres primeras, el sistema avisa al ejecutarlo; las demás pueden fallar al abrir la ventana. En Ubuntu y Debian:

```sh
sudo apt install libxcb1 libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libwayland-egl1 libvulkan1 libegl1
```

**Dónde quedan los datos**

| | Datos (bases de datos, copias) | Preferencias |
| --- | --- | --- |
| Linux | `~/.local/share/open-productivity` | `~/.config/open-productivity` |
| Windows | `%LOCALAPPDATA%\open-productivity` | `%LOCALAPPDATA%\open-productivity` |

Tu workspace es la carpeta que elegiste al crearlo; ahí no se guarda la base de datos activa de este equipo. Para borrar la aplicación basta con borrar la carpeta descomprimida; para borrar sus datos, las carpetas de la tabla.

**Al actualizar**

Si una versión nueva cambia el formato de la base de datos, antes guarda una copia de la anterior en `backups/`, junto a la base activa, con un nombre como `<fecha>-upgrade-v7.db`. Si no puede guardarla, no cambia la base y avisa. Una versión anterior de la aplicación no abre una base ya actualizada: para volver atrás, cierra la aplicación y reemplaza `open-productivity.db` por esa copia (borra también `open-productivity.db-wal` y `open-productivity.db-shm`, si existen). Los cambios hechos después de actualizar no están en la copia.

## Atajos

| Atajo | Acción |
| --- | --- |
| Ctrl+Shift+P | Paleta de comandos |
| Ctrl+N | Nueva tarea |
| Ctrl+F | Buscar tareas |
| Ctrl+Z | Deshacer |
| Ctrl+1 a Ctrl+4 | Hoy, Entrada, Programadas y Todas; en la bienvenida, los workspaces recientes |
| Ctrl+B | Mostrar u ocultar la barra lateral |
| Ctrl+, | Configuración |
| Alt+flechas | Mover la tarea, la subtarea o el grupo enfocado; en Eisenhower, Semana y Kanban, a otra columna o cuadrante |
| Ctrl+Shift+M | Mover la tarea enfocada a otro grupo |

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

Los ejecutables los arma `.github/workflows/release.yml` al crear una etiqueta `v*` (debe coincidir con la versión de `Cargo.toml`) o a mano desde la pestaña Actions, y dejan un borrador de publicación para revisar. `scripts/package.sh` arma un paquete a partir de un ejecutable ya compilado:

```sh
cargo build --locked --release -p open-productivity-app
scripts/package.sh linux target/release/open-productivity dist
```

## Workspace

Un workspace es una carpeta con:

- `workspace.json`: identificador, nombre y versión del formato.
- `notes/` y `attachments/`: carpetas para el contenido.
- `data/`: una copia completa de la base por cada equipo que usa el workspace.

La base de datos activa **no** está en el workspace. Queda en la carpeta de datos local de la aplicación:

- Linux: `~/.local/share/open-productivity/workspaces/<id>/open-productivity.db`
- Windows: `%LOCALAPPDATA%\open-productivity\workspaces\<id>\open-productivity.db`

Las preferencias de cada equipo (`preferences.json`) están en la carpeta de configuración local: `~/.config/open-productivity/` en Linux y `%LOCALAPPDATA%\open-productivity\` en Windows.

En `data/` la aplicación publica una copia completa de la base por cada equipo, unos segundos después de cada cambio y al cerrar. Para seguir en otro equipo, copia la carpeta o déjala en una sincronizada, y ábrela ahí. Si los dos equipos cambiaron algo por separado, la aplicación pregunta qué versión usar y guarda la otra como respaldo, en `backups/`, junto a la base activa.

> Aviso: las copias no están cifradas. Quien tenga acceso a la carpeta puede leerlas.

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

- `crates/core`: reglas y datos. No depende de la interfaz y tiene sus pruebas.
  - `domain/`: las reglas de negocio (tareas, grupos, pasos, fechas, repetición, alta rápida, deshacer), sin SQL ni disco.
  - `storage/`: SQLite. La base de datos, las consultas de tareas, grupos y pasos, y en `sync/` las copias entre equipos (llegada, publicación, respaldo y bloqueo).
  - `workspace/`: la carpeta de trabajo, este equipo, las preferencias y el archivo de tareas exportado.
  - `domain` no usa `storage` ni `workspace`, y `workspace` no usa `storage`; una prueba lo comprueba.
- `crates/app`: aplicación con su interfaz.
  - `app/`: la ventana: `AppView`, acciones y atajos, navegación y trabajo en segundo plano.
  - `state/`: la sesión: apertura, tareas, grupos y avisos.
  - `screens/`: una carpeta o archivo por pantalla (welcome, conflict, home, settings, sidebar, quick_add); `tasks/` tiene las piezas de Tareas.
  - `components/`: piezas reutilizables que no saben de tareas (botón, campo, menú, selector de fecha...).
  - `design/`: tema, escala, fuentes, logo, movimiento y transiciones.
  - `text/`: los textos en los dos idiomas, por área.
- `scripts/`: utilidades de desarrollo.
- `.github/workflows/`: integración continua.

## Licencia

GPL-3.0-or-later. Consulta [LICENSE](LICENSE).
