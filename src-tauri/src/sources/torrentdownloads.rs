//! Torrent Downloads (torrentdownloads.pro), sin registro. Su RSS de búsqueda ya
//! trae info hash, tamaño en bytes, seeders, leechers y categoría.
//! GET https://www.torrentdownloads.pro/rss.xml?type=search&search=texto

use super::{client, describe, parse_rfc2822, xml_tag, xml_unescape};
use crate::classify;
use crate::magnet;
use crate::model::{Category, Torrent};

const URL: &str = "https://www.torrentdownloads.pro/rss.xml";

/// ¿Encaja la categoría que da el sitio ("Movies", "TV Shows"...) con el tipo pedido?
/// Si la categoría no se reconoce, se decide por el nombre.
fn matches(cat: Category, site_cat: &str, name: &str) -> bool {
    let c = site_cat.to_ascii_lowercase();
    let guess = if c.contains("movie") {
        Some(Category::Video)
    } else if c.contains("tv") {
        Some(Category::Series)
    } else if c.contains("music") {
        Some(Category::Musica)
    } else if c.contains("book") {
        Some(Category::Libros)
    } else if c.contains("software") || c.contains("app") {
        Some(Category::Software)
    } else if c.contains("game") {
        Some(Category::Juegos)
    } else if c.contains("anime") {
        Some(Category::Anime)
    } else {
        None
    };
    match (cat, guess) {
        (Category::Todo, _) => true,
        (_, None) => classify::matches(cat, name),
        (Category::Anime, Some(Category::Video | Category::Series)) => classify::matches(cat, name),
        (c, Some(g)) => c == g,
    }
}

pub async fn search(query: &str, cat: Category) -> Result<Vec<Torrent>, String> {
    let xml = client()
        .get(URL)
        .query(&[("type", "search"), ("search", query)])
        .send()
        .await
        .map_err(describe)?
        .error_for_status()
        .map_err(describe)?
        .text()
        .await
        .map_err(describe)?;
    Ok(parse(&xml, cat))
}

fn parse(xml: &str, cat: Category) -> Vec<Torrent> {
    xml.split("<item>")
        .skip(1)
        .filter_map(|item| {
            let name = xml_unescape(xml_tag(item, "title")?);
            let hash = magnet::normalize_hash(xml_tag(item, "info_hash")?);
            if hash.is_empty() || !matches(cat, xml_tag(item, "category").unwrap_or(""), &name) {
                return None;
            }
            let num = |t: &str| xml_tag(item, t).and_then(|v| v.trim().parse().ok());
            Some(Torrent {
                link: magnet::build(&hash, &name),
                info_hash: hash,
                size: num("size").unwrap_or(0),
                seeders: num("seeders").unwrap_or(0) as u32,
                leechers: num("leechers").unwrap_or(0) as u32,
                date: xml_tag(item, "pubDate").map(parse_rfc2822).unwrap_or(0),
                sources: vec!["TorrentDownloads".into()],
                name,
                score: 0.0,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<rss><channel><item>
        <title>Oppenheimer 2023 1080p BluRay DD5 1 x264-GalaxyRG[TGx]</title>
        <pubDate>Thu, 09 Nov 2023 01:30:23 +0100</pubDate>
        <category><![CDATA[Movies]]></category>
        <link>/torrent/1704487506/Oppenheimer</link>
        <description></description>
        <size>2166271375</size>
        <seeders>877</seeders>
        <leechers>115</leechers>
        <info_hash>491aa0e19cbdb03b100961db82315c08643a6139</info_hash>
    </item></channel></rss>"#;

    #[test]
    fn rss() {
        let r = parse(XML, Category::Todo);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].seeders, 877);
        assert_eq!(r[0].leechers, 115);
        assert_eq!(r[0].size, 2166271375);
        assert_eq!(r[0].info_hash, "491aa0e19cbdb03b100961db82315c08643a6139");
        assert!(r[0].date > 1_699_000_000);
        assert_eq!(parse(XML, Category::Video).len(), 1);
        assert_eq!(parse(XML, Category::Musica).len(), 0);
    }
}
