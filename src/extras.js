// Extras: vista previa de películas/series, conexión con qBittorrent y
// actualizaciones automáticas. Va aparte de main.js para no mezclarlo con la búsqueda.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);
const aviso = (t) => (window.aviso ? window.aviso(t) : console.log(t));

function el(tag, props = {}, ...hijos) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === "class") e.className = v;
    else if (k === "style") Object.assign(e.style, v);
    else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else e[k] = v;
  }
  e.append(...hijos.filter((h) => h !== null && h !== undefined && h !== false));
  return e;
}

const abrirWeb = (url) => invoke("abrir_enlace", { link: url }).catch((e) => aviso(String(e)));

// ======================= Ajustes propios =======================
const EXTRAS_POR_DEFECTO = {
  qbit: false,
  qbit_directo: false,
  qbit_url: "http://localhost:8080",
  qbit_user: "admin",
  qbit_pass: "",
  auto_update: true,
};

function cargar() {
  try {
    return { ...EXTRAS_POR_DEFECTO, ...JSON.parse(localStorage.getItem("extras") || "{}") };
  } catch {
    return { ...EXTRAS_POR_DEFECTO };
  }
}
let cfg = cargar();
const guardar = () => localStorage.setItem("extras", JSON.stringify(cfg));
const qbitCfg = (c = cfg) => ({ url: c.qbit_url, user: c.qbit_user, pass: c.qbit_pass });

function leerFormulario() {
  return {
    qbit: $("s-qbit").checked,
    qbit_directo: $("s-qbit-directo").checked,
    qbit_url: $("s-qbit-url").value.trim() || EXTRAS_POR_DEFECTO.qbit_url,
    qbit_user: $("s-qbit-user").value.trim(),
    qbit_pass: $("s-qbit-pass").value,
    auto_update: $("s-auto-update").checked,
  };
}

$("btn-ajustes").addEventListener("click", () => {
  $("s-qbit").checked = cfg.qbit;
  $("s-qbit-directo").checked = cfg.qbit_directo;
  $("s-qbit-url").value = cfg.qbit_url;
  $("s-qbit-user").value = cfg.qbit_user;
  $("s-qbit-pass").value = cfg.qbit_pass;
  $("s-auto-update").checked = cfg.auto_update;
  $("s-qbit-estado").textContent = "";
  $("s-qbit-estado").className = "tenue";
});

$("ajustes").addEventListener("close", () => {
  if ($("ajustes").returnValue !== "ok") return;
  cfg = leerFormulario();
  guardar();
  pintarQbit();
});

$("s-qbit-probar").addEventListener("click", async () => {
  const estado = $("s-qbit-estado");
  estado.className = "tenue";
  estado.textContent = "Probando…";
  try {
    const v = await invoke("qbit_probar", { cfg: qbitCfg(leerFormulario()) });
    estado.className = "ok-texto";
    estado.textContent = `Conectado: qBittorrent ${v}`;
  } catch (e) {
    estado.className = "error";
    estado.textContent = String(e);
  }
});

// ======================= Vista previa =======================
let fichaDe = null; // nombre del torrent cuya ficha se está mostrando o pidiendo

function pintarFicha(f) {
  const caja = $("d-ficha");
  if (!f) {
    caja.hidden = true;
    caja.replaceChildren();
    return;
  }
  const cap =
    f.kind === "series" && (f.season || f.episode)
      ? [f.season ? `T${f.season}` : null, f.episode ? `E${f.episode}` : null].filter(Boolean).join(" ")
      : null;
  const datos = [f.year, f.runtime, f.kind === "series" ? "Serie" : "Película"].filter(Boolean).join(" · ");
  const nota = parseFloat(f.rating);
  const partes = [
    el(
      "div",
      { class: "ficha-cab" },
      f.poster
        ? el("img", {
            class: "poster",
            src: f.poster,
            alt: `Póster de ${f.title}`,
            loading: "lazy",
            onerror: (ev) => ev.target.remove(),
          })
        : null,
      el(
        "div",
        { class: "ficha-datos" },
        el("b", { textContent: f.title }),
        el("span", { class: "tenue", textContent: datos }),
        cap ? el("span", { class: "chip", textContent: cap }) : null,
        !isNaN(nota)
          ? el(
              "div",
              { class: "nota", title: "Nota media en IMDb" },
              el("span", { class: "estrella", textContent: "★" }),
              el("b", { textContent: nota.toLocaleString("es-ES", { minimumFractionDigits: 1 }) }),
              el("span", { class: "tenue", textContent: "/10 IMDb" }),
            )
          : null,
        f.genres.length ? el("span", { class: "tenue", textContent: f.genres.slice(0, 3).join(", ") }) : null,
      ),
    ),
    f.synopsis ? el("p", { class: "sinopsis", textContent: f.synopsis }) : null,
    f.synopsis && f.synopsis_lang === "en"
      ? el("span", { class: "tenue", textContent: "Sinopsis en inglés (no hay artículo en español)." })
      : null,
    f.director.length || f.cast.length
      ? el(
          "div",
          { class: "tenue reparto" },
          f.director.length ? `Dirección: ${f.director.join(", ")}` : null,
          f.director.length && f.cast.length ? el("br") : null,
          f.cast.length ? `Reparto: ${f.cast.slice(0, 4).join(", ")}` : null,
        )
      : null,
    el(
      "div",
      { class: "fila enlaces" },
      el("button", { type: "button", class: "secundario", textContent: "IMDb", onclick: () => abrirWeb(f.imdb_url) }),
      f.wiki_url
        ? el("button", { type: "button", class: "secundario", textContent: "Wikipedia", onclick: () => abrirWeb(f.wiki_url) })
        : null,
    ),
  ];
  caja.replaceChildren(...partes.filter(Boolean));
  caja.hidden = false;
}

