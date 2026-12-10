//! Fuentes de búsqueda. Cada una traduce la categoría a su propio sistema
//! y devuelve resultados ya normalizados.

pub mod animetosho;
pub mod apibay;
pub mod archive;
pub mod bt4g;
pub mod jackett;
pub mod knaben;
pub mod nyaa;
pub mod prowlarr;
pub mod torrentdownloads;
pub mod torrentgalaxy;
pub mod torrentscsv;
pub mod x1337;
pub mod yts;

use std::sync::OnceLock;
use std::time::Duration;

pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) torrent-search/0.2";

/// Un único cliente HTTP para toda la app: reutiliza conexiones entre búsquedas.
pub fn client() -> reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .user_agent(USER_AGENT)
                .timeout(Duration::from_secs(20))
                .connect_timeout(Duration::from_secs(8))
                .build()
                .expect("no se pudo crear el cliente HTTP")
        })
        .clone()
}

/// Descarga una URL y la interpreta como JSON, con mensajes de error legibles.
pub async fn get_json<T: serde::de::DeserializeOwned>(req: reqwest::RequestBuilder) -> Result<T, String> {
    let resp = req.send().await.map_err(describe)?;
    let resp = resp.error_for_status().map_err(describe)?;
    let text = resp.text().await.map_err(describe)?;
    serde_json::from_str(&text).map_err(|e| format!("respuesta no válida: {e}"))
}

pub fn describe(e: reqwest::Error) -> String {
    if e.is_timeout() {
        "no respondió a tiempo".into()
    } else if e.is_connect() {
        "no se pudo conectar (¿bloqueada por tu proveedor?)".into()
    } else if let Some(s) = e.status() {
        format!("error HTTP {s}")
    } else {
        e.to_string()
    }
}

/// Errores típicos de Prowlarr/Jackett, explicados.
pub fn describe_indexer(e: reqwest::Error) -> String {
    match e.status().map(|s| s.as_u16()) {
        Some(401) | Some(403) => "la API key no es correcta".into(),
        Some(404) => "no se encontró la API en esa URL (revisa el puerto)".into(),
        _ => describe(e),
    }
}

/// Valida la URL y la API key de Prowlarr/Jackett. Acepta "localhost:9696"
/// sin "http://" y quita la barra final.
pub fn base_url(url: &str, api_key: &str) -> Result<String, String> {
    let url = url.trim().trim_end_matches('/');
    if url.is_empty() || api_key.trim().is_empty() {
        return Err("falta la URL o la API key en Ajustes".into());
    }
    Ok(if url.starts_with("http://") || url.starts_with("https://") {
        url.to_string()
    } else {
        format!("http://{url}")
    })
}

/// Convierte "1.4 GiB", "700 MB", "12.3 KiB" a bytes.
pub fn parse_size(s: &str) -> u64 {
    let s = s.trim();
    let split = s.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(s.len());
    let num: f64 = s[..split].trim().replace(',', ".").parse().unwrap_or(0.0);
    let unit = s[split..].trim().to_ascii_lowercase();
    let mult: f64 = match unit.chars().next() {
        Some('k') => 1024.0,
        Some('m') => 1024.0_f64.powi(2),
        Some('g') => 1024.0_f64.powi(3),
        Some('t') => 1024.0_f64.powi(4),
        _ => 1.0,
    };
    (num * mult) as u64
}

/// Extrae el texto de la primera etiqueta `<tag>...</tag>` dentro de `xml`.
pub fn xml_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}");
    let start = xml.find(&open)?;
    let after = &xml[start + open.len()..];
    let gt = after.find('>')?;
    // Etiqueta vacía tipo <tag/>.
    if after[..gt].ends_with('/') {
        return Some("");
    }
    let body = &after[gt + 1..];
    let end = body.find(&format!("</{tag}>"))?;
    let mut v = body[..end].trim();
    if let Some(inner) = v.strip_prefix("<![CDATA[").and_then(|x| x.strip_suffix("]]>")) {
        v = inner;
    }
    Some(v)
}

