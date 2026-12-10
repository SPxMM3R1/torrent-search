//! Conexión con la interfaz web (WebUI) de qBittorrent que corre en tu propio
//! equipo: enviar magnets y ver el progreso de las descargas.
//!
//! No es una cuenta externa: es el usuario y la contraseña de la WebUI local
//! (o ninguno, si en qBittorrent marcas "Omitir autenticación para clientes en localhost").

use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Datos de conexión que llegan desde Ajustes.
#[derive(Debug, Clone, Deserialize)]
pub struct QbitConfig {
    pub url: String,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub pass: String,
}

/// Una descarga tal como la muestra la ventana de Descargas.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QbitTorrent {
    pub hash: String,
    pub name: String,
    /// De 0 a 1.
    pub progress: f64,
    pub dlspeed: u64,
    pub upspeed: u64,
    /// Segundos que faltan (8640000 = desconocido).
    pub eta: i64,
    pub state: String,
    pub size: u64,
    #[serde(default)]
    pub num_seeds: i64,
    #[serde(default)]
    pub num_leechs: i64,
    #[serde(default)]
    pub added_on: i64,
}

/// Cookie de sesión guardada: (url base, usuario, "NOMBRE=valor").
static SESSION: Mutex<Option<(String, String, String)>> = Mutex::new(None);

fn http() -> reqwest::Client {
    static C: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .connect_timeout(Duration::from_secs(4))
            // La WebUI local no debería pasar por ningún proxy del sistema.
            .no_proxy()
            .build()
            .expect("cliente HTTP")
    })
    .clone()
}

fn base(cfg: &QbitConfig) -> Result<String, String> {
    let u = cfg.url.trim().trim_end_matches('/');
    if !(u.starts_with("http://") || u.starts_with("https://")) {
        return Err("La dirección de qBittorrent debe empezar por http:// (p. ej. http://localhost:8080)".into());
    }
    Ok(u.to_string())
}

fn conn_err(e: reqwest::Error) -> String {
    if e.is_connect() || e.is_timeout() {
        "No se pudo conectar con qBittorrent. ¿Está abierto y con la interfaz web activada \
         (Herramientas › Opciones › Interfaz web)?"
            .into()
    } else {
        format!("qBittorrent: {e}")
    }
}

/// Inicia sesión y devuelve la cookie. Si la WebUI no pide contraseña para
/// localhost, devuelve una cadena vacía y las peticiones funcionan sin cookie.
async fn login(cfg: &QbitConfig) -> Result<String, String> {
    let b = base(cfg)?;
    let resp = http()
        .post(format!("{b}/api/v2/auth/login"))
        .header("Referer", &b)
        .form(&[("username", cfg.user.as_str()), ("password", cfg.pass.as_str())])
        .send()
        .await
        .map_err(conn_err)?;
    let status = resp.status();
    // qBittorrent 4 usa "SID"; el 5.1 usa "QBT_SID_<puerto>".
    let cookie = resp
        .headers()
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|v| v.split(';').next())
        .find(|kv| kv.contains("SID="))
        .unwrap_or_default()
        .to_string();
    let body = resp.text().await.unwrap_or_default();
    if status.as_u16() == 403 {
        return Err("qBittorrent ha bloqueado tu IP por demasiados intentos fallidos. Espera un rato.".into());
    }
    if !status.is_success() || body.trim().eq_ignore_ascii_case("fails.") {
        return Err("Usuario o contraseña de qBittorrent incorrectos.".into());
    }
    *SESSION.lock().unwrap() = Some((b, cfg.user.clone(), cookie.clone()));
    Ok(cookie)
}

fn saved_cookie(cfg: &QbitConfig) -> Option<String> {
    let b = base(cfg).ok()?;
    match &*SESSION.lock().unwrap() {
        Some((url, user, c)) if *url == b && *user == cfg.user => Some(c.clone()),
        _ => None,
    }
}

