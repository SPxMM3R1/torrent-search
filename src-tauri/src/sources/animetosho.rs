//! AnimeTosho: espejo de anime (Nyaa, TokyoTosho…) con API JSON.
//! GET https://feed.animetosho.org/json?q=texto

use serde::Deserialize;

use super::{client, get_json};
use crate::magnet;
use crate::model::Torrent;

const URL: &str = "https://feed.animetosho.org/json";

#[derive(Deserialize)]
struct Item {
    #[serde(default)]
    title: String,
    #[serde(default)]
    info_hash: Option<String>,
    #[serde(default)]
    magnet_uri: Option<String>,
    #[serde(default)]
    total_size: Option<u64>,
    #[serde(default)]
    seeders: Option<u32>,
    #[serde(default)]
    leechers: Option<u32>,
    #[serde(default)]
    timestamp: Option<i64>,
}

pub async fn search(query: &str) -> Result<Vec<Torrent>, String> {
    let items: Vec<Item> = get_json(client().get(URL).query(&[("q", query)])).await?;
    Ok(items
        .into_iter()
        .filter_map(|it| {
            let mut hash = it.info_hash.as_deref().map(magnet::normalize_hash).unwrap_or_default();
            if hash.is_empty() {
                hash = it.magnet_uri.as_deref().map(magnet::hash_from_magnet).unwrap_or_default();
            }
            if hash.is_empty() {
                return None;
            }
            Some(Torrent {
                link: magnet::build(&hash, &it.title),
                info_hash: hash,
                size: it.total_size.unwrap_or(0),
                seeders: it.seeders.unwrap_or(0),
                leechers: it.leechers.unwrap_or(0),
                date: it.timestamp.unwrap_or(0),
                sources: vec!["AnimeTosho".into()],
                name: it.title,
                score: 0.0,
            })
        })
        .collect())
}
