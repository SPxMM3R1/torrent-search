//! 1337x, consultado directamente (además de lo que ya trae Knaben de 1337x).
//! Prueba varios espejos hasta que uno responda con la página de resultados.
//! Si todos están detrás de la comprobación anti-bots de Cloudflare, la fuente
//! falla con un aviso y el resto de fuentes siguen funcionando.

use futures::stream::{self, StreamExt};

use super::{client, describe, parse_size};
use crate::magnet;
use crate::model::{Category, Torrent};

const MIRRORS: &[&str] = &[
    "https://1337x.to",
    "https://1337x.st",
    "https://x1337x.ws",
    "https://x1337x.eu",
    "https://x1337x.se",
    "https://1337x.gd",
    "https://1337xx.to",
];

/// Páginas de resultados que se piden (20 resultados cada una).
const PAGES: u32 = 2;
/// Fichas de torrent que se descargan a la vez para sacar el info hash.
const CONCURRENCY: usize = 10;

fn category(cat: Category) -> Option<&'static str> {
    match cat {
        Category::Todo => None,
        Category::Video => Some("Movies"),
        Category::Series => Some("TV"),
        Category::Musica => Some("Music"),
        Category::Libros => Some("Other"),
        Category::Software => Some("Apps"),
        Category::Juegos => Some("Games"),
        Category::Anime => Some("Anime"),
        Category::Otros => Some("Other"),
    }
}

/// Codifica la búsqueda para ir dentro de la ruta de la URL.
fn path_encode(q: &str) -> String {
    let mut out = String::new();
    for b in q.trim().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' => out.push(b as char),
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn search_url(base: &str, query: &str, cat: Category, page: u32) -> String {
    let q = path_encode(query);
    match category(cat) {
        Some(c) => format!("{base}/sort-category-search/{q}/{c}/seeders/desc/{page}/"),
        None => format!("{base}/sort-search/{q}/seeders/desc/{page}/"),
    }
}

async fn fetch(url: &str) -> Result<String, String> {
    let resp = client().get(url).send().await.map_err(describe)?;
    let status = resp.status();
    let body = resp.text().await.map_err(describe)?;
    if body.contains("cf-chl") || body.contains("Just a moment...") {
        return Err("Cloudflare".into());
    }
    if !status.is_success() {
        return Err(format!("HTTP {status}"));
    }
    Ok(body)
}

/// Una fila de la tabla de resultados, antes de saber el hash.
#[derive(Debug, PartialEq)]
struct Row {
    path: String,
    name: String,
    seeders: u32,
    leechers: u32,
    size: u64,
}

/// Saca el texto de la primera celda `<td class="...{class}...">` de una fila.
fn cell<'a>(row: &'a str, class: &str) -> Option<&'a str> {
    let i = row.find(&format!("class=\"{class}"))?;
    let rest = &row[i..];
    let start = rest.find('>')? + 1;
    let end = rest.find("</td>")?;
    Some(&rest[start..end])
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    super::xml_unescape(out.trim())
}

fn parse_list(html: &str) -> Vec<Row> {
    html.split("<tr>")
        .skip(1)
        .filter_map(|row| {
            let name_cell = cell(row, "coll-1")?;
            // El segundo enlace de la celda es el del torrent (/torrent/ID/slug/).
            let a = name_cell.find("href=\"/torrent/")?;
            let href = &name_cell[a + 6..];
            let path = &href[..href.find('"')?];
            let after = &href[href.find('>')? + 1..];
            let name = strip_tags(&after[..after.find("</a>")?]);
            // En la celda del tamaño hay un <span> extra con los seeders: lo quitamos.
            let size_cell = cell(row, "coll-4")?;
            let size_txt = &size_cell[..size_cell.find('<').unwrap_or(size_cell.len())];
            Some(Row {
                path: path.to_string(),
                name,
                seeders: strip_tags(cell(row, "coll-2")?).parse().unwrap_or(0),
                leechers: strip_tags(cell(row, "coll-3")?).parse().unwrap_or(0),
                size: parse_size(size_txt),
            })
        })
        .collect()
}

