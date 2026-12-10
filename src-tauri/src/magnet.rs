//! Construcción de enlaces magnet con una lista de trackers públicos.

const TRACKERS: &[&str] = &[
    "udp://tracker.opentrackr.org:1337/announce",
    "udp://open.stealth.si:80/announce",
    "udp://tracker.torrent.eu.org:451/announce",
    "udp://exodus.desync.com:6969/announce",
    "udp://tracker.openbittorrent.com:6969/announce",
    "udp://open.demonii.com:1337/announce",
    "udp://explodie.org:6969/announce",
    "udp://tracker.tiny-vps.com:6969/announce",
    "http://tracker.opentrackr.org:1337/announce",
];

/// Codifica un texto para usarlo dentro de una URL.
fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Normaliza un info hash: hexadecimal de 40 caracteres en minúsculas.
/// Acepta también hashes en base32 (32 caracteres) y los pasa a hex.
pub fn normalize_hash(raw: &str) -> String {
    let h = raw.trim();
    if h.len() == 40 && h.chars().all(|c| c.is_ascii_hexdigit()) {
        return h.to_ascii_lowercase();
    }
    if h.len() == 32 {
        if let Some(bytes) = base32_decode(h) {
            return bytes.iter().map(|b| format!("{:02x}", b)).collect();
        }
    }
    String::new()
}

fn base32_decode(s: &str) -> Option<Vec<u8>> {
    let mut bits: u64 = 0;
    let mut n = 0;
    let mut out = Vec::with_capacity(20);
    for c in s.chars() {
        let v = match c.to_ascii_uppercase() {
            c @ 'A'..='Z' => c as u64 - 'A' as u64,
            c @ '2'..='7' => c as u64 - '2' as u64 + 26,
            _ => return None,
        };
        bits = (bits << 5) | v;
        n += 5;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
            bits &= (1 << n) - 1;
        }
    }
    (out.len() == 20).then_some(out)
}

/// Saca el info hash de un enlace magnet (xt=urn:btih:...).
pub fn hash_from_magnet(magnet: &str) -> String {
    let lower = magnet.to_ascii_lowercase();
    match lower.find("urn:btih:") {
        Some(i) => {
            let rest = &magnet[i + 9..];
            let end = rest.find('&').unwrap_or(rest.len());
            normalize_hash(&rest[..end])
        }
        None => String::new(),
    }
}

/// Construye un magnet con nombre y trackers.
pub fn build(info_hash: &str, name: &str) -> String {
    let mut m = format!("magnet:?xt=urn:btih:{}&dn={}", info_hash, url_encode(name));
    for t in TRACKERS {
        m.push_str("&tr=");
        m.push_str(&url_encode(t));
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_and_base32_match() {
        let hex = "c9e15763f722f23e98a29decdfae341b98d53056";
        assert_eq!(normalize_hash(&hex.to_uppercase()), hex);
        // Mismo hash en base32.
        assert_eq!(normalize_hash("ZHQVOY7XELZD5GFCTXWN7LRUDOMNKMCW"), hex);
    }

    #[test]
    fn magnet_roundtrip() {
        let hex = "c9e15763f722f23e98a29decdfae341b98d53056";
        let m = build(hex, "Big Buck Bunny");
        assert!(m.starts_with("magnet:?xt=urn:btih:c9e1"));
        assert!(m.contains("dn=Big%20Buck%20Bunny"));
        assert_eq!(hash_from_magnet(&m), hex);
    }
}
