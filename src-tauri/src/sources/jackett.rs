//! Jackett (opcional): igual que Prowlarr, es un programa que instalas tú y que
//! busca en cientos de sitios. Solo hace falta su URL y su API key.
//! GET {url}/api/v2.0/indexers/all/results?apikey=...&Query=...&Category[]=N

use serde::Deserialize;

use super::{base_url, client, describe, parse_iso_date};
use crate::magnet;
use crate::model::{Category, Torrent};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Resp {
    #[serde(default)]
    results: Vec<Item>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Item {
    title: String,
    #[serde(default)]
    tracker: Option<String>,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    seeders: Option<u32>,
    /// En Jackett "Peers" son seeders + leechers.
    #[serde(default)]
    peers: Option<u32>,
    #[serde(default)]
    publish_date: Option<String>,
    #[serde(default)]
    info_hash: Option<String>,
    #[serde(default)]
    magnet_uri: Option<String>,
    #[serde(default)]
    link: Option<String>,
}

pub async fn search(url: &str, api_key: &str, query: &str, cat: Category) -> Result<Vec<Torrent>, String> {
    let base = base_url(url, api_key)?;
    let mut params: Vec<(&str, String)> = vec![("apikey", api_key.trim().to_string()), ("Query", query.to_string())];
    for c in super::prowlarr::categories(cat) {
        params.push(("Category[]", c.to_string()));
    }
    let resp: Resp = client()
        .get(format!("{base}/api/v2.0/indexers/all/results"))
        .query(&params)
        .timeout(std::time::Duration::from_secs(40))
        .send()
        .await
        .map_err(describe)?
        .error_for_status()
        .map_err(super::describe_indexer)?
        .json()
        .await
        .map_err(|e| format!("respuesta no válida: {e}"))?;

    Ok(resp.results.into_iter().filter_map(convert).collect())
}

fn convert(it: Item) -> Option<Torrent> {
    let mut hash = it.info_hash.as_deref().map(magnet::normalize_hash).unwrap_or_default();
    if hash.is_empty() {
        hash = it.magnet_uri.as_deref().map(magnet::hash_from_magnet).unwrap_or_default();
    }
    let link = if !hash.is_empty() {
        magnet::build(&hash, &it.title)
    } else {
        it.magnet_uri.clone().or(it.link.clone())?
    };
    let seeders = it.seeders.unwrap_or(0);
    let source = match &it.tracker {
        Some(t) if !t.is_empty() => format!("Jackett ({t})"),
        _ => "Jackett".into(),
    };
    Some(Torrent {
        link,
        name: it.title,
        info_hash: hash,
        size: it.size.unwrap_or(0),
        seeders,
        leechers: it.peers.unwrap_or(0).saturating_sub(seeders),
        date: it.publish_date.as_deref().map(parse_iso_date).unwrap_or(0),
        score: 0.0,
        sources: vec![source],
    })
}

/// Comprueba la conexión y cuenta los indexadores configurados.
pub async fn test(url: &str, api_key: &str) -> Result<String, String> {
    let base = base_url(url, api_key)?;
    let xml = client()
        .get(format!("{base}/api/v2.0/indexers/all/results/torznab/api"))
        .query(&[("apikey", api_key.trim()), ("t", "indexers"), ("configured", "true")])
        .send()
        .await
        .map_err(describe)?
        .error_for_status()
        .map_err(super::describe_indexer)?
        .text()
        .await
        .map_err(describe)?;
    if xml.contains("<error") {
        return Err("Jackett rechazó la API key".into());
    }
    let n = xml.matches("<indexer ").count();
    Ok(match n {
        0 => "Conectado, pero no tienes indexadores configurados en Jackett.".into(),
        1 => "Conectado: 1 indexador configurado.".into(),
        n => format!("Conectado: {n} indexadores configurados."),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn json() {
        let j = r#"{"Results":[{"Tracker":"EZTV","Title":"Show S01E01 1080p","Size":1000,"Seeders":10,"Peers":15,
            "PublishDate":"2024-03-01T00:00:00","InfoHash":"C9E15763F722F23E98A29DECDFAE341B98D53056","MagnetUri":null,"Link":"http://x"}],
            "Indexers":[]}"#;
        let r: super::Resp = serde_json::from_str(j).unwrap();
        let t: Vec<_> = r.results.into_iter().filter_map(super::convert).collect();
        assert_eq!(t[0].leechers, 5);
        assert_eq!(t[0].sources, vec!["Jackett (EZTV)"]);
        assert_eq!(t[0].info_hash, "c9e15763f722f23e98a29decdfae341b98d53056");
        assert_eq!(t[0].date, 1709251200);
    }
}
