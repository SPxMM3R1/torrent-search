//! BT4G (bt4gprx.com): buscador de la red DHT, sin registro. Encuentra torrents
//! que no están en ningún índice, pero su RSS no da seeders (salen a 0 salvo que
//! otra fuente tenga el mismo torrent, y entonces se usan los de esa fuente).
//! GET https://bt4gprx.com/search?q=texto&page=rss&orderby=seeders
//! Cada <description> es "nombre<br>1.54GB<br>Tipo<br>hash".

use super::{client, describe, parse_size, xml_tag, xml_unescape};
use crate::classify;
use crate::magnet;
use crate::model::{Category, Torrent};

const URL: &str = "https://bt4gprx.com/search";

/// Tipo que da BT4G ("Movie", "Audio", "Doc", "App", "Archive file"...) frente al pedido.
fn matches(cat: Category, kind: &str, name: &str) -> bool {
    let k = kind.to_ascii_lowercase();
    match cat {
        Category::Todo => true,
        Category::Video | Category::Series | Category::Anime => {
            (k.contains("movie") || k.contains("video")) && classify::matches(cat, name)
        }
        Category::Musica => k.contains("audio") || k.contains("music"),
        Category::Libros => k.contains("doc") || k.contains("book"),
        _ => classify::matches(cat, name),
    }
}

pub async fn search(query: &str, cat: Category) -> Result<Vec<Torrent>, String> {
    let resp = client()
        .get(URL)
        .query(&[("q", query), ("page", "rss"), ("orderby", "seeders")])
        .send()
        .await
        .map_err(describe)?;
    let status = resp.status();
    let xml = resp.text().await.map_err(describe)?;
    if xml.contains("cf-chl") || xml.contains("Just a moment...") {
        return Err("pide la verificación anti-bots de Cloudflare".into());
    }
    // Sin resultados, BT4G responde 404.
    if status.as_u16() == 404 {
        return Ok(vec![]);
    }
    if !status.is_success() {
        return Err(format!("error HTTP {status}"));
    }
    Ok(parse(&xml, cat))
}

fn parse(xml: &str, cat: Category) -> Vec<Torrent> {
    xml.split("<item>")
        .skip(1)
        .filter_map(|item| {
            let name = xml_unescape(xml_tag(item, "title")?);
            let link = xml_unescape(xml_tag(item, "link").unwrap_or(""));
            let desc = xml_tag(item, "description").unwrap_or("");
            let parts: Vec<&str> = desc.split("<br>").collect();
            let mut hash = magnet::hash_from_magnet(&link);
            if hash.is_empty() {
                hash = parts.get(3).map(|h| magnet::normalize_hash(h)).unwrap_or_default();
            }
            if hash.is_empty() || !matches(cat, parts.get(2).copied().unwrap_or(""), &name) {
                return None;
            }
            Some(Torrent {
                link: magnet::build(&hash, &name),
                info_hash: hash,
                size: parts.get(1).map(|s| parse_size(s)).unwrap_or(0),
                seeders: 0,
                leechers: 0,
                // La fecha del RSS es la de la consulta, no la del torrent: no sirve.
                date: 0,
                sources: vec!["BT4G".into()],
                name,
                score: 0.0,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<rss version="2.0"><channel><title>BT4G</title><item><title>ubuntu-16.04.5-desktop-amd64.iso</title><link>magnet:?xt=urn:btih:8e949d59a47a540dfd0b7595140bfbbf6722da65&amp;dn=ubuntu&amp;tr=udp%3A%2F%2Ftracker.opentrackr.org%3A1337%2Fannounce</link><guid isPermaLink="true">https://bt4gprx.com/magnet/x</guid><pubDate>Wed,9 Dec 2026 23:23:34 -0000</pubDate><description><![CDATA[ubuntu-16.04.5-desktop-amd64.iso<br>1.54GB<br>Archive file<br>8e949d59a47a540dfd0b7595140bfbbf6722da65]]></description></item></channel></rss>"#;

    #[test]
    fn rss() {
        let r = parse(XML, Category::Todo);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].info_hash, "8e949d59a47a540dfd0b7595140bfbbf6722da65");
        assert_eq!(r[0].size, parse_size("1.54GB"));
        assert_eq!(parse(XML, Category::Musica).len(), 0);
    }
}
