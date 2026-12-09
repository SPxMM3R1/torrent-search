//! Núcleo de la app: recibe la búsqueda desde la interfaz, consulta todas las
//! fuentes a la vez, une los resultados y quita duplicados por info hash.

mod magnet;
mod model;
mod sources;

use std::collections::HashMap;

use model::{Category, SearchResponse, Settings, SourceError, Torrent};
use tauri_plugin_opener::OpenerExt;

type SourceResult = (&'static str, Result<Vec<Torrent>, String>);

async fn run_if(
    name: &'static str,
    enabled: bool,
    fut: impl std::future::Future<Output = Result<Vec<Torrent>, String>>,
) -> Option<SourceResult> {
    if enabled {
        Some((name, fut.await))
    } else {
        None
    }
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

    out.sort_by_key(|t| std::cmp::Reverse(t.seeders));
    out
}

#[tauri::command]
async fn buscar(query: String, category: Category, settings: Settings) -> SearchResponse {
    let q = query.trim();
    if q.is_empty() {
        return SearchResponse { results: vec![], errors: vec![] };
    }

    let (a, b, c, d) = tokio::join!(
        run_if("Knaben", settings.knaben, sources::knaben::search(q, category)),
        run_if("apibay", settings.apibay, sources::apibay::search(q, category)),
        run_if("Internet Archive", settings.archive, sources::archive::search(q, category)),
        run_if(
            "Prowlarr",
            settings.prowlarr,
            sources::prowlarr::search(&settings.prowlarr_url, &settings.prowlarr_key, q, category)
        ),
    );

    let mut lists = Vec::new();
    let mut errors = Vec::new();
    for (name, res) in [a, b, c, d].into_iter().flatten() {
        match res {
            Ok(list) => lists.push(list),
            Err(message) => errors.push(SourceError { source: name.to_string(), message }),
        }
    }

    SearchResponse { results: merge(lists), errors }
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
        .invoke_handler(tauri::generate_handler![buscar, abrir_enlace])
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
        }
    }

    #[test]
    fn dedup_by_hash() {
        let merged = merge(vec![
            vec![t("aa", 5, "Knaben"), t("bb", 50, "Knaben")],
            vec![t("aa", 9, "apibay"), t("", 1, "apibay")],
        ]);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].info_hash, "bb");
        let aa = merged.iter().find(|x| x.info_hash == "aa").unwrap();
        assert_eq!(aa.seeders, 9);
        assert_eq!(aa.sources, vec!["Knaben", "apibay"]);
    }
}
