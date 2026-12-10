//! Prowlarr (opcional): el usuario indica la URL y la API key en Ajustes.
//! GET {url}/api/v1/search?query=...&type=search&categories=N  (cabecera X-Api-Key)

use serde::Deserialize;

use super::{base_url, client, parse_iso_date};
use crate::magnet;
use crate::model::{Category, Torrent};

/// Categorías Newznab/Torznab que entiende Prowlarr.
pub fn categories(cat: Category) -> &'static [u32] {
    match cat {
        Category::Todo => &[],
        Category::Video => &[2000],
        Category::Series => &[5000],
        Category::Musica => &[3000],
        Category::Libros => &[7000],
        Category::Software => &[4000],
        Category::Juegos => &[1000, 4050],
        Category::Anime => &[5070],
        Category::Otros => &[8000],
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    title: String,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    seeders: Option<u32>,
    #[serde(default)]
    leechers: Option<u32>,
    #[serde(default)]
    publish_date: Option<String>,
    #[serde(default)]
    info_hash: Option<String>,
    #[serde(default)]
    magnet_url: Option<String>,
    #[serde(default)]
    download_url: Option<String>,
    #[serde(default)]
    indexer: Option<String>,
    #[serde(default)]
    protocol: Option<String>,
}

pub async fn search(
    base_url_raw: &str,
    api_key: &str,
    query: &str,
    cat: Category,
) -> Result<Vec<Torrent>, String> {
    let url = format!("{}/api/v1/search", base_url(base_url_raw, api_key)?);
    let mut params: Vec<(&str, String)> = vec![
        ("query", query.to_string()),
        ("type", "search".into()),
        ("limit", "100".into()),
    ];
    for c in categories(cat) {
        params.push(("categories", c.to_string()));
    }

    let items: Vec<Item> = client()
        .get(url)
        .header("X-Api-Key", api_key.trim())
        .query(&params)
        .timeout(std::time::Duration::from_secs(40))
        .send()
        .await
        .map_err(super::describe)?
        .error_for_status()
        .map_err(super::describe_indexer)?
        .json()
        .await
        .map_err(|e| format!("respuesta no válida: {e}"))?;

    Ok(items
        .into_iter()
        .filter(|it| it.protocol.as_deref().is_none_or(|p| p == "torrent"))
        .filter_map(|it| {
            let mut hash = it.info_hash.as_deref().map(magnet::normalize_hash).unwrap_or_default();
            if hash.is_empty() {
                hash = it.magnet_url.as_deref().map(magnet::hash_from_magnet).unwrap_or_default();
            }
            let link = if !hash.is_empty() {
                magnet::build(&hash, &it.title)
            } else {
                it.magnet_url.clone().or(it.download_url.clone())?
            };
            let source = match &it.indexer {
                Some(i) => format!("Prowlarr ({i})"),
                None => "Prowlarr".into(),
            };
            Some(Torrent {
                link,
                name: it.title,
                info_hash: hash,
                size: it.size.unwrap_or(0),
                seeders: it.seeders.unwrap_or(0),
                leechers: it.leechers.unwrap_or(0),
                date: it.publish_date.as_deref().map(parse_iso_date).unwrap_or(0),
                score: 0.0,
                sources: vec![source],
            })
        })
        .collect())
}

#[derive(Deserialize)]
struct Indexer {
    #[serde(default)]
    enable: bool,
}

/// Comprueba la conexión y cuenta los indexadores activos.
pub async fn test(url: &str, api_key: &str) -> Result<String, String> {
    let base = base_url(url, api_key)?;
    let list: Vec<Indexer> = client()
        .get(format!("{base}/api/v1/indexer"))
        .header("X-Api-Key", api_key.trim())
        .send()
        .await
        .map_err(super::describe)?
        .error_for_status()
        .map_err(super::describe_indexer)?
        .json()
        .await
        .map_err(|e| format!("respuesta no válida (¿es la URL de Prowlarr?): {e}"))?;
    let n = list.iter().filter(|i| i.enable).count();
    Ok(match n {
        0 => "Conectado, pero no tienes indexadores activos en Prowlarr.".into(),
        1 => "Conectado: 1 indexador activo.".into(),
        n => format!("Conectado: {n} indexadores activos."),
    })
}
