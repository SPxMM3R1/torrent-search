//! apibay.org: API JSON de The Pirate Bay.
//! GET https://apibay.org/q.php?q=texto&cat=N

use serde::Deserialize;

use super::client;
use crate::magnet;
use crate::model::{Category, Torrent};

const URL: &str = "https://apibay.org/q.php";

/// Devuelve la categoría principal que se pide a apibay y un filtro
/// opcional de subcategorías permitidas.
fn categories(cat: Category) -> (u32, Option<&'static [u32]>) {
    match cat {
        Category::Todo => (0, None),
        // Películas (normales, DVD, HD, 3D, UHD).
        Category::Video => (200, Some(&[201, 202, 207, 209, 211])),
        // Series (TV, TV HD, TV UHD).
        Category::Series => (200, Some(&[205, 208, 212])),
        Category::Musica => (100, None),
        // E-books y cómics.
        Category::Libros => (600, Some(&[601, 602])),
        Category::Software => (300, None),
        Category::Juegos => (400, None),
        // TPB no tiene categoría de anime: se busca en todo el vídeo.
        Category::Anime => (200, None),
        Category::Otros => (600, None),
    }
}

/// apibay devuelve casi todo como texto.
#[derive(Deserialize)]
struct Item {
    name: String,
    info_hash: String,
    #[serde(default)]
    leechers: String,
    #[serde(default)]
    seeders: String,
    #[serde(default)]
    size: String,
    #[serde(default)]
    added: String,
    #[serde(default)]
    category: String,
}

pub async fn search(query: &str, cat: Category) -> Result<Vec<Torrent>, String> {
    let (main, allowed) = categories(cat);
    let items: Vec<Item> = client()
        .get(URL)
        .query(&[("q", query), ("cat", &main.to_string())])
        .send()
        .await
        .map_err(super::describe)?
        .error_for_status()
        .map_err(super::describe)?
        .json()
        .await
        .map_err(|e| format!("respuesta no válida: {e}"))?;

    Ok(items
        .into_iter()
        .filter_map(|it| {
            let hash = magnet::normalize_hash(&it.info_hash);
            // Sin resultados, apibay devuelve una fila falsa con hash 000...0.
            if hash.is_empty() || hash.bytes().all(|b| b == b'0') {
                return None;
            }
            let c: u32 = it.category.parse().unwrap_or(0);
            // Ocultar contenido adulto (5xx), como en Knaben.
            if (500..600).contains(&c) {
                return None;
            }
            if let Some(list) = allowed {
                if !list.contains(&c) {
                    return None;
                }
            }
            Some(Torrent {
                link: magnet::build(&hash, &it.name),
                name: it.name,
                info_hash: hash,
                size: it.size.parse().unwrap_or(0),
                seeders: it.seeders.parse().unwrap_or(0),
                leechers: it.leechers.parse().unwrap_or(0),
                date: it.added.parse().unwrap_or(0),
                score: 0.0,
                sources: vec!["apibay".into()],
            })
        })
        .collect())
}