const VIDEO = new Set(["video", "series", "anime", null, undefined]);

async function cargarFicha(t) {
  if (t.name === fichaDe) return;
  fichaDe = t.name;
  // Solo tiene sentido para vídeo; música, libros, juegos… no llevan ficha.
  if (!VIDEO.has(t.kind)) {
    pintarFicha(null);
    return;
  }
  $("d-ficha").hidden = false;
  $("d-ficha").replaceChildren(el("div", { class: "ficha-cargando tenue", textContent: "Buscando póster y sinopsis…" }));
  try {
    const f = await invoke("vista_previa", { name: t.name });
    if (fichaDe !== t.name) return; // ya se eligió otro
    pintarFicha(f);
  } catch {
    if (fichaDe === t.name) pintarFicha(null);
  }
}

// ======================= qBittorrent =======================
let actual = null;

document.addEventListener("detalle-mostrado", ({ detail: t }) => {
  actual = t;
  cargarFicha(t);
  $("d-qbit").hidden = !cfg.qbit;
});

async function enviar(t) {
  try {
    await invoke("qbit_enviar", { cfg: qbitCfg(), link: t.link });
    aviso("Enviado a qBittorrent");
    setTimeout(refrescarDescargas, 1200);
    return true;
  } catch (e) {
    aviso(String(e));
    return false;
  }
}

// main.js llama a esto al pulsar Magnet: si devuelve true, ya no abre el enlace.
window.enviarAQbit = async (t, { soloDirecto } = {}) => {
  if (!cfg.qbit || (soloDirecto && !cfg.qbit_directo)) return false;
  return enviar(t);
};

$("d-qbit").addEventListener("click", () => actual && enviar(actual));

// ----- Ventana de descargas -----
const ESTADOS = {
  downloading: "Descargando",
  forcedDL: "Descargando",
  metaDL: "Obteniendo datos",
  forcedMetaDL: "Obteniendo datos",
  stalledDL: "Esperando pares",
  queuedDL: "En cola",
  checkingDL: "Comprobando",
  checkingUP: "Comprobando",
  checkingResumeData: "Comprobando",
  allocating: "Reservando espacio",
  moving: "Moviendo",
  uploading: "Compartiendo",
  forcedUP: "Compartiendo",
  stalledUP: "Completado",
  queuedUP: "Completado",
  pausedDL: "En pausa",
  stoppedDL: "En pausa",
  pausedUP: "Completado",
  stoppedUP: "Completado",
  error: "Error",
  missingFiles: "Faltan archivos",
  unknown: "Desconocido",
};
const parado = (s) => /^(paused|stopped)/.test(s);

function tam(b) {
  if (!b) return "0 B";
  const u = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  while (b >= 1024 && i < u.length - 1) {
    b /= 1024;
    i++;
  }
  return `${b.toLocaleString("es-ES", { maximumFractionDigits: i >= 2 ? 1 : 0 })} ${u[i]}`;
}

function tiempo(s) {
  if (s <= 0 || s >= 8640000) return "∞";
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (h > 48) return `${Math.round(h / 24)} d`;
  if (h) return `${h} h ${m} min`;
  if (m) return `${m} min`;
  return `${s} s`;
}

let descargas = [];
let sondeo = 0;

async function accion(hash, que) {
  try {
    await invoke("qbit_accion", { cfg: qbitCfg(), hash, accion: que });
    refrescarDescargas();
  } catch (e) {
    aviso(String(e));
  }
}