enum Body {
    None,
    Form(Vec<(&'static str, String)>),
    Multipart(Vec<(&'static str, String)>),
}

/// Hace una petición a la API; si la sesión caducó, vuelve a entrar una vez.
async fn call(cfg: &QbitConfig, method: reqwest::Method, path: &str, body: Body) -> Result<reqwest::Response, String> {
    let b = base(cfg)?;
    let mut cookie = match saved_cookie(cfg) {
        Some(c) => c,
        None => login(cfg).await?,
    };
    for intento in 0..2 {
        let mut req = http().request(method.clone(), format!("{b}{path}")).header("Referer", &b);
        if !cookie.is_empty() {
            req = req.header(reqwest::header::COOKIE, &cookie);
        }
        req = match &body {
            Body::None => req,
            Body::Form(f) => req.form(f),
            Body::Multipart(f) => {
                let mut form = reqwest::multipart::Form::new();
                for (k, v) in f {
                    form = form.text(*k, v.clone());
                }
                req.multipart(form)
            }
        };
        let resp = req.send().await.map_err(conn_err)?;
        if resp.status().as_u16() == 403 && intento == 0 {
            cookie = login(cfg).await?;
            continue;
        }
        return Ok(resp);
    }
    Err("qBittorrent rechazó la sesión. Revisa el usuario y la contraseña.".into())
}

/// Comprueba la conexión y devuelve la versión de qBittorrent.
#[tauri::command]
pub async fn qbit_probar(cfg: QbitConfig) -> Result<String, String> {
    *SESSION.lock().unwrap() = None;
    let resp = call(&cfg, reqwest::Method::GET, "/api/v2/app/version", Body::None).await?;
    if !resp.status().is_success() {
        return Err(format!("qBittorrent respondió {}", resp.status()));
    }
    Ok(resp.text().await.unwrap_or_default().trim().to_string())
}

/// Añade un magnet (o la URL de un .torrent) a qBittorrent.
#[tauri::command]
pub async fn qbit_enviar(cfg: QbitConfig, link: String) -> Result<(), String> {
    let ok = link.starts_with("magnet:?") || link.starts_with("https://") || link.starts_with("http://");
    if !ok {
        return Err("enlace no permitido".into());
    }
    let resp = call(&cfg, reqwest::Method::POST, "/api/v2/torrents/add", Body::Multipart(vec![("urls", link)])).await?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if status.as_u16() == 415 || text.trim().eq_ignore_ascii_case("fails.") {
        return Err("qBittorrent no aceptó el enlace (¿ya está en la lista?).".into());
    }
    if !status.is_success() {
        return Err(format!("qBittorrent respondió {status}"));
    }
    Ok(())
}

/// Lista de descargas, las más recientes primero.
#[tauri::command]
pub async fn qbit_lista(cfg: QbitConfig) -> Result<Vec<QbitTorrent>, String> {
    let resp = call(&cfg, reqwest::Method::GET, "/api/v2/torrents/info?sort=added_on&reverse=true", Body::None).await?;
    if !resp.status().is_success() {
        return Err(format!("qBittorrent respondió {}", resp.status()));
    }
    resp.json().await.map_err(|e| format!("respuesta no válida de qBittorrent: {e}"))
}

/// Pausar, reanudar o quitar de la lista (sin borrar archivos).
#[tauri::command]
pub async fn qbit_accion(cfg: QbitConfig, hash: String, accion: String) -> Result<(), String> {
    if hash.is_empty() || !hash.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("hash no válido".into());
    }
    // qBittorrent 5 llama "stop/start" a lo que en el 4 era "pause/resume".
    let rutas: &[&str] = match accion.as_str() {
        "pausar" => &["/api/v2/torrents/stop", "/api/v2/torrents/pause"],
        "reanudar" => &["/api/v2/torrents/start", "/api/v2/torrents/resume"],
        "quitar" => &["/api/v2/torrents/delete"],
        _ => return Err("acción desconocida".into()),
    };
    for ruta in rutas {
        let mut form = vec![("hashes", hash.clone())];
        if accion == "quitar" {
            form.push(("deleteFiles", "false".into()));
        }
        let resp = call(&cfg, reqwest::Method::POST, ruta, Body::Form(form)).await?;
        if resp.status().as_u16() == 404 {
            continue;
        }
        if !resp.status().is_success() {
            return Err(format!("qBittorrent respondió {}", resp.status()));
        }
        return Ok(());
    }
    Err("Esta versión de qBittorrent no admite esa acción.".into())
}
