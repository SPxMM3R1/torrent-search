//! Núcleo de la app: recibe la búsqueda desde la interfaz, consulta todas las
//! fuentes a la vez, une los resultados y quita duplicados por info hash.

mod classify;
mod magnet;
mod model;
mod sources;

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

use model::{Category, SearchResponse, Settings, SourceError, SourceStat, Torrent};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_opener::OpenerExt;

type SourceFuture = Pin<Box<dyn Future<Output = Result<Vec<Torrent>, String>> + Send>>;

/// Resultados parciales que se envían a la interfaz cada vez que responde una fuente.
#[derive(Clone, Serialize)]
struct Progress {
    search_id: u64,
    results: Vec<Torrent>,
    errors: Vec<SourceError>,
    stats: Vec<SourceStat>,
    kinds: Vec<Option<Category>>,
    pending: Vec<String>,
}

/// Lista de fuentes activas para esta búsqueda, ya preparadas para lanzarse.
fn plan(query: &str, cat: Category, s: &Settings) -> Vec<(&'static str, SourceFuture)> {
    let q = query.to_string();
    let mut v: Vec<(&'static str, SourceFuture)> = Vec::new();
    macro_rules! add {
        ($on:expr, $name:expr, $fut:expr) => {
            if $on {
                let q = q.clone();
                v.push(($name, Box::pin(async move { $fut(q).await })));
            }
        };
    }
    add!(s.knaben, "Knaben", |q: String| async move { sources::knaben::search(&q, cat).await });
    add!(s.apibay, "apibay", |q: String| async move { sources::apibay::search(&q, cat).await });
    add!(s.x1337, "1337x", |q: String| async move { sources::x1337::search(&q, cat).await });
    add!(s.torrentgalaxy, "TorrentGalaxy", |q: String| async move { sources::torrentgalaxy::search(&q, cat).await });
    add!(s.torrentdownloads, "TorrentDownloads", |q: String| async move {
        sources::torrentdownloads::search(&q, cat).await
    });
    add!(s.bt4g, "BT4G", |q: String| async move { sources::bt4g::search(&q, cat).await });
    add!(s.torrentscsv, "Torrents-CSV", |q: String| async move { sources::torrentscsv::search(&q, cat).await });
    add!(
        s.yts && matches!(cat, Category::Todo | Category::Video),
        "YTS",
        |q: String| async move { sources::yts::search(&q).await }
    );
    add!(
        s.nyaa && sources::nyaa::supports(cat),
        "Nyaa",
        |q: String| async move { sources::nyaa::search(&q, cat).await }
    );
    add!(
        s.animetosho && cat == Category::Anime,
        "AnimeTosho",
        |q: String| async move { sources::animetosho::search(&q).await }
    );
    add!(s.archive, "Internet Archive", |q: String| async move { sources::archive::search(&q, cat).await });
    if s.prowlarr {
        let (url, key) = (s.prowlarr_url.clone(), s.prowlarr_key.clone());
        add!(true, "Prowlarr", |q: String| async move {
            sources::prowlarr::search(&url, &key, &q, cat).await
        });
    }
    if s.jackett {
        let (url, key) = (s.jackett_url.clone(), s.jackett_key.clone());
        add!(true, "Jackett", |q: String| async move { sources::jackett::search(&url, &key, &q, cat).await });
    }
    v
}

/// Une las listas de todas las fuentes. Si dos fuentes devuelven el mismo
/// info hash, se queda uno solo con el máximo de seeders/leechers y ambas fuentes.
fn merge(lists: Vec<Vec<Torrent>>) -> Vec<Torrent> {
    let mut by_hash: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<Torrent> = Vec::new();

    for t in lists.into_iter().flatten() {
        if t.info_hash.is_empty() {
            out.push(t);
            continue;
        }
        match by_hash.get(&t.info_hash) {
            Some(&i) => {
                let e = &mut out[i];
                e.seeders = e.seeders.max(t.seeders);
                e.leechers = e.leechers.max(t.leechers);
                if e.size == 0 {
                    e.size = t.size;
                }
                if e.date == 0 {
                    e.date = t.date;
                }
                for s in t.sources {
                    if !e.sources.contains(&s) {
                        e.sources.push(s);
                    }
                }
            }
            None => {
                by_hash.insert(t.info_hash.clone(), out.len());
                out.push(t);
            }
        }
    }

    out
}

/// Calcula la relevancia de cada resultado, quita los que apenas se parecen a la
/// búsqueda y ordena: primero los que contienen todas las palabras, luego por seeders.
fn rank(query: &str, list: Vec<Torrent>) -> Vec<Torrent> {
    let mut out: Vec<Torrent> = list
        .into_iter()
        .filter_map(|mut t| {
            let rel = classify::relevance(query, &t.name);
            if rel < 0.5 {
                return None;
            }
            // Relevancia en tramos de 10 %, y dentro de cada tramo, más seeders = mejor.
            // Un torrent que aparece en varias fuentes suma un poco.
            let extra = (t.sources.len() as f64 - 1.0) * 0.05;
            t.score = (rel * 10.0).floor() * 1e7 + (t.seeders as f64) * (1.0 + extra);
            Some(t)
        })
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out
}

#[tauri::command]
async fn buscar(
    app: AppHandle,
    search_id: u64,
    query: String,
    category: Category,
    settings: Settings,
) -> SearchResponse {
    let q = query.trim().to_string();
    if q.is_empty() {
        return SearchResponse { results: vec![], errors: vec![], stats: vec![], kinds: vec![] };
    }

    // Lanzamos todas las fuentes a la vez y vamos recogiendo según terminan.
    let tasks = plan(&q, category, &settings);
    let mut pending: Vec<String> = tasks.iter().map(|(n, _)| n.to_string()).collect();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    for (name, fut) in tasks {
        let tx = tx.clone();
        tauri::async_runtime::spawn(async move {
            let start = std::time::Instant::now();
            let res = fut.await;
            let _ = tx.send((name, res, start.elapsed().as_millis() as u64));
        });
    }
    drop(tx);

    let mut lists: Vec<Vec<Torrent>> = Vec::new();
    let mut errors: Vec<SourceError> = Vec::new();
    let mut stats: Vec<SourceStat> = Vec::new();
    let mut results = Vec::new();
    let mut kinds = Vec::new();

    while let Some((name, res, ms)) = rx.recv().await {
        pending.retain(|p| p != name);
        match res {
            Ok(list) => {
                stats.push(SourceStat { source: name.to_string(), ms, count: list.len(), ok: true });
                lists.push(list);
            }
            Err(message) => {
                stats.push(SourceStat { source: name.to_string(), ms, count: 0, ok: false });
                errors.push(SourceError { source: name.to_string(), message });
            }
        }
        results = rank(&q, merge(lists.clone()));
        kinds = results.iter().map(|t| classify::guess(&t.name)).collect();
        let _ = app.emit(
            "progreso",
            Progress {
                search_id,
                results: results.clone(),
                errors: errors.clone(),
                stats: stats.clone(),
                kinds: kinds.clone(),
                pending: pending.clone(),
            },
        );
    }

    SearchResponse { results, errors, stats, kinds }
}

/// Botón "Probar conexión" de Ajustes: comprueba Prowlarr o Jackett.
#[tauri::command]
async fn probar_indexador(tipo: String, url: String, key: String) -> Result<String, String> {
    match tipo.as_str() {
        "prowlarr" => sources::prowlarr::test(&url, &key).await,
        "jackett" => sources::jackett::test(&url, &key).await,
        _ => Err("tipo desconocido".into()),
    }
}

/// Abre un magnet (o un .torrent) con el programa que tenga asignado el sistema,
/// normalmente qBittorrent.
#[tauri::command]
fn abrir_enlace(app: tauri::AppHandle, link: String) -> Result<(), String> {
    let ok = link.starts_with("magnet:?")
        || link.starts_with("https://")
        || link.starts_with("http://");
    if !ok {
        return Err("enlace no permitido".into());
    }
    app.opener()
        .open_url(link, None::<&str>)
        .map_err(|e| format!("no se pudo abrir: {e}. ¿Tienes un cliente de torrents instalado?"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![buscar, abrir_enlace, probar_indexador])
        .run(tauri::generate_context!())
        .expect("error al iniciar la aplicación");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(hash: &str, seeds: u32, src: &str) -> Torrent {
        Torrent {
            name: "x".into(),
            info_hash: hash.into(),
            size: 0,
            seeders: seeds,
            leechers: 0,
            date: 0,
            sources: vec![src.into()],
            link: String::new(),
            score: 0.0,
        }
    }

    #[test]
    fn dedup_by_hash() {
        let merged = merge(vec![
            vec![t("aa", 5, "Knaben"), t("bb", 50, "Knaben")],
            vec![t("aa", 9, "apibay"), t("", 1, "apibay")],
        ]);
        assert_eq!(merged.len(), 3);
        let aa = merged.iter().find(|x| x.info_hash == "aa").unwrap();
        assert_eq!(aa.seeders, 9);
        assert_eq!(aa.sources, vec!["Knaben", "apibay"]);
    }

    #[test]
    fn ranking() {
        let mut a = t("aa", 5, "Knaben");
        a.name = "The Matrix 1999 1080p".into();
        let mut b = t("bb", 500, "Knaben");
        b.name = "Matrix Reloaded".into();
        let mut c = t("cc", 900, "Knaben");
        c.name = "Otra cosa".into();
        let r = rank("matrix 1999", vec![b, c, a]);
        // "Otra cosa" se descarta; el que tiene todas las palabras va primero.
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].info_hash, "aa");
    }
}
