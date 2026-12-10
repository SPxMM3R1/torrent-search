//! Nyaa (nyaa.si): el mayor índice de anime, también música y manga asiáticos.
//! Usa el RSS: GET https://nyaa.si/?page=rss&q=texto&c=1_0&f=0&s=seeders&o=desc

use super::{client, describe, parse_rfc2822, parse_size, xml_tag, xml_unescape};
use crate::magnet;
use crate::model::{Category, Torrent};

const URL: &str = "https://nyaa.si/";

/// Categorías de Nyaa. `None` si no tiene sentido buscar ahí.
fn category(cat: Category) -> Option<&'static str> {
    match cat {
        Category::Todo => Some("0_0"),
        Category::Anime => Some("1_0"),
        Category::Musica => Some("2_0"),
        Category::Libros => Some("3_0"),
        Category::Software => Some("6_0"),
        _ => None,
    }
}

pub fn supports(cat: Category) -> bool {
    category(cat).is_some()
}

pub async fn search(query: &str, cat: Category) -> Result<Vec<Torrent>, String> {
    let Some(c) = category(cat) else {
        return Ok(vec![]);
    };
    let xml = client()
        .get(URL)
        .query(&[("page", "rss"), ("q", query), ("c", c), ("f", "0"), ("s", "seeders"), ("o", "desc")])
        .send()
        .await
        .map_err(describe)?
        .error_for_status()
        .map_err(describe)?
        .text()
        .await
        .map_err(describe)?;

    Ok(parse(&xml))
}

fn parse(xml: &str) -> Vec<Torrent> {
    xml.split("<item>")
        .skip(1)
        .filter_map(|item| {
            let name = xml_unescape(xml_tag(item, "title")?);
            let hash = magnet::normalize_hash(xml_tag(item, "nyaa:infoHash")?);
            if hash.is_empty() {
                return None;
            }
            let num = |t: &str| xml_tag(item, t).and_then(|v| v.parse().ok()).unwrap_or(0);
            Some(Torrent {
                link: magnet::build(&hash, &name),
                info_hash: hash,
                size: xml_tag(item, "nyaa:size").map(parse_size).unwrap_or(0),
                seeders: num("nyaa:seeders"),
                leechers: num("nyaa:leechers"),
                date: xml_tag(item, "pubDate").map(parse_rfc2822).unwrap_or(0),
                sources: vec!["Nyaa".into()],
                name,
                score: 0.0,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn parse_rss() {
        let xml = r#"<rss><channel><item>
            <title>[SubsPlease] Frieren - 01 (1080p) [ABCD].mkv</title>
            <link>https://nyaa.si/download/1.torrent</link>
            <pubDate>Fri, 01 Mar 2024 00:00:00 -0000</pubDate>
            <nyaa:seeders>120</nyaa:seeders>
            <nyaa:leechers>4</nyaa:leechers>
            <nyaa:infoHash>c9e15763f722f23e98a29decdfae341b98d53056</nyaa:infoHash>
            <nyaa:size>1.4 GiB</nyaa:size>
        </item></channel></rss>"#;
        let r = super::parse(xml);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].seeders, 120);
        assert_eq!(r[0].date, 1709251200);
        assert!(r[0].size > 1_400_000_000);
    }
}