/// Decodifica las entidades XML más comunes.
pub fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Convierte una fecha RFC 2822 ("Tue, 03 Dec 2024 10:20:30 -0000") a segundos Unix.
pub fn parse_rfc2822(s: &str) -> i64 {
    let parts: Vec<&str> = s.split_whitespace().collect();
    // [día_semana,] día mes año hh:mm:ss zona
    let p: Vec<&str> = if parts.first().is_some_and(|x| x.ends_with(',')) {
        parts[1..].to_vec()
    } else {
        parts
    };
    if p.len() < 4 {
        return 0;
    }
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let Some(m) = MONTHS.iter().position(|x| p[1].to_ascii_lowercase().starts_with(x)) else {
        return 0;
    };
    let zone = p.get(4).copied().unwrap_or("+0000");
    let zone = if zone.len() == 5 { format!("{}{}:{}", &zone[..1], &zone[1..3], &zone[3..]) } else { "Z".into() };
    let iso = format!("{}-{:02}-{:0>2}T{}{}", p[2], m + 1, p[0], p[3], zone);
    parse_iso_date(&iso)
}

/// Convierte una fecha ISO 8601 ("2024-05-01T12:30:00Z", "2024-05-01 12:30:00",
/// "2024-05-01T12:30:00+02:00") a segundos Unix. Devuelve 0 si no la entiende.
pub fn parse_iso_date(s: &str) -> i64 {
    let s = s.trim();
    let num = |a: usize, b: usize| -> Option<i64> { s.get(a..b)?.parse().ok() };
    let (Some(y), Some(mo), Some(d)) = (num(0, 4), num(5, 7), num(8, 10)) else {
        return 0;
    };
    let h = num(11, 13).unwrap_or(0);
    let mi = num(14, 16).unwrap_or(0);
    let se = num(17, 19).unwrap_or(0);

    // Desplazamiento de zona horaria, si lo hay (+HH:MM / -HH:MM).
    let mut offset = 0;
    if let Some(tail) = s.get(19..) {
        if let Some(pos) = tail.find(['+', '-']) {
            let t = &tail[pos..];
            let sign = if t.starts_with('-') { -1 } else { 1 };
            let oh: i64 = t.get(1..3).and_then(|x| x.parse().ok()).unwrap_or(0);
            let om: i64 = t.get(4..6).and_then(|x| x.parse().ok()).unwrap_or(0);
            offset = sign * (oh * 3600 + om * 60);
        }
    }

    // Días desde 1970-01-01 (algoritmo "days from civil").
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = if y2 >= 0 { y2 } else { y2 - 399 } / 400;
    let yoe = y2 - era * 400;
    let m2 = if mo > 2 { mo - 3 } else { mo + 9 };
    let doy = (153 * m2 + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;

    days * 86400 + h * 3600 + mi * 60 + se - offset
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(parse_iso_date("1970-01-01T00:00:00Z"), 0);
        assert_eq!(parse_iso_date("2024-03-01T00:00:00Z"), 1709251200);
        assert_eq!(parse_iso_date("2024-03-01T02:00:00+02:00"), 1709251200);
        assert_eq!(parse_iso_date("2024-03-01"), 1709251200);
        assert_eq!(parse_iso_date("basura"), 0);
        assert_eq!(parse_rfc2822("Fri, 01 Mar 2024 02:00:00 +0200"), 1709251200);
        assert_eq!(parse_rfc2822("Fri, 01 Mar 2024 00:00:00 -0000"), 1709251200);
    }

    #[test]
    fn urls() {
        assert_eq!(base_url("localhost:9696/", "k").unwrap(), "http://localhost:9696");
        assert_eq!(base_url("https://pc:9117", "k").unwrap(), "https://pc:9117");
        assert!(base_url("http://x", " ").is_err());
    }

    #[test]
    fn sizes() {
        assert_eq!(parse_size("1 KiB"), 1024);
        assert_eq!(parse_size("1.5 GiB"), 1610612736);
        assert_eq!(parse_size("700 MB"), 734003200);
    }

    #[test]
    fn xml() {
        let x = "<item><title><![CDATA[A &amp; B]]></title><nyaa:seeders>5</nyaa:seeders></item>";
        assert_eq!(xml_tag(x, "title"), Some("A &amp; B"));
        assert_eq!(xml_unescape(xml_tag(x, "title").unwrap()), "A & B");
        assert_eq!(xml_tag(x, "nyaa:seeders"), Some("5"));
    }
}
