//! Tipos compartidos entre las fuentes y la interfaz.

use serde::{Deserialize, Serialize};

/// Tipo de contenido elegido en la interfaz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Todo,
    Video,
    Series,
    Musica,
    Libros,
    Software,
    Juegos,
    Anime,
    Otros,
}

/// Un resultado ya normalizado, igual para todas las fuentes.
#[derive(Debug, Clone, Serialize)]
pub struct Torrent {
    pub name: String,
    /// Info hash en hexadecimal y minúsculas (vacío si la fuente no lo da).
    pub info_hash: String,
    pub size: u64,
    pub seeders: u32,
    pub leechers: u32,
    /// Fecha en segundos Unix (0 si se desconoce).
    pub date: i64,
    /// Fuentes que devolvieron este torrent, p. ej. ["Knaben", "apibay"].
    pub sources: Vec<String>,
    /// Enlace magnet o, si no hay hash, enlace al .torrent.
    pub link: String,
    /// Puntuación para el orden "Mejor coincidencia" (relevancia + seeders).
    pub score: f64,
}

/// Fuentes activas y datos de Prowlarr, enviados desde Ajustes.
#[derive(Debug, Clone, Deserialize)]
pub struct Settings {
    #[serde(default = "yes")]
    pub knaben: bool,
    #[serde(default = "yes")]
    pub apibay: bool,
    #[serde(default = "yes")]
    pub archive: bool,
    #[serde(default = "yes")]
    pub torrentscsv: bool,
    #[serde(default = "yes")]
    pub x1337: bool,
    #[serde(default = "yes")]
    pub yts: bool,
    #[serde(default = "yes")]
    pub nyaa: bool,
    #[serde(default = "yes")]
    pub animetosho: bool,
    #[serde(default = "yes")]
    pub torrentgalaxy: bool,
    #[serde(default = "yes")]
    pub torrentdownloads: bool,
    #[serde(default = "yes")]
    pub bt4g: bool,
    #[serde(default)]
    pub prowlarr: bool,
    #[serde(default)]
    pub prowlarr_url: String,
    #[serde(default)]
    pub prowlarr_key: String,
    #[serde(default)]
    pub jackett: bool,
    #[serde(default)]
    pub jackett_url: String,
    #[serde(default)]
    pub jackett_key: String,
}

fn yes() -> bool {
    true
}

/// Error de una fuente concreta, para mostrarlo sin tirar la búsqueda entera.
#[derive(Debug, Clone, Serialize)]
pub struct SourceError {
    pub source: String,
    pub message: String,
}

/// Cómo le fue a cada fuente en una búsqueda: tiempo de respuesta y resultados.
#[derive(Debug, Clone, Serialize)]
pub struct SourceStat {
    pub source: String,
    /// Milisegundos que tardó en responder (o en fallar).
    pub ms: u64,
    /// Resultados que devolvió, antes de unir duplicados.
    pub count: usize,
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchResponse {
    pub results: Vec<Torrent>,
    pub errors: Vec<SourceError>,
    /// Una entrada por fuente que ya respondió.
    pub stats: Vec<SourceStat>,
    /// Tipo deducido por el nombre de cada resultado (mismo orden que `results`).
    pub kinds: Vec<Option<Category>>,
}
