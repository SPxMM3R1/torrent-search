//! TorrentGalaxy (torrentgalaxy.one), sin registro. Comparte base de datos con
//! TheRARBG, así que cubre también ese clon de RARBG. La lista de resultados ya
//! trae el magnet, el tamaño, los seeders y la fecha: no hace falta abrir fichas.
//! GET /get-posts/keywords:texto[:category:Movies]:order:-se/?page=N

use super::{client, describe, parse_size, xml_unescape};
use crate::magnet;
use crate::model::{Category, Torrent};

const MIRRORS: &[&str] = &["https://torrentgalaxy.one"];
/// Páginas que se piden (50 resultados cada una).
const PAGES: u32 = 2;

fn category(cat: Category) -> Option<&'static str> {
    match cat {
        Category::Todo => None,
        Category::Video => Some("Movies"),
        Category::Series => Some("TV"),
        Category::Musica => Some("Music"),
        Category::Libros => Some("Books"),
        Category::Software => Some("Apps"),
        Category::Juegos => Some("Games"),
        Category::Anime => Some("Anime"),
        Category::Otros => Some("Other"),
    }
}

/// La búsqueda va dentro de la ruta; ":" y "/" separan filtros, así que se quitan.
fn path_encode(q: &str) -> String {
    let mut out = String::new();
    for b in q.trim().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' => out.push(b as char),
            b' ' | b':' | b'/' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn search_url(base: &str, query: &str, cat: Category, page: u32) -> String {
    let c = category(cat).map(|c| format!(":category:{c}")).unwrap_or_default();
    format!("{base}/get-posts/keywords:{}{c}:order:-se/?page={page}", path_encode(query))
}

async fn fetch(url: &str) -> Result<String, String> {
    let resp = client().get(url).send().await.map_err(describe)?;
    let status = resp.status();
    let body = resp.text().await.map_err(describe)?;
    if body.contains("cf-chl") || body.contains("Just a moment...") {
        return Err("pide la verificación anti-bots de Cloudflare".into());
    }
    if !status.is_success() {
        return Err(format!("error HTTP {status}"));
    }
    Ok(body)
}

/// Texto entre `start` y `end`, a partir de la primera aparición de `start`.
fn between<'a>(s: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let i = s.find(start)? + start.len();
    let rest = &s[i..];
    Some(&rest[..rest.find(end)?])
}

/// "25/04/26 13:41" (día/mes/año) a segundos Unix.
fn parse_date(s: &str) -> i64 {
    let s = s.trim();
    let (Some(d), Some(m), Some(y)) = (s.get(0..2), s.get(3..5), s.get(6..8)) else {
        return 0;
    };
    let time = s.get(9..14).unwrap_or("00:00");
    super::parse_iso_date(&format!("20{y}-{m}-{d}T{time}:00Z"))
}

fn parse(html: &str) -> Vec<Torrent> {
    html.split("class=\"tgxtablerow")
        .skip(1)
        .filter_map(|row| {
            let link = between(row, "href=\"magnet:", "\"")?;
            let hash = magnet::hash_from_magnet(&xml_unescape(&format!("magnet:{link}")));
            if hash.is_empty() {
                return None;
            }
            // Ojo: también hay un data-href="/post-detail/...", por eso el espacio delante.
            let detail = row.find(" href=\"/post-detail/")?;
            // El título va en el atributo title="..." del enlace a la ficha.
            let before = &row[..detail];
            let name = match before.rfind("title=\"") {
                Some(t) => between(&before[t..], "title=\"", "\"")?,
                None => between(&row[detail..], ">", "<")?,
            };
            let name = xml_unescape(name);
            let name = name.replace("&nbsp;", " ");
            let size = between(row, "border-radius:4px;\">", "</span>").map(|s| parse_size(&s.replace("&nbsp;", " "))).unwrap_or(0);
            let health = between(row, "title=\"Seeders/Leechers\">", "</span>").unwrap_or("");
            let nums: Vec<u32> = health
                .split("<b>")
                .skip(1)
                .filter_map(|p| p.split("</b>").next()?.trim().parse().ok())
                .collect();
            Some(Torrent {
                link: magnet::build(&hash, &name),
                info_hash: hash,
                size,
                seeders: nums.first().copied().unwrap_or(0),
                leechers: nums.get(1).copied().unwrap_or(0),
                date: between(row, "class=\"added-date\">", "<").map(parse_date).unwrap_or(0),
                sources: vec!["TorrentGalaxy".into()],
                name,
                score: 0.0,
            })
        })
        .collect()
}

