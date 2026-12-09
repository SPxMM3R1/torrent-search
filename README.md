# Buscador de Torrents

App de escritorio para Windows 11 que busca torrents en varias fuentes a la vez
y abre el magnet en tu cliente (qBittorrent u otro). Hecha con **Rust + Tauri 2**:
un solo `.exe` de unos 6 MB que usa WebView2 (ya viene en Windows 11).

## Qué hace

- Busca a la vez (en paralelo) en:
  - **Knaben**: metabuscador que junta muchos índices.
  - **apibay**: la API de The Pirate Bay.
  - **Internet Archive**: solo contenido libre o de dominio público.
  - **Prowlarr** (opcional): si lo tienes instalado, pon su URL y API key en Ajustes.
- Tipos: Todo, Vídeo, Series, Música, Libros, Software, Juegos, Anime, Otros.
  Cada tipo se traduce a las categorías propias de cada fuente.
- Une los resultados y quita los duplicados por *info hash* (si el mismo torrent
  sale en dos fuentes, aparece una vez con las dos fuentes y los seeders más altos).
- Filtros al momento: tamaño mínimo y máximo, seeders mínimos y texto en el nombre.
- Tabla ordenable por nombre, tamaño, seeders, leechers, fecha y fuente.
- Botón **Magnet**: construye el magnet con trackers públicos y lo abre con el
  programa que Windows tenga asignado a los enlaces `magnet:`.
- Ajustes (⚙): activar o desactivar cada fuente. Se guardan en tu equipo.

## La forma fácil: descargar el .exe ya compilado

Cada cambio en GitHub compila la app en Windows automáticamente
(pestaña **Actions** › "Compilar para Windows" › la última ejecución ›
*Artifacts* › `buscador-de-torrents-windows`). Dentro hay:

- `torrent-search.exe`: la app suelta, se abre con doble clic.
- `bundle/nsis/...setup.exe`: instalador con acceso directo en el menú Inicio.

Así no necesitas instalar Rust ni Visual Studio.

## Compilarla tú mismo en Windows

### 1. Requisitos (una sola vez)

Abre **PowerShell** y ejecuta:

```powershell
# Compilador C++ de Microsoft (unos 3-5 GB)
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"

# Rust
winget install --id Rustlang.Rustup -e
```

Cierra PowerShell, ábrelo de nuevo y comprueba:

```powershell
cargo --version
node --version   # ya tienes Node 24
```

WebView2 ya viene con Windows 11.

### 2. Descargar el código

```powershell
git clone https://github.com/SPxMM3R1/torrent-search.git
cd torrent-search
npm install
```

### 3. Probar en modo desarrollo

```powershell
npm run tauri dev
```

La primera vez tarda varios minutos (compila todas las dependencias); después es rápido.

### 4. Generar el .exe

```powershell
npm run tauri build
```

Resultado:

- `src-tauri\target\release\torrent-search.exe`
- `src-tauri\target\release\bundle\nsis\Buscador de Torrents_0.1.0_x64-setup.exe` (instalador)
- `src-tauri\target\release\bundle\msi\...msi`

## Si el botón Magnet no hace nada

Windows tiene que saber qué programa abre los enlaces `magnet:`. En qBittorrent:
*Herramientas › Opciones › Comportamiento › "Asociar qBittorrent a los enlaces magnet"*.

## Estructura

```
src/                  Interfaz (HTML, CSS, JS sin frameworks)
src-tauri/src/
  lib.rs              Comandos buscar / abrir_enlace, unión y deduplicado
  model.rs            Tipos compartidos y categorías
  magnet.rs           Hashes y construcción de magnets
  sources/            Una fuente por archivo (knaben, apibay, archive, prowlarr)
```

Tests del núcleo: `cargo test --manifest-path src-tauri/Cargo.toml`

## Aviso

El buscador en sí es legal; lo que descargues depende de los derechos de cada
contenido. Internet Archive solo tiene material libre o de dominio público.
