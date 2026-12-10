//! Vista previa de películas y series: póster, sinopsis y nota.
//!
//! Todo sale de servicios abiertos que no piden cuenta ni API key:
//! - Cinemeta (catálogo público de Stremio, datos de IMDb): búsqueda, póster,
//!   nota de IMDb, géneros, duración, reparto y sinopsis en inglés.
//! - Wikidata + Wikipedia en español: sinopsis en español cuando existe.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::classify::{normalize, relevance};
use crate::sources::{client, describe};

const CINEMETA: &str = "https://v3-cinemeta.strem.io";

/// Lo que se deduce del nombre del torrent.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Parsed {
    pub title: String,
    pub year: Option<u16>,
    pub series: bool,
    pub season: Option<u16>,
    pub episode: Option<u16>,
}

/// Ficha que se muestra en el panel de detalle.
#[derive(Debug, Clone, Serialize)]
pub struct Preview {
    pub imdb_id: String,
    pub title: String,
    pub year: String,
    /// "movie" o "series".
    pub kind: String,
    pub poster: String,
    pub rating: String,
    pub genres: Vec<String>,
    pub runtime: String,
    pub director: Vec<String>,
    pub cast: Vec<String>,
    pub synopsis: String,
    /// "es" si la sinopsis viene de Wikipedia en español, "en" si es la de IMDb.
    pub synopsis_lang: String,
    pub imdb_url: String,
    pub wiki_url: String,
    pub season: Option<u16>,
    pub episode: Option<u16>,
}

/// Palabras que marcan el final del título en un nombre de torrent.
const CORTE: &[&str] = &[
    "1080p", "720p", "2160p", "480p", "576p", "4k", "uhd", "hdr", "hdr10", "dv", "bluray", "blu", "bdrip",
    "brrip", "bdremux", "remux", "webrip", "web", "webdl", "dl", "hdtv", "hdrip", "dvdrip", "dvd", "dvdscr",
    "cam", "ts", "hdcam", "x264", "x265", "h264", "h265", "hevc", "avc", "xvid", "divx", "aac", "ac3", "dts",
    "ddp", "ddp5", "dd5", "atmos", "proper", "repack", "extended", "unrated", "remastered", "imax", "complete",
    "completa", "temporada", "temporadas", "season", "seasons", "serie", "series", "castellano", "espanol",
    "latino", "spanish", "dual", "multi", "vose", "subs", "subbed", "dubbed", "internal", "limited", "mkv",
    "mp4", "avi", "nf", "amzn", "dsnp", "hmax", "atvp", "10bit", "8bit", "yify", "yts", "rarbg", "microhd",
];

fn year_of(tok: &str) -> Option<u16> {
    if tok.len() != 4 {
        return None;
    }
    let y: u16 = tok.parse().ok()?;
    (1900..=2099).contains(&y).then_some(y)
}

/// "s01e02" -> (1, Some(2)); "s01" -> (1, None); "1x02" -> (1, Some(2)).
fn season_ep(tok: &str) -> Option<(u16, Option<u16>)> {
    let b = tok.as_bytes();
    if b.first() == Some(&b's') && b.len() >= 2 && b[1].is_ascii_digit() {
        let rest = &tok[1..];
        let (s, e) = match rest.find('e') {
            Some(i) => (&rest[..i], Some(&rest[i + 1..])),
            None => (rest, None),
        };
        let s: u16 = s.parse().ok()?;
        let e = match e {
            Some(e) => Some(e.get(..2).unwrap_or(e).parse().ok()?),
            None => None,
        };
        return Some((s, e));
    }
    if let Some(i) = tok.find('x') {
        let (s, e) = (&tok[..i], &tok[i + 1..]);
        if (1..=2).contains(&s.len()) && (2..=3).contains(&e.len()) {
            return Some((s.parse().ok()?, Some(e.parse().ok()?)));
        }
    }
    None
}

