//! Fuentes de búsqueda. Cada una traduce la categoría a su propio sistema
//! y devuelve resultados ya normalizados.

pub mod apibay;
pub mod archive;
pub mod knaben;
pub mod prowlarr;

use std::time::Duration;

pub const USER_AGENT: &str = "torrent-search/0.1 (+desktop app)";

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(20))
        .build()
        .expect("no se pudo crear el cliente HTTP")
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
    use super::parse_iso_date;

    #[test]
    fn dates() {
        assert_eq!(parse_iso_date("1970-01-01T00:00:00Z"), 0);
        assert_eq!(parse_iso_date("2024-03-01T00:00:00Z"), 1709251200);
        assert_eq!(parse_iso_date("2024-03-01T02:00:00+02:00"), 1709251200);
        assert_eq!(parse_iso_date("2024-03-01"), 1709251200);
        assert_eq!(parse_iso_date("basura"), 0);
    }
}
