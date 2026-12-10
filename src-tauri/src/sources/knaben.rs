//! Knaben (https://knaben.org): metabuscador que junta muchos índices.
//! API: POST https://api.knaben.org/v1 con un cuerpo JSON.

use serde::Deserialize;
use serde_json::json;

use super::{client, parse_iso_date};
use crate::magnet;
use crate::model::{Category, Torrent};

const URL: &str = "https://api.knaben.org/v1";

/// Categorías de Knaben (las principales y sus subcategorías).
fn categories(cat: Category) -> Vec<u64> {
    // Cada categoría principal de Knaben es N*1_000_000 y sus hijas N*1_000_000 + k*1000.
    fn family(main: u64, children: u64) -> Vec<u64> {
        (0..=children).map(|k| main * 1_000_000 + k * 1000).collect()
    }
    match cat {
        Category::Todo => vec![],
        Category::Video => family(3, 8),
        Category::Series => family(2, 8),
        Category::Musica => family(1, 6),
        Category::Libros => family(9, 5),
        Category::Software => vec![4_000_000, 4_002_000, 4_003_000, 4_004_000, 8_000_000, 8_001_000, 8_002_000],
        Category::Juegos => [vec![4_001_000], family(7, 15)].concat(),
        Category::Anime => family(6, 8),
        Category::Otros => family(10, 1),
    }
}

#[derive(Deserialize)]
struct Response {
    #[serde(alias = "Hits", default)]
    hits: Vec<Hit>,
}

#[derive(Deserialize)]
struct Hit {
    #[serde(alias = "Title", default)]
    title: String,
    #[serde(default)]
    hash: Option<String>,
    #[serde(alias = "magnetUrl", alias = "MagnetUrl", default)]
    magnet_url: Option<String>,
    #[serde(default)]
    link: Option<String>,
    #[serde(default)]
    bytes: Option<u64>,
    #[serde(alias = "Seeders", default)]
    seeders: Option<u32>,
    #[serde(default)]
    peers: Option<u32>,
    #[serde(alias = "Date", default)]
    date: Option<String>,
    /// Índice original del que viene el resultado (p. ej. "The Pirate Bay").
    #[serde(default)]
    tracker: Option<String>,
}

impl Hit {
    fn magnet(&self) -> Option<&str> {
        self.magnet_url.as_deref().filter(|s| s.starts_with("magnet:"))
    }
}

/// Knaben devuelve como máximo 300 resultados por petición; pedimos varias páginas a la vez.
const PAGE_SIZE: u32 = 300;

pub async fn search(query: &str, cat: Category) -> Result<Vec<Torrent>, String> {
    let (a, b, c) = tokio::join!(
        page(query, cat, 0),
        page(query, cat, PAGE_SIZE),
        page(query, cat, 2 * PAGE_SIZE),
    );
    // La primera página manda: si falla, la fuente falla. Las demás son extra.
    let mut out = a?;
    if out.len() as u32 == PAGE_SIZE {
        out.extend(b.unwrap_or_default());
        out.extend(c.unwrap_or_default());
    }
    Ok(out)
}

async fn page(query: &str, cat: Category, from: u32) -> Result<Vec<Torrent>, String> {
    let mut body = json!({
        "search_type": "100%",
        "search_field": "title",
        "query": query,
        "order_by": "seeders",
        "order_direction": "desc",
        "from": from,
        "size": PAGE_SIZE,
        // "unsafe" en Knaben solo significa "índice no verificado por ellos": ocultarlo
        // quitaba 1337x, LimeTorrents, RuTracker y EZTV (más de la mitad de los resultados).
        "hide_unsafe": false,
        "hide_xxx": true,
    });
    let cats = categories(cat);
    if !cats.is_empty() {
        body["categories"] = json!(cats);
    }

    let resp = client()
        .post(URL)
        .json(&body)
        .send()
        .await
        .map_err(super::describe)?
        .error_for_status()
        .map_err(super::describe)?;
    let text = resp.text().await.map_err(super::describe)?;
    let data: Response = serde_json::from_str(&text).map_err(|e| format!("respuesta no válida: {e}"))?;

    Ok(data
        .hits
        .into_iter()
        .filter_map(|h| {
            let mut hash = h.hash.as_deref().map(magnet::normalize_hash).unwrap_or_default();
            if hash.is_empty() {
                hash = h.magnet().map(magnet::hash_from_magnet).unwrap_or_default();
            }
            let link = if !hash.is_empty() {
                magnet::build(&hash, &h.title)
            } else {
                h.magnet().map(str::to_string).or(h.link.clone())?
            };
            Some(Torrent {
                name: h.title,
                info_hash: hash,
                size: h.bytes.unwrap_or(0),
                seeders: h.seeders.unwrap_or(0),
                leechers: h.peers.unwrap_or(0),
                date: h.date.as_deref().map(parse_iso_date).unwrap_or(0),
                score: 0.0,
                sources: vec![match h.tracker.as_deref() {
                    Some(t) if !t.is_empty() => format!("Knaben ({t})"),
                    _ => "Knaben".into(),
                }],
                link,
            })
        })
        .collect())
}