/// Saca título, año y temporada/capítulo del nombre de un torrent.
pub fn parse_name(name: &str) -> Parsed {
    // Quitamos grupos entre corchetes al principio, p. ej. "[SubsPlease] ...".
    let mut s = name.trim();
    let anime = s.starts_with('[');
    while s.starts_with('[') {
        match s.find(']') {
            Some(i) => s = s[i + 1..].trim_start(),
            None => break,
        }
    }
    let norm = normalize(s);
    let toks: Vec<&str> = norm.split_whitespace().collect();

    let mut title: Vec<&str> = Vec::new();
    let mut p = Parsed { title: String::new(), year: None, series: false, season: None, episode: None };
    for (i, t) in toks.iter().enumerate() {
        if i > 0 {
            if let Some(y) = year_of(t) {
                p.year = Some(y);
                // Tras el año puede venir aún el SxxEyy.
                if let Some((s, e)) = toks.get(i + 1).and_then(|n| season_ep(n)) {
                    p.series = true;
                    p.season = Some(s);
                    p.episode = e;
                }
                break;
            }
            if let Some((s, e)) = season_ep(t) {
                p.series = true;
                p.season = Some(s);
                p.episode = e;
                break;
            }
            // Anime: "[Grupo] Título - 12 (1080p)" -> capítulo 12.
            let next_cut = toks.get(i + 1).map_or(true, |n| CORTE.contains(n) || n.starts_with('v'));
            if anime && t.len() <= 4 && t.chars().all(|c| c.is_ascii_digit()) && next_cut {
                p.series = true;
                p.episode = t.parse().ok();
                break;
            }
            if CORTE.contains(t) {
                if matches!(*t, "temporada" | "temporadas" | "season" | "seasons" | "serie" | "series") {
                    p.series = true;
                    p.season = toks.get(i + 1).and_then(|n| n.parse().ok());
                }
                break;
            }
        }
        title.push(t);
    }
    p.title = title.join(" ");
    p
}

#[derive(Deserialize)]
struct Catalog {
    #[serde(default)]
    metas: Vec<CatalogItem>,
}

#[derive(Deserialize)]
struct CatalogItem {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default, rename = "releaseInfo")]
    release_info: String,
}

#[derive(Deserialize)]
struct MetaResp {
    meta: Meta,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Meta {
    name: String,
    #[serde(rename = "releaseInfo")]
    release_info: String,
    poster: String,
    #[serde(rename = "imdbRating")]
    imdb_rating: String,
    genres: Vec<String>,
    genre: Vec<String>,
    runtime: String,
    director: Option<Vec<String>>,
    cast: Option<Vec<String>>,
    description: String,
}

fn http_err(e: reqwest::Error) -> String {
    describe(e)
}

async fn get<T: serde::de::DeserializeOwned>(url: &str) -> Result<T, String> {
    let resp = client()
        .get(url)
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .map_err(http_err)?
        .error_for_status()
        .map_err(http_err)?;
    resp.json::<T>().await.map_err(|e| format!("respuesta no válida: {e}"))
}

fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Quita un "the"/"el"/"la" inicial para comparar títulos.
fn bare(s: &str) -> String {
    let n = normalize(s);
    let n = n.trim();
    for art in ["the ", "el ", "la ", "los ", "las ", "a "] {
        if let Some(r) = n.strip_prefix(art) {
            return r.trim().to_string();
        }
    }
    n.to_string()
}

/// Puntuación de un candidato del catálogo frente a lo deducido del nombre.
fn score(p: &Parsed, name: &str, release: &str) -> f64 {
    let mut s = if bare(name) == bare(&p.title) {
        2.0
    } else if relevance(&p.title, name) >= 1.0 && relevance(name, &p.title) >= 0.75 {
        1.0
    } else {
        return 0.0;
    };
    if let (Some(y), Some(ry)) = (p.year, release.get(..4).and_then(|r| r.parse::<u16>().ok())) {
        match y.abs_diff(ry) {
            0 => s += 1.0,
            1 => s += 0.5,
            // En series el año del torrent suele ser el de la temporada, no el del estreno.
            _ if p.series => {}
            _ => s -= 1.5,
        }
    }
    s
}

async fn find(p: &Parsed, kind: &str) -> Result<Option<String>, String> {
    let url = format!("{CINEMETA}/catalog/{kind}/top/search={}.json", enc(&p.title));
    let cat: Catalog = get(&url).await?;
    let best = cat
        .metas
        .iter()
        .take(10)
        .enumerate()
        // A igualdad de puntos, gana el que sale antes (el más popular).
        .map(|(i, m)| (score(p, &m.name, &m.release_info) - i as f64 * 0.01, m))
        .filter(|(s, _)| *s >= 0.9)
        .max_by(|a, b| a.0.total_cmp(&b.0));
    Ok(best.map(|(_, m)| m.id.clone()).filter(|id| id.starts_with("tt")))
}

/// Sinopsis en español: IMDb id -> Wikidata -> artículo de es.wikipedia.
async fn spanish(imdb: &str) -> Option<(String, String)> {
    #[derive(Deserialize)]
    struct S {
        query: Q,
    }
    #[derive(Deserialize)]
    struct Q {
        search: Vec<H>,
    }
    #[derive(Deserialize)]
    struct H {
        title: String,
    }
    let url = format!(
        "https://www.wikidata.org/w/api.php?action=query&list=search&format=json&srlimit=1&srsearch=haswbstatement:P345={imdb}"
    );
    let qid = get::<S>(&url).await.ok()?.query.search.into_iter().next()?.title;

    let url = format!(
        "https://www.wikidata.org/w/api.php?action=wbgetentities&props=sitelinks&sitefilter=eswiki&format=json&ids={qid}"
    );
    let v: serde_json::Value = get(&url).await.ok()?;
    let title = v["entities"][&qid]["sitelinks"]["eswiki"]["title"].as_str()?.to_string();

    let url = format!("https://es.wikipedia.org/api/rest_v1/page/summary/{}", enc(&title.replace(' ', "_")));
    let v: serde_json::Value = get(&url).await.ok()?;
    let extract = v["extract"].as_str()?.trim().to_string();
    let page = v["content_urls"]["desktop"]["page"].as_str().unwrap_or_default().to_string();
    (!extract.is_empty()).then_some((extract, page))
}

async fn lookup(p: &Parsed) -> Result<Option<Preview>, String> {
    if p.title.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
        return Ok(None);
    }
    let order: [&str; 2] = if p.series { ["series", "movie"] } else { ["movie", "series"] };
    let mut found = None;
    for kind in order {
        if let Some(id) = find(p, kind).await? {
            found = Some((kind, id));
            break;
        }
    }
    let Some((kind, id)) = found else { return Ok(None) };

