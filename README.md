# Buscador de Torrents

App de escritorio para Windows 11 que busca torrents en varias fuentes a la vez
y abre el magnet en tu cliente (qBittorrent u otro). Hecha con **Rust + Tauri 2**:
un solo `.exe` de unos 6 MB que usa WebView2 (ya viene en Windows 11).

## Qué hace

- Busca a la vez (en paralelo) en:
  - **Knaben**: metabuscador que junta muchos índices (hasta 900 resultados por búsqueda).
    Incluye resultados de 1337x, LimeTorrents, RuTracker, EZTV, YTS y The Pirate Bay.
  - **1337x** directo: prueba varios espejos a la vez. Si Cloudflare los bloquea,
    los resultados de 1337x siguen llegando por Knaben.
  - **apibay**: la API de The Pirate Bay.
  - **Torrents-CSV**: índice abierto con millones de torrents y seeders actualizados.
  - **YTS**: películas, en todas sus calidades.
  - **Nyaa** y **AnimeTosho**: anime (Nyaa también música y manga).
  - **Internet Archive**: solo contenido libre o de dominio público.
  - **Prowlarr** (opcional): si lo tienes instalado, pon su URL y API key en Ajustes.
    Con Prowlarr puedes añadir cientos de indexadores más (1337x, TorrentGalaxy, EZTV, RuTracker…).
- Los resultados van apareciendo según responde cada fuente; no hay que esperar a la más lenta.
- Orden "Mejor coincidencia": primero lo que contiene todas las palabras buscadas
  (sin importar acentos, puntos o guiones), y dentro de eso, lo que tiene más seeders.
  Se descartan los resultados que apenas se parecen a la búsqueda.
- En fuentes sin categorías, el tipo se deduce por el nombre (S01E02 → serie, FLAC → música, epub → libro…).
- Tipos: Todo, Vídeo, Series, Música, Libros, Software, Juegos, Anime, Otros.
  Cada tipo se traduce a las categorías propias de cada fuente.
- Une los resultados y quita los duplicados por *info hash* (si el mismo torrent
  sale en dos fuentes, aparece una vez con las dos fuentes y los seeders más altos).
- Filtros al momento: tamaño mínimo y máximo, seeders mínimos y texto en el nombre.
- Tabla ordenable por nombre, tamaño, seeders, leechers, fecha y fuente.
- Botón **Magnet**: construye el magnet con trackers públicos y lo abre con el
  programa que Windows tenga asignado a los enlaces `magnet:`.
- Ajustes (⚙): activar o desactivar cada fuente. Se guardan en tu equipo.
- **Historial** (🕘): todas tus búsquedas, con tipo, número de resultados y fecha.
  Un clic la repite; se puede filtrar, borrar una a una o vaciar.
- **Favoritos** (☆): la estrella de cada resultado (o del panel de detalle) lo guarda.
  Desde la ventana de favoritos se abre el magnet o se copia aunque no hayas buscado.
- **Alertas** (🔔): tras una búsqueda, pulsa *Avisarme de novedades*. Mientras la app
  está abierta, la búsqueda se repite sola (cada 15 min a una vez al día, tú eliges)
  con los filtros que tenías puestos, y si aparece algo nuevo (p. ej. el próximo
  capítulo de una serie) te llega una notificación de Windows. Al abrir la alerta,
  lo nuevo sale arriba marcado como **Nuevo**.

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
- `src-tauri\target\release\bundle\nsis\Buscador de Torrents_0.2.0_x64-setup.exe` (instalador)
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
  classify.rs         Relevancia y tipo deducido por el nombre
  sources/            Una fuente por archivo
```

Tests del núcleo: `cargo test --manifest-path src-tauri/Cargo.toml`

## Aviso

El buscador en sí es legal; lo que descargues depende de los derechos de cada
contenido. Internet Archive solo tiene material libre o de dominio público.
