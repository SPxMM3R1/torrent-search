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

## Vista previa de películas y series

Al seleccionar un resultado de vídeo, el panel de detalle muestra el póster, la nota de IMDb,
el reparto y la sinopsis (en español si hay artículo en Wikipedia). No necesita ninguna cuenta
ni API key: los datos salen del catálogo público Cinemeta (datos de IMDb) y de Wikidata/Wikipedia.

## Enviar a qBittorrent y ver las descargas

1. En qBittorrent: *Herramientas › Opciones › Interfaz web* → activa la interfaz web
   (puerto 8080 por defecto) y pon un usuario y contraseña. Si marcas
   *"Omitir autenticación para clientes en localhost"* no hace falta ninguno de los dos.
2. En la app: *Ajustes › qBittorrent* → marca *Conectar con qBittorrent*, pon los datos y pulsa
   *Probar conexión*.

Aparecen el botón *Enviar a qBittorrent* en el detalle y el botón de descargas (flecha) en la
cabecera, con el progreso, la velocidad y el tiempo restante; puedes pausar, reanudar o quitar
(sin borrar archivos). Si marcas *El botón Magnet envía directamente a qBittorrent*, el botón
Magnet de la tabla también lo envía por ahí. Funciona con qBittorrent 4.x y 5.x.

## Actualizaciones automáticas

La app comprueba al abrirse si hay una versión nueva en GitHub Releases y ofrece
*Actualizar y reiniciar*. Las actualizaciones van firmadas: la app solo instala las que
estén firmadas con la clave del proyecto.

**Configuración (una sola vez):** en GitHub, *Settings › Secrets and variables › Actions ›
New repository secret*, crea `TAURI_SIGNING_PRIVATE_KEY` con el contenido de la clave privada
de firma. Guárdala también en un lugar seguro: si se pierde, las apps ya instaladas no podrán
actualizarse solas.

**Publicar una versión:** pestaña *Actions › Publicar versión › Run workflow*, escribe el número
(p. ej. `0.3.0`, mayor que el actual) y, si quieres, las notas. El workflow compila, firma, crea
la release `v0.3.0` con el instalador y el `latest.json` que leen las apps instaladas.

## Estructura

```
src/                  Interfaz (HTML, CSS, JS sin frameworks)
  extras.js/.css      Vista previa, descargas de qBittorrent y aviso de actualización
src-tauri/src/
  lib.rs              Comandos buscar / abrir_enlace, unión y deduplicado
  model.rs            Tipos compartidos y categorías
  magnet.rs           Hashes y construcción de magnets
  classify.rs         Relevancia y tipo deducido por el nombre
  preview.rs          Vista previa: póster, nota y sinopsis (Cinemeta + Wikipedia)
  qbit.rs             Conexión con la interfaz web de qBittorrent
  update.rs           Actualizaciones automáticas (GitHub Releases)
  sources/            Una fuente por archivo
```

Tests del núcleo: `cargo test --manifest-path src-tauri/Cargo.toml`

## Aviso

El buscador en sí es legal; lo que descargues depende de los derechos de cada
contenido. Internet Archive solo tiene material libre o de dominio público.