    let meta = get::<MetaResp>(&format!("{CINEMETA}/meta/{kind}/{id}.json")).await?.meta;
    let (synopsis, lang, wiki_url) = match spanish(&id).await {
        Some((es, url)) => (es, "es", url),
        None => (meta.description.clone(), "en", String::new()),
    };
    Ok(Some(Preview {
        imdb_url: format!("https://www.imdb.com/title/{id}/"),
        imdb_id: id,
        title: meta.name,
        year: meta.release_info,
        kind: kind.to_string(),
        poster: meta.poster.replace("/poster/small/", "/poster/medium/"),
        rating: meta.imdb_rating,
        genres: if meta.genres.is_empty() { meta.genre } else { meta.genres },
        runtime: meta.runtime,
        director: meta.director.unwrap_or_default(),
        cast: meta.cast.unwrap_or_default(),
        synopsis,
        synopsis_lang: lang.to_string(),
        wiki_url,
        season: p.season,
        episode: p.episode,
    }))
}

/// Ficha de la película o serie que corresponde a un nombre de torrent.
/// `None` si no parece una película/serie o no se encuentra.
#[tauri::command]
pub async fn vista_previa(name: String) -> Result<Option<Preview>, String> {
    static CACHE: OnceLock<Mutex<HashMap<Parsed, Option<Preview>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);

    let p = parse_name(&name);
    if let Some(hit) = cache.lock().unwrap().get(&p) {
        let mut hit = hit.clone();
        if let Some(h) = hit.as_mut() {
            h.season = p.season;
            h.episode = p.episode;
        }
        return Ok(hit);
    }
    let res = lookup(&p).await?;
    cache.lock().unwrap().insert(p, res.clone());
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movie_name() {
        let p = parse_name("The.Matrix.1999.1080p.BluRay.x264-YIFY");
        assert_eq!(p.title, "the matrix");
        assert_eq!(p.year, Some(1999));
        assert!(!p.series);
    }

    #[test]
    fn series_name() {
        let p = parse_name("Breaking Bad S05E14 720p HDTV x264");
        assert_eq!(p.title, "breaking bad");
        assert!(p.series);
        assert_eq!((p.season, p.episode), (Some(5), Some(14)));

        let p = parse_name("[SubsPlease] Frieren - 12 (1080p)");
        assert_eq!(p.title, "frieren");
        assert_eq!(p.episode, Some(12));

        let p = parse_name("La Casa de Papel Temporada 3 Completa");
        assert_eq!(p.title, "la casa de papel");
        assert!(p.series);
        assert_eq!(p.season, Some(3));

        let p = parse_name("The Office (US) 2005 S02 Complete");
        assert_eq!(p.title, "the office us");
        assert_eq!(p.year, Some(2005));
        assert_eq!(p.season, Some(2));
    }

    #[test]
    fn year_title() {
        // Un año al principio es parte del título.
        let p = parse_name("2001 A Space Odyssey 1968 2160p");
        assert_eq!(p.title, "2001 a space odyssey");
        assert_eq!(p.year, Some(1968));
    }

    #[test]
    fn scoring() {
        let p = parse_name("The.Matrix.1999.1080p");
        assert!(score(&p, "The Matrix", "1999") > score(&p, "The Matrix Reloaded", "2003"));
        assert_eq!(score(&p, "A Glitch in the Matrix", "2021"), 0.0);
    }
}