function pintarDescargas() {
  const activas = descargas.filter((d) => d.progress < 1 && !parado(d.state));
  const n = $("descargas-n");
  n.hidden = activas.length === 0;
  n.textContent = activas.length;

  if (!$("descargas").open) return;
  const bajada = descargas.reduce((s, d) => s + d.dlspeed, 0);
  const subida = descargas.reduce((s, d) => s + d.upspeed, 0);
  $("desc-resumen").textContent = descargas.length
    ? `${activas.length} activas · ↓ ${tam(bajada)}/s · ↑ ${tam(subida)}/s`
    : "";
  if (!descargas.length) {
    $("desc-lista").replaceChildren(el("p", { class: "tenue", textContent: "No hay nada en qBittorrent." }));
    return;
  }
  $("desc-lista").replaceChildren(
    ...descargas.slice(0, 100).map((d) => {
      const pct = Math.floor(d.progress * 1000) / 10;
      const hecho = d.progress >= 1;
      const color = d.state === "error" || d.state === "missingFiles" ? "var(--error)" : hecho ? "var(--excelente)" : parado(d.state) ? "var(--muerta)" : "var(--acento)";
      const detalle = hecho
        ? `${tam(d.size)} · ↑ ${tam(d.upspeed)}/s`
        : `${tam(d.size * d.progress)} de ${tam(d.size)} · ↓ ${tam(d.dlspeed)}/s · quedan ${tiempo(d.eta)} · ${d.num_seeds} seeders`;
      return el(
        "div",
        { class: "desc" },
        el(
          "div",
          { class: "desc-fila" },
          el("b", { textContent: d.name, title: d.name }),
          el("span", { class: "mono", textContent: `${pct.toLocaleString("es-ES")} %` }),
        ),
        el("div", { class: "desc-barra" }, el("div", { style: { width: `${pct}%`, background: color } })),
        el(
          "div",
          { class: "desc-fila tenue" },
          el("span", { textContent: `${ESTADOS[d.state] || d.state} · ${detalle}` }),
          el(
            "span",
            { class: "desc-botones" },
            el("button", {
              type: "button",
              class: "secundario",
              textContent: parado(d.state) ? "Reanudar" : "Pausar",
              onclick: () => accion(d.hash, parado(d.state) ? "reanudar" : "pausar"),
            }),
            el("button", {
              type: "button",
              class: "secundario",
              textContent: "Quitar",
              title: "Quita el torrent de qBittorrent sin borrar los archivos descargados",
              onclick: () => accion(d.hash, "quitar"),
            }),
          ),
        ),
      );
    }),
  );
}

async function refrescarDescargas() {
  if (!cfg.qbit) return;
  try {
    descargas = await invoke("qbit_lista", { cfg: qbitCfg() });
    $("desc-error").hidden = true;
  } catch (e) {
    descargas = [];
    $("desc-error").textContent = String(e);
    $("desc-error").hidden = false;
  }
  pintarDescargas();
}

function programarSondeo() {
  clearInterval(sondeo);
  if (!cfg.qbit) return;
  // Con la ventana abierta, cada 2 s; cerrada, cada 15 s solo para el contador.
  sondeo = setInterval(refrescarDescargas, $("descargas").open ? 2000 : 15000);
}

function pintarQbit() {
  $("btn-descargas").hidden = !cfg.qbit;
  $("d-qbit").hidden = !cfg.qbit || !actual;
  if (!cfg.qbit) $("descargas-n").hidden = true;
  programarSondeo();
  refrescarDescargas();
}

$("btn-descargas").addEventListener("click", () => {
  $("descargas").showModal();
  programarSondeo();
  refrescarDescargas();
});
$("desc-cerrar").addEventListener("click", () => $("descargas").close());
$("descargas").addEventListener("close", programarSondeo);

pintarQbit();

// ======================= Actualizaciones =======================
let version = "";
invoke("version_app")
  .then((v) => {
    version = v;
    $("s-version").textContent = `Versión instalada: ${v}`;
  })
  .catch(() => {});

async function comprobar(manual) {
  if (manual) $("s-version").textContent = "Comprobando…";
  try {
    const u = await invoke("buscar_actualizacion");
    if (!u) {
      if (manual) $("s-version").textContent = `Tienes la última versión (${version}).`;
      return;
    }
    if (manual) $("s-version").textContent = `Hay una versión nueva: ${u.version}`;
    $("ba-texto").textContent = `Hay una versión nueva (${u.version}). Tienes la ${u.current}.`;
    $("ba-texto").title = u.notes || "";
    $("banner-actualizacion").hidden = false;
  } catch (e) {
    if (manual) $("s-version").textContent = `No se pudo comprobar: ${e}`;
  }
}

$("s-buscar-update").addEventListener("click", () => comprobar(true));
$("ba-cerrar").addEventListener("click", () => ($("banner-actualizacion").hidden = true));

listen("actualizacion-progreso", ({ payload }) => {
  const pct = payload.total ? Math.round((payload.downloaded / payload.total) * 100) : null;
  $("ba-barra").hidden = false;
  $("ba-barra").firstElementChild.style.width = `${pct ?? 50}%`;
  $("ba-texto").textContent = pct === null ? "Descargando la actualización…" : `Descargando la actualización… ${pct} %`;
});

$("ba-instalar").addEventListener("click", async () => {
  $("ba-instalar").disabled = true;
  $("ba-texto").textContent = "Descargando la actualización…";
  try {
    await invoke("instalar_actualizacion"); // reinicia la app al terminar
  } catch (e) {
    $("ba-texto").textContent = String(e);
    $("ba-instalar").disabled = false;
    $("ba-barra").hidden = true;
  }
});

// Comprobación al abrir, sin molestar si no hay conexión.
if (cfg.auto_update) setTimeout(() => comprobar(false), 4000);
