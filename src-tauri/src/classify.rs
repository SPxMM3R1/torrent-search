//! Relevancia y tipo de contenido deducidos del nombre del torrent.
//! Se usan para ordenar mejor y para filtrar fuentes que no tienen categorías.

use crate::model::Category;

/// Pasa a minúsculas, quita acentos y cambia separadores (. _ - [ ] ( )) por espacios.
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let c = match c {
            'á' | 'à' | 'ä' | 'â' | 'Á' | 'À' | 'Ä' | 'Â' => 'a',
            'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'Ó' | 'Ò' | 'Ö' | 'Ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => 'u',
            'ñ' | 'Ñ' => 'n',
            'ç' | 'Ç' => 'c',
            c if c.is_alphanumeric() => c,
            '\'' | '’' => continue,
            _ => ' ',
        };
        out.extend(c.to_lowercase());
    }
    out
}

fn tokens(s: &str) -> Vec<String> {
    normalize(s).split_whitespace().map(str::to_string).collect()
}

/// Proporción (0..1) de palabras de la búsqueda que aparecen en el nombre.
pub fn relevance(query: &str, name: &str) -> f64 {
    let q = tokens(query);
    if q.is_empty() {
        return 1.0;
    }
    let n = tokens(name);
    let hits = q
        .iter()
        .filter(|w| {
            n.iter().any(|x| {
                x == *w
                    // Palabras largas: aceptamos prefijo (p. ej. "temporada" / "temporadas").
                    || (w.len() >= 4 && x.starts_with(w.as_str()))
            })
        })
        .count();
    hits as f64 / q.len() as f64
}

fn has_any(words: &[&str], toks: &[String]) -> bool {
    toks.iter().any(|t| words.contains(&t.as_str()))
}

/// Intenta deducir el tipo por el nombre. `None` si no hay pistas claras.
pub fn guess(name: &str) -> Option<Category> {
    let norm = normalize(name);
    let toks: Vec<String> = norm.split_whitespace().map(str::to_string).collect();

    // Series: S01E02, S01, 1x02, "season", "temporada", "complete series".
    let episode = toks.iter().any(|t| {
        let b = t.as_bytes();
        (b.len() >= 3 && b[0] == b's' && b[1].is_ascii_digit() && t[1..].chars().all(|c| c.is_ascii_digit() || c == 'e'))
            || (t.contains('x') && t.split('x').count() == 2 && t.split('x').all(|p| !p.is_empty() && p.len() <= 2 && p.chars().all(|c| c.is_ascii_digit())))
    });
    if episode || has_any(&["season", "temporada", "temporadas", "hdtv", "episodio", "episode"], &toks) {
        return Some(Category::Series);
    }
    if has_any(&["anime", "subsplease", "erai", "horriblesubs", "judas", "ember", "nyaa"], &toks) {
        return Some(Category::Anime);
    }
    if has_any(&["epub", "mobi", "azw3", "pdf", "cbr", "cbz", "ebook", "audiobook", "libro", "libros", "magazine", "comic", "comics"], &toks) {
        return Some(Category::Libros);
    }
    if has_any(&["flac", "mp3", "aac", "m4a", "320kbps", "kbps", "album", "discography", "discografia", "ost", "soundtrack", "vinyl", "lossless", "24bit"], &toks) {
        return Some(Category::Musica);
    }
    if has_any(&["fitgirl", "dodi", "codex", "plaza", "skidrow", "gog", "repack", "elamigos", "empress", "tenoke", "rune", "flt", "nsp", "xci", "ps4", "ps5", "switch", "game", "juego"], &toks) {
        return Some(Category::Juegos);
    }
    if has_any(&["x64", "x86", "win", "windows", "macos", "linux", "portable", "activator", "setup", "installer", "apk", "multilingual", "iso", "software"], &toks) {
        return Some(Category::Software);
    }
    if has_any(&["1080p", "720p", "2160p", "480p", "4k", "uhd", "bluray", "brrip", "bdrip", "webrip", "web", "webdl", "dvdrip", "hdrip", "x264", "x265", "hevc", "h264", "h265", "xvid", "remux", "mkv", "mp4", "avi", "yify", "yts"], &toks) {
        return Some(Category::Video);
    }
    None
}

/// ¿Encaja un nombre sin categoría con el tipo pedido?
/// Si no hay pistas, se acepta: preferimos mostrar de más que perder resultados.
pub fn matches(cat: Category, name: &str) -> bool {
    match (cat, guess(name)) {
        (Category::Todo, _) | (_, None) => true,
        // Las series y el anime también son vídeo.
        (Category::Series, Some(Category::Video)) | (Category::Anime, Some(Category::Video | Category::Series)) => true,
        (c, Some(g)) => c == g,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relevancia() {
        assert_eq!(relevance("matrix 1999", "The.Matrix.1999.1080p"), 1.0);
        assert_eq!(relevance("matrix 1999", "Matrix Reloaded 2003"), 0.5);
        assert_eq!(relevance("Pokémon", "pokemon rojo"), 1.0);
        assert_eq!(relevance("temporada", "Temporadas 1-3"), 1.0);
    }

    #[test]
    fn tipos() {
        assert_eq!(guess("Breaking.Bad.S01E02.720p"), Some(Category::Series));
        assert_eq!(guess("The Matrix (1999) 1080p BrRip x264"), Some(Category::Video));
        assert_eq!(guess("Pink Floyd - Discography FLAC"), Some(Category::Musica));
        assert_eq!(guess("Ubuntu Linux Bible (epub)"), Some(Category::Libros));
        assert_eq!(guess("Elden Ring-FitGirl Repack"), Some(Category::Juegos));
        assert_eq!(guess("Algo raro"), None);
        assert!(matches(Category::Series, "Algo raro"));
        assert!(!matches(Category::Libros, "Matrix 1080p x264"));
    }
}
