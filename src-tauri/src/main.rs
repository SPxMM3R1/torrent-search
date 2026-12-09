// Evita que se abra una consola junto a la ventana en Windows (modo release).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    torrent_search_lib::run()
}
