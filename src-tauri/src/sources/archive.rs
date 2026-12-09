//! Internet Archive (archive.org): solo contenido legal o de dominio público.
//! Usa la búsqueda avanzada y pide el campo `btih` (info hash) de cada elemento.

use serde::Deserialize;
use serde_json::Value;

use super::{client, parse_iso_date};
use crate::magnet;
use crate::model::{Category, Torrent};

const URL: &str = "https://archive.org/advancedsearch.php";

/// Traduce la categoría a un filtro de `mediatype` / colecciones de archive.org.
fn filter(cat: Category) -> Option<&'static str> {
    match cat {
        Category::Todo => None,
        Category::Video => Some("mediatype:movies AND NOT collection:television"),
        Category::Series => Some("mediatype:movies AND collection:television"),
        Category::Musica => Some("(mediatype:audio OR mediatype:etree)"),
        Category::Libros => Some("mediatype:texts"),
        Category::Software => Some("mediatype:software AND NOT collection:softwarelibrary_msdos_games AND NOT collection:internetarcade"),
        Category::Juegos => Some("mediatype:software AND (collection:softwarelibrary_msdos_games OR collection:internetarcade OR collection:consolelivingroom OR subject:game)"),
        Category::Anime => Some("mediatype:movies AND (subject:anime OR collection:anime)"),
        Category::Otros => Some("NOT mediatype:(movies OR audio OR etree OR texts OR software)"),
    }
}

#[derive(Deserialize)]
struct Response {
    response: Inner,
}

#[derive(Deserialize)]
struct Inner {
    docs: Vec<Doc>,
}

#[derive(Deserialize)]
struct Doc {
    identifier: String,
    #[serde(default)]
    title: Option<Value>,
    #[serde(default)]
    item_size: Option<Value>,
    #[serde(default)]
    publicdate: Option<String>,
    #[serde(default)]
    btih: Option<Value>,
}

/// Algunos campos llegan como texto o como lista; nos quedamos con el primero.
fn first_str(v: &Option<Value>) -> Option<String> {
    match v.as_ref()? {
        Value::String(s) => Some(s.clone()),
        Value::Array(a) => a.first().and_then(|x| x.as_str()).map(str::to_string),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub async fn search(query: &str, cat: Category) -> Result<Vec<Torrent>, String> {
    // Escapamos comillas para no romper la consulta.
    let clean = query.replace('"', " ");
    let mut q = format!("title:({clean}) AND format:\"Archive BitTorrent\"");
    if let Some(f) = filter(cat) {
        q = format!("{q} AND {f}");
    }

    let params: Vec<(&str, &str)> = vec![
        ("q", &q),
        ("fl[]", "identifier"),
        ("fl[]", "title"),
        ("fl[]", "item_size"),
        ("fl[]", "publicdate"),
        ("fl[]", "btih"),
        ("sort[]", "downloads desc"),
        ("rows", "75"),
        ("page", "1"),
        ("output", "json"),
    ];

    let data: Response = client()
        .get(URL)
        .query(&params)
        .send()
        .await
        .map_err(super::describe)?
        .error_for_status()
        .map_err(super::describe)?
        .json()
        .await
        .map_err(|e| format!("respuesta no válida: {e}"))?;

    Ok(data
        .response
        .docs
        .into_iter()
        .map(|d| {
            let name = first_str(&d.title).unwrap_or_else(|| d.identifier.clone());
            let hash = first_str(&d.btih).map(|h| magnet::normalize_hash(&h)).unwrap_or_default();
            // El .torrent de archive.org trae sus propias semillas web, así que
            // descarga aunque no haya pares. El hash solo sirve para deduplicar.
            let link = format!(
                "https://archive.org/download/{id}/{id}_archive.torrent",
                id = d.identifier
            );
            Torrent {
                name,
                info_hash: hash,
                size: first_str(&d.item_size).and_then(|s| s.parse().ok()).unwrap_or(0),
                // archive.org no informa de pares.
                seeders: 0,
                leechers: 0,
                date: d.publicdate.as_deref().map(parse_iso_date).unwrap_or(0),
                score: 0.0,
                sources: vec!["Internet Archive".into()],
                link,
            }
        })
        .collect())
}
