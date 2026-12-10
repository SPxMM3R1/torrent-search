//! Torrents-CSV (https://torrents-csv.com): índice abierto de millones de torrents
//! con seeders actualizados. No tiene categorías: se filtran por el nombre.
//! GET /service/search?q=texto[&after=N]  →  { torrents: [...], next: N }

use serde::Deserialize;

use super::{client, get_json};
use crate::classify;
use crate::magnet;
use crate::model::{Category, Torrent};

const URL: &str = "https://torrents-csv.com/service/search";
/// Cada página trae unos 25 resultados.
const PAGES: usize = 4;

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    torrents: Vec<Item>,
    #[serde(default)]
    next: Option<u64>,
}

#[derive(Deserialize)]
struct Item {
    infohash: String,
    name: String,
    #[serde(default)]
    size_bytes: u64,
    #[serde(default)]
    created_unix: i64,
    #[serde(default)]
    seeders: u32,
    #[serde(default)]
    leechers: u32,
}

pub async fn search(query: &str, cat: Category) -> Result<Vec<Torrent>, String> {
    let mut out = Vec::new();
    let mut after: Option<u64> = None;

    for page in 0..PAGES {
        let mut req = client().get(URL).query(&[("q", query)]);
        if let Some(a) = after {
            req = req.query(&[("after", a)]);
        }
        let data: Page = match get_json(req).await {
            Ok(d) => d,
            // Si falla una página posterior, nos quedamos con lo que ya tenemos.
            Err(e) if page == 0 => return Err(e),
            Err(_) => break,
        };
        let n = data.torrents.len();
        for it in data.torrents {
            let hash = magnet::normalize_hash(&it.infohash);
            if hash.is_empty() || !classify::matches(cat, &it.name) {
                continue;
            }
            out.push(Torrent {
                link: magnet::build(&hash, &it.name),
                name: it.name,
                info_hash: hash,
                size: it.size_bytes,
                seeders: it.seeders,
                leechers: it.leechers,
                date: it.created_unix,
                sources: vec!["Torrents-CSV".into()],
                score: 0.0,
            });
        }
        match data.next {
            Some(n2) if n > 0 => after = Some(n2),
            _ => break,
        }
    }
    Ok(out)
}
