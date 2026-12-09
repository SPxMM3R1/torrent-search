//! YTS: películas (varias calidades por película).
//! GET https://yts.mx/api/v2/list_movies.json?query_term=texto&limit=50&sort_by=seeds

use serde::Deserialize;

use super::{client, get_json};
use crate::magnet;
use crate::model::Torrent;

const URL: &str = "https://yts.mx/api/v2/list_movies.json";

#[derive(Deserialize)]
struct Resp {
    data: Data,
}

#[derive(Deserialize)]
struct Data {
    #[serde(default)]
    movies: Option<Vec<Movie>>,
}

#[derive(Deserialize)]
struct Movie {
    #[serde(default)]
    title_long: String,
    #[serde(default)]
    torrents: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    hash: String,
    #[serde(default)]
    quality: String,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    video_codec: Option<String>,
    #[serde(default)]
    seeds: u32,
    #[serde(default)]
    peers: u32,
    #[serde(default)]
    size_bytes: u64,
    #[serde(default)]
    date_uploaded_unix: i64,
}

pub async fn search(query: &str) -> Result<Vec<Torrent>, String> {
    let data: Resp = get_json(client().get(URL).query(&[
        ("query_term", query),
        ("limit", "50"),
        ("sort_by", "seeds"),
    ]))
    .await?;

    let mut out = Vec::new();
    for m in data.data.movies.unwrap_or_default() {
        for t in m.torrents {
            let hash = magnet::normalize_hash(&t.hash);
            if hash.is_empty() {
                continue;
            }
            let codec = t.video_codec.as_deref().filter(|c| !c.is_empty()).map(|c| format!(" {c}")).unwrap_or_default();
            let name = format!("{} [{} {}{}] [YTS]", m.title_long, t.quality, t.kind, codec);
            out.push(Torrent {
                link: magnet::build(&hash, &name),
                name,
                info_hash: hash,
                size: t.size_bytes,
                seeders: t.seeds,
                leechers: t.peers,
                date: t.date_uploaded_unix,
                sources: vec!["YTS".into()],
                score: 0.0,
            });
        }
    }
    Ok(out)
}