pub async fn search(query: &str, cat: Category) -> Result<Vec<Torrent>, String> {
    // Primer espejo que responda con una página de resultados.
    let attempts = MIRRORS.iter().map(|base| {
        Box::pin(async move {
            let html = fetch(&search_url(base, query, cat, 1)).await?;
            if html.contains("tgxtable") {
                Ok((*base, html))
            } else {
                Err("página inesperada".to_string())
            }
        })
    });
    let (base, first) = futures::future::select_ok(attempts)
        .await
        .map(|(ok, _)| ok)
        .map_err(|e| format!("ningún espejo respondió ({e})"))?;

    let mut out = parse(&first);
    if out.len() >= 50 {
        for page in 2..=PAGES {
            let Ok(html) = fetch(&search_url(base, query, cat, page)).await else { break };
            let more = parse(&html);
            let n = more.len();
            out.extend(more);
            if n < 50 {
                break;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: &str = r##"<div class="tgxtablerow txlight" data-poster="x.jpg">
<div class="tgxtablecell shrink rounded txlight"><a href="/get-posts/category:Movies:time:10D"><small>Movies</small></a></div>
<div class="tgxtablecell clickable-row click textshadow rounded txlight" data-href="/post-detail/8a84cc/oppenheimer/" style="word-break:break-all;">
<div><a class="txlight" title="Oppenheimer (2023) [1080p] [BluRay] [5.1]" href="/post-detail/8a84cc/oppenheimer-2023-1080p-bluray-5-1/"><span src="torrent"><b>Oppenheimer (2023) [1080p] [BluRay] [5.1]</b></span></a></div></div>
<div class="tgxtablecell"><a href="http://itorrents.org/torrent/EC34C231DDE3E92D8D26A17C223152C8541295AA.torrent?title=x" rel="nofollow">t</a><a href="magnet:?xt=urn:btih:EC34C231DDE3E92D8D26A17C223152C8541295AA&amp;dn=Oppenheimer&amp;tr=udp%3A%2F%2Ftracker.opentrackr.org%3A1337%2Fannounce" rel="nofollow" role="button">m</a></div>
<div class="tgxtablecell collapsehide rounded txlight" style="text-align:right;"><span class="badge badge-secondary txlight" style="border-radius:4px;">3.3&nbsp;GB</span></div>
<div class="tgxtablecell collapsehide rounded txlight"><span title="Seeders/Leechers">[<font color="green"><b>584</b></font>/<font color="#ff0000"><b>64</b></font>]</span></div>
<div class="tgxtablecell collapsehide rounded txlight" style="text-align:right"><small class="added-date">25/04/26 13:41</small></div>
</div>"##;

    #[test]
    fn fila() {
        let r = parse(ROW);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].name, "Oppenheimer (2023) [1080p] [BluRay] [5.1]");
        assert_eq!(r[0].info_hash, "ec34c231dde3e92d8d26a17c223152c8541295aa");
        assert_eq!(r[0].seeders, 584);
        assert_eq!(r[0].leechers, 64);
        assert_eq!(r[0].size, parse_size("3.3 GB"));
        assert_eq!(r[0].date, super::super::parse_iso_date("2026-04-25T13:41:00Z"));
    }

    #[test]
    fn urls() {
        assert_eq!(
            search_url("https://torrentgalaxy.one", "la casa: 2", Category::Series, 2),
            "https://torrentgalaxy.one/get-posts/keywords:la%20casa%20%202:category:TV:order:-se/?page=2"
        );
    }
}