/// Busca el info hash en la ficha del torrent (enlace magnet o caja "infohash").
fn parse_hash(html: &str) -> String {
    if let Some(i) = html.find("magnet:?xt=urn:btih:") {
        let h = magnet::hash_from_magnet(&html[i..html[i..].find('"').map_or(html.len(), |e| i + e)]);
        if !h.is_empty() {
            return h;
        }
    }
    if let Some(i) = html.find("infohash-box") {
        let rest = &html[i..];
        if let Some(s) = rest.find("<span>") {
            let rest = &rest[s + 6..];
            if let Some(e) = rest.find("</span>") {
                return magnet::normalize_hash(&rest[..e]);
            }
        }
    }
    String::new()
}

pub async fn search(query: &str, cat: Category) -> Result<Vec<Torrent>, String> {
    // 1. Probamos todos los espejos a la vez y nos quedamos con el primero que
    //    devuelva una página de resultados de verdad.
    let attempts = MIRRORS.iter().map(|base| {
        Box::pin(async move {
            let html = fetch(&search_url(base, query, cat, 1)).await?;
            if html.contains("coll-1") || html.contains("No results were returned") {
                Ok((*base, html))
            } else {
                Err("página inesperada".to_string())
            }
        })
    });
    let (base, first) = match futures::future::select_ok(attempts).await {
        Ok(((base, html), _)) => (base, html),
        Err(e) if e == "Cloudflare" => {
            return Err("los espejos piden la verificación anti-bots de Cloudflare (los resultados de 1337x siguen llegando a través de Knaben)".into())
        }
        Err(e) => return Err(format!("ningún espejo respondió ({e})")),
    };

    // 2. Páginas siguientes.
    let mut rows = parse_list(&first);
    if rows.len() >= 20 {
        for page in 2..=PAGES {
            match fetch(&search_url(base, query, cat, page)).await {
                Ok(html) => {
                    let more = parse_list(&html);
                    let n = more.len();
                    rows.extend(more);
                    if n < 20 {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    }

    // 3. Fichas en paralelo para sacar el hash de cada torrent.
    let torrents = stream::iter(rows)
        .map(|r| async move {
            let html = fetch(&format!("{base}{}", r.path)).await.ok()?;
            let hash = parse_hash(&html);
            if hash.is_empty() {
                return None;
            }
            Some(Torrent {
                link: magnet::build(&hash, &r.name),
                info_hash: hash,
                size: r.size,
                seeders: r.seeders,
                leechers: r.leechers,
                date: 0,
                sources: vec!["1337x".into()],
                name: r.name,
                score: 0.0,
            })
        })
        .buffer_unordered(CONCURRENCY)
        .filter_map(|t| async move { t })
        .collect::<Vec<_>>()
        .await;

    Ok(torrents)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"<table><tbody><tr>
<td class="coll-1 name"><a href="/sub/42/0/" class="icon"><i class="flaticon-hd"></i></a><a href="/torrent/5761234/Oppenheimer-2023-1080p-WEBRip/">Oppenheimer.2023.1080p.WEBRip</a></td>
<td class="coll-2 seeds">1520</td>
<td class="coll-3 leeches">310</td>
<td class="coll-date">Nov. 21st '23</td>
<td class="coll-4 size mob-uploader">2.9 GB<span class="seeds">1520</span></td>
<td class="coll-5 uploader"><a href="/user/x/">x</a></td>
</tr></tbody></table>"#;

    #[test]
    fn lista() {
        let r = parse_list(LIST);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].path, "/torrent/5761234/Oppenheimer-2023-1080p-WEBRip/");
        assert_eq!(r[0].name, "Oppenheimer.2023.1080p.WEBRip");
        assert_eq!(r[0].seeders, 1520);
        assert_eq!(r[0].leechers, 310);
        assert_eq!(r[0].size, parse_size("2.9 GB"));
    }

    #[test]
    fn hash() {
        let html = r#"<a href="magnet:?xt=urn:btih:C9E15763F722F23E98A29DECDFAE341B98D53056&dn=x">Magnet</a>"#;
        assert_eq!(parse_hash(html), "c9e15763f722f23e98a29decdfae341b98d53056");
        let html2 = r#"<div class="infohash-box"><p>Infohash : <span>C9E15763F722F23E98A29DECDFAE341B98D53056</span></p></div>"#;
        assert_eq!(parse_hash(html2), "c9e15763f722f23e98a29decdfae341b98d53056");
    }

    #[test]
    fn urls() {
        assert_eq!(
            search_url("https://1337x.to", "la casa", Category::Series, 2),
            "https://1337x.to/sort-category-search/la%20casa/TV/seeders/desc/2/"
        );
    }
}
