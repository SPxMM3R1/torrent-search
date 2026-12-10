// Interfaz del buscador. Habla con el núcleo Rust mediante invoke().
import {
  iniciarBiblioteca,
  registrarBusqueda,
  anotarResultados,
  recientes,
  esFavorito,
  alternarFavorito,
  crearAlerta,
  tieneAlerta,
  parseFiltros,
  pasaFiltros,
  NOMBRE_CAT,
} from "./biblioteca.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);

function el(tag, props = {}, ...hijos) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === "style") Object.assign(e.style, v);
    else if (k === "class") e.className = v;
    else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (k.includes("-")) e.setAttribute(k, v);
    else e[k] = v;
  }
  e.append(...hijos.filter((h) => h !== null && h !== undefined));
  return e;
}

// ---------- Ajustes (se guardan en el propio equipo) ----------
const AJUSTES_POR_DEFECTO = {
  knaben: true,
  apibay: true,
  torrentscsv: true,
  x1337: true,
  yts: true,
  nyaa: true,
  animetosho: true,
  archive: true,
  prowlarr: false,
  prowlarr_url: "http://localhost:9696",
  prowlarr_key: "",
};

// Clave en ajustes -> nombre que usa el núcleo Rust en resultados y errores.
const FUENTES = [
  ["knaben", "Knaben"],
  ["apibay", "apibay"],
  ["torrentscsv", "Torrents-CSV"],
  ["x1337", "1337x"],
  ["yts", "YTS"],
  ["nyaa", "Nyaa"],
  ["animetosho", "AnimeTosho"],
  ["archive", "Internet Archive"],
  ["prowlarr", "Prowlarr"],
];
const CLAVES = FUENTES.map(([k]) => k);

function cargarAjustes() {
  try {
    return { ...AJUSTES_POR_DEFECTO, ...JSON.parse(localStorage.getItem("ajustes") || "{}") };
  } catch {
    return { ...AJUSTES_POR_DEFECTO };
  }
}

let ajustes = cargarAjustes();

function guardarAjustes() {
  localStorage.setItem("ajustes", JSON.stringify(ajustes));
}

function abrirAjustes() {
  for (const f of CLAVES) $(`s-${f}`).checked = ajustes[f];
  $("s-prowlarr-url").value = ajustes.prowlarr_url;
  $("s-prowlarr-key").value = ajustes.prowlarr_key;
  $("ajustes").showModal();
}

$("ajustes").addEventListener("close", () => {
  if ($("ajustes").returnValue !== "ok") return;
  ajustes = {
    ...Object.fromEntries(CLAVES.map((f) => [f, $(`s-${f}`).checked])),
    prowlarr_url: $("s-prowlarr-url").value.trim(),
    prowlarr_key: $("s-prowlarr-key").value.trim(),
  };
  guardarAjustes();
  pintar();
});

$("btn-ajustes").addEventListener("click", abrirAjustes);

// ---------- Estado de la búsqueda ----------
let resultados = [];
let tipos = []; // tipo deducido de cada resultado (mismo orden que resultados)
let stats = []; // { source, ms, count, ok } por fuente que ya respondió
let errores = []; // { source, message }
let pendientes = [];
let buscando = false;
let categoria = "todo";
let orden = { col: "score", dir: "desc" };
let busquedaActual = 0;
let inicio = 0;
let duracion = 0;
let fuentesBuscadas = []; // claves activas al lanzar la búsqueda
let horaBusqueda = null;
let seleccionado = null; // info_hash o link del resultado elegido
let limite = 200;
let nuevosVista = new Set(); // resultados nuevos de la alerta que se está viendo
let consultaActual = null; // { q, cat } de la búsqueda en pantalla

function aplicar(p) {
  resultados = p.results || [];
  tipos = p.kinds || [];
  stats = p.stats || [];
  errores = p.errors || [];
  resultados.forEach((t, i) => (t.kind = tipos[i] || null));
}

// Cada vez que una fuente responde, el núcleo manda la lista unida hasta ese momento.
listen("progreso", ({ payload }) => {
  if (payload.search_id !== busquedaActual) return; // respuesta de una búsqueda anterior
  aplicar(payload);
  pendientes = payload.pending || [];
  pintar();
});

async function buscar({ desdeAlerta = false } = {}) {
  const query = $("q").value.trim();
  if (!query) return;

  const activas = CLAVES.filter((k) => ajustes[k]);
  if (activas.length === 0) {
    $("pie-errores").textContent = "No hay ninguna fuente activa. Actívalas en el panel de Fuentes.";
    return;
  }

  registrarBusqueda(query, categoria);
  const id = ++busquedaActual;
  const cat = categoria;
  if (!desdeAlerta) nuevosVista = new Set();
  consultaActual = { q: query, cat };
  buscando = true;
  fuentesBuscadas = activas;
  inicio = performance.now();
  duracion = 0;
  horaBusqueda = new Date();
  resultados = [];
  tipos = [];
  stats = [];
  errores = [];
  pendientes = [];
  seleccionado = null;
  limite = 200;
  $("btn-buscar").textContent = "Buscando…";
  pintar();

  try {
    const r = await invoke("buscar", { searchId: id, query, category: categoria, settings: ajustes });
    if (id !== busquedaActual) return; // ya se lanzó otra búsqueda
    aplicar(r);
    pendientes = [];
    anotarResultados(query, cat, resultados.length);
  } catch (err) {
    if (id === busquedaActual) errores = [{ source: "Búsqueda", message: String(err) }];
  } finally {
    if (id === busquedaActual) {
      buscando = false;
      duracion = performance.now() - inicio;
      $("btn-buscar").textContent = "Buscar";
      pintar();
    }
  }
}

$("form-busqueda").addEventListener("submit", (ev) => {
  ev.preventDefault();
  buscar();
});

document.addEventListener("keydown", (ev) => {
  if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "k") {
    ev.preventDefault();
    $("q").focus();
    $("q").select();
  }
  if (ev.key === "Escape") cerrarDetalle();
});

// ---------- Tipos ----------
document.querySelectorAll("#tipos button").forEach((b) => {
  b.addEventListener("click", () => {
    categoria = b.dataset.cat;
    pintarTipos();
    if ($("q").value.trim()) buscar();
  });
});

function pintarTipos() {
  const cuenta = {};
  for (const k of tipos) if (k) cuenta[k] = (cuenta[k] || 0) + 1;
  document.querySelectorAll("#tipos button").forEach((b) => {
    const c = b.dataset.cat;
    b.setAttribute("aria-pressed", String(c === categoria));
    const n = c === "todo" ? resultados.length : cuenta[c] || 0;
    b.querySelector("span").textContent = resultados.length ? n : "";
  });
}

// ---------- Recientes, historial, favoritos y alertas ----------
function pintarRecientes() {
  const lista = recientes();
  $("recientes").replaceChildren(
    ...(lista.length
      ? lista.map((x) =>
          el("button", {
            type: "button",
            textContent: x.q,
            title: `${NOMBRE_CAT[x.cat] || x.cat}${x.n !== null ? ` · ${num(x.n)} resultados` : ""}`,
            onclick: () => cargarBusqueda({ q: x.q, cat: x.cat }),
          }),
        )
      : [el("p", { class: "ayuda", textContent: "Aún no has buscado nada." })]),
  );
}

const CAMPOS_FILTRO = { min: "f-min", max: "f-max", seeds: "f-seeds", texto: "f-texto" };

function filtrosCrudos() {
  return Object.fromEntries(Object.entries(CAMPOS_FILTRO).map(([k, id]) => [k, $(id).value.trim()]));
}

/** Pone una búsqueda en pantalla (desde el historial o una alerta) y la lanza. */
function cargarBusqueda({ q, cat = "todo", filtros: f = null, nuevos = null }) {
  $("q").value = q;
  categoria = cat;
  if (f) for (const [k, id] of Object.entries(CAMPOS_FILTRO)) $(id).value = f[k] || "";
  nuevosVista = nuevos || new Set();
  buscar({ desdeAlerta: !!nuevos });
}

$("btn-alerta-actual").addEventListener("click", () => {
  if (!consultaActual) return;
  crearAlerta(consultaActual.q, consultaActual.cat, filtrosCrudos());
  pintar();
});

function pintarBotonAlerta() {
  const b = $("btn-alerta-actual");
  b.hidden = !consultaActual;
  const ya = consultaActual && tieneAlerta(consultaActual.q, consultaActual.cat);
  b.disabled = !!ya;
  b.textContent = ya ? "🔔 Alerta activa" : "🔔 Avisarme de novedades";
}

function botonEstrella(t, clase = "estrella") {
  const fav = esFavorito(t);
  return el("button", {
    type: "button",
    class: `${clase}${fav ? " activa" : ""}`,
    textContent: fav ? "★" : "☆",
    title: fav ? "Quitar de favoritos" : "Guardar en favoritos",
    "aria-label": fav ? "Quitar de favoritos" : "Guardar en favoritos",
    "aria-pressed": String(fav),
    onclick: (ev) => {
      ev.stopPropagation();
      alternarFavorito(t);
    },
  });
}

// ---------- Filtros ----------
for (const id of ["f-min", "f-max", "f-seeds", "f-texto"]) {
  $(id).addEventListener("input", () => {
    limite = 200;
    pintar();
  });
}

document.querySelectorAll("#seeds-rapidos button").forEach((b) => {
  b.addEventListener("click", () => {
    $("f-seeds").value = b.dataset.v === "0" ? "" : b.dataset.v;
    pintar();
  });
});

$("btn-limpiar").addEventListener("click", () => {
  for (const id of ["f-min", "f-max", "f-seeds", "f-texto"]) $(id).value = "";
  pintar();
});

$("btn-relevancia").addEventListener("click", () => {
  orden = { col: "score", dir: "desc" };
  pintar();
});

$("btn-mas").addEventListener("click", () => {
  limite += 200;
  pintar();
});

const GB = 1024 ** 3;

const filtros = () => parseFiltros(filtrosCrudos());

function pasaTamano(t, f) {
  if (!isNaN(f.min) && t.size < f.min * GB) return false;
  if (!isNaN(f.max) && f.max > 0 && t.size > f.max * GB) return false;
  return true;
}

function filtrar(lista) {
  const f = filtros();
  return lista.filter((t) => pasaFiltros(t, f));
}

// ---------- Ordenar ----------
document.querySelectorAll("th[data-col]").forEach((th) => {
  th.addEventListener("click", () => {
    const col = th.dataset.col;
    if (orden.col === col) {
      orden.dir = orden.dir === "asc" ? "desc" : "asc";
    } else {
      orden = { col, dir: col === "name" || col === "sources" ? "asc" : "desc" };
    }
    pintar();
  });
});

function comparar(a, b) {
  let x = a[orden.col];
  let y = b[orden.col];
  if (orden.col === "sources") {
    x = x.join(", ");
    y = y.join(", ");
  }
  const r = typeof x === "string" ? x.localeCompare(y, "es", { sensitivity: "base" }) : x - y;
  return orden.dir === "asc" ? r : -r;
}

// ---------- Formatos y salud ----------
function formatoTamano(bytes) {
  if (!bytes) return "—";
  const u = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  let n = bytes;
  while (n >= 1024 && i < u.length - 1) {
    n /= 1024;
    i++;
  }
  return `${n.toLocaleString("es-ES", { maximumFractionDigits: i >= 3 ? 1 : 0 })} ${u[i]}`;
}

function formatoFecha(segundos) {
  if (!segundos) return "—";
  return new Date(segundos * 1000).toLocaleDateString("es-ES", { day: "numeric", month: "short", year: "numeric" });
}

const num = (n) => n.toLocaleString("es-ES");

const NOMBRE_TIPO = {
  video: "Vídeo",
  series: "Series",
  musica: "Música",
  libros: "Libros",
  software: "Software",
  juegos: "Juegos",
  anime: "Anime",
  otros: "Otros",
};

// Nivel de salud por seeders.
const NIVELES = [
  { id: "excelente", nombre: "Excelente (≥100)", min: 100, color: "var(--excelente)" },
  { id: "buena", nombre: "Buena (20–99)", min: 20, color: "var(--buena)" },
  { id: "baja", nombre: "Baja (1–19)", min: 1, color: "var(--baja)" },
  { id: "muerta", nombre: "Sin seeders", min: 0, color: "var(--muerta)" },
];
const nivel = (t) => NIVELES.find((n) => t.seeders >= n.min);

// Puntuación de 0 a 100: cuántos seeders hay y si superan a los que descargan.
function puntuacion(t) {
  if (!t.seeders) return 0;
  const ratio = t.seeders / Math.max(1, t.leechers);
  return Math.min(100, Math.round(25 * Math.log10(t.seeders + 1) + 25 * Math.min(1, ratio / 4)));
}

const anchoSeeds = (s) => `${Math.min(100, (Math.log10(s + 1) / 3) * 100)}%`;

function trackers(link) {
  return (link.match(/[?&]tr=/g) || []).length;
}

// ---------- Gráficas ----------
const TRAMOS = [
  { et: "<100 MB", hasta: 100 * 1024 ** 2 },
  { et: "0,1–1 GB", hasta: GB },
  { et: "1–3 GB", hasta: 3 * GB },
  { et: "3–6 GB", hasta: 6 * GB },
  { et: "6–10 GB", hasta: 10 * GB },
  { et: ">10 GB", hasta: Infinity },
];

function tramos(lista) {
  const c = TRAMOS.map(() => 0);
  for (const t of lista) {
    if (!t.size) continue;
    c[TRAMOS.findIndex((x) => t.size < x.hasta)]++;
  }
  return c;
}

// Un tramo está "dentro" si se solapa con el filtro de tamaño.
function tramoDentro(i) {
  const f = filtros();
  const desde = i === 0 ? 0 : TRAMOS[i - 1].hasta;
  const hasta = TRAMOS[i].hasta;
  const min = isNaN(f.min) ? 0 : f.min * GB;
  const max = isNaN(f.max) || f.max <= 0 ? Infinity : f.max * GB;
  return hasta > min && desde < max;
}

function pintarGraficas(filtrados) {
  const c = tramos(resultados);
  const mayor = Math.max(1, ...c);
  $("histo").replaceChildren(
    ...c.map((n, i) =>
      el(
        "div",
        { class: `col${tramoDentro(i) ? " dentro" : ""}`, title: `${TRAMOS[i].et}: ${n}` },
        el("span", { textContent: n }),
        el("div", { style: { height: `${(n / mayor) * 78}px` } }),
      ),
    ),
  );
  $("histo-et").replaceChildren(...TRAMOS.map((t) => el("span", { textContent: t.et })));
  $("mini-histo").replaceChildren(
    ...c.map((n, i) => el("div", { class: tramoDentro(i) ? "dentro" : "", style: { height: `${(n / mayor) * 100}%` } })),
  );

  const porNivel = NIVELES.map((n) => filtrados.filter((t) => nivel(t) === n).length);
  $("salud-barra").replaceChildren(
    ...NIVELES.map((n, i) => (porNivel[i] ? el("div", { style: { flex: porNivel[i], background: n.color } }) : null)).filter(Boolean),
  );
  $("salud-leyenda").replaceChildren(
    ...NIVELES.map((n, i) =>
      el("div", {}, el("i", { style: { background: n.color } }), n.nombre, el("b", { textContent: porNivel[i] })),
    ),
  );
  if (filtrados.length) {
    const buenos = porNivel[0] + porNivel[1];
    const conL = filtrados.filter((t) => t.seeders > 0);
    const ratio = conL.length ? conL.reduce((s, t) => s + t.seeders / Math.max(1, t.leechers), 0) / conL.length : 0;
    $("salud-resumen").textContent =
      `${Math.round((buenos / filtrados.length) * 100)} % con 20 seeders o más · ratio medio seeders/leechers ${ratio.toLocaleString("es-ES", { maximumFractionDigits: 1 })}`;
  } else {
    $("salud-resumen").textContent = "";
  }
}

// ---------- Indicadores ----------
function mediana(nums) {
  if (!nums.length) return 0;
  const s = [...nums].sort((a, b) => a - b);
  const m = Math.floor(s.length / 2);
  return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2;
}

function pintarKpis(filtrados) {
  const recibidos = stats.reduce((s, x) => s + x.count, 0);
  const hay = resultados.length > 0;
  $("k-unicos").textContent = hay ? num(resultados.length) : "—";
  $("k-unicos-sub").textContent = hay ? `de ${num(recibidos)} recibidos` : " ";
  $("k-dup").textContent = hay ? num(resultados.reduce((s, t) => s + t.sources.length - 1, 0)) : "—";

  const seeds = filtrados.reduce((s, t) => s + t.seeders, 0);
  const max = filtrados.reduce((m, t) => Math.max(m, t.seeders), 0);
  $("k-seeds").textContent = filtrados.length ? num(seeds) : "—";
  $("k-seeds-sub").textContent = filtrados.length ? `máx. ${num(max)} en uno` : " ";

  const tams = filtrados.map((t) => t.size).filter(Boolean);
  $("k-tam").textContent = tams.length ? formatoTamano(mediana(tams)) : "—";
  $("k-tam-sub").textContent = tams.length
    ? `de ${formatoTamano(Math.min(...tams))} a ${formatoTamano(Math.max(...tams))}`
    : " ";

  const ms = buscando ? performance.now() - inicio : duracion;
  $("k-tiempo").textContent = ms ? `${(ms / 1000).toLocaleString("es-ES", { maximumFractionDigits: 2 })} s` : "—";
  $("k-tiempo-sub").textContent = fuentesBuscadas.length
    ? `${fuentesBuscadas.length} fuentes en paralelo`
    : " ";
}

// ---------- Estado de las fuentes ----------
function pintarFuentes() {
  const maxMs = Math.max(1, ...stats.map((s) => s.ms));
  const unicos = (nombre) => resultados.filter((t) => t.sources.length === 1 && t.sources[0] === nombre).length;

  const tarjetas = FUENTES.map(([clave, nombre]) => {
    const st = stats.find((s) => s.source === nombre);
    const err = errores.find((e) => e.source === nombre);
    const usada = fuentesBuscadas.includes(clave);

    if (!ajustes[clave]) {
      return el(
        "div",
        { class: "fuente off" },
        el("div", { class: "nombre" }, el("span", { class: "punto" }), el("span", { textContent: nombre, style: { color: "var(--tenue)" } })),
        el("div", { class: "barra" }),
        el("div", { class: "ms", textContent: "—", style: { color: "#5b6270" } }),
        el("div", { class: "info" }, "desactivada · ", el("a", { textContent: "Activar", onclick: () => activar(clave) })),
      );
    }

    let punto = "punto";
    let ms = "—";
    let info = "lista para buscar";
    let infoClase = "info";
    let barra = null;
    if (st && st.ok) {
      const lenta = st.ms > 1500;
      punto += lenta ? " lenta" : " ok";
      ms = `${num(st.ms)} ms`;
      info = `${num(st.count)} resultados · ${unicos(nombre)} únicos${lenta ? " · lenta" : ""}`;
      barra = { width: `${(st.ms / maxMs) * 100}%`, background: lenta ? "var(--baja)" : "var(--excelente)" };
    } else if (st || err) {
      punto += " mal";
      ms = st ? `${num(st.ms)} ms` : "error";
      info = err ? err.message : "error";
      infoClase += " error";
      barra = { width: "100%", background: "var(--error)" };
    } else if (buscando && usada && (pendientes.includes(nombre) || !stats.length)) {
      punto += " espera";
      info = "buscando…";
    } else if (usada && horaBusqueda) {
      info = "no aplica a este tipo";
    }

    return el(
      "div",
      { class: "fuente", title: err ? `${nombre}: ${err.message}` : "" },
      el("div", { class: "nombre" }, el("span", { class: punto }), el("span", { textContent: nombre })),
      el("div", { class: "barra" }, barra ? el("div", { style: barra }) : null),
      el("div", { class: "ms mono", textContent: ms }),
      el("div", { class: infoClase, textContent: info }),
    );
  });
  $("estado-fuentes").replaceChildren(...tarjetas);

  // Lista del panel lateral: activar o desactivar rápido.
  $("lista-fuentes").replaceChildren(
    ...FUENTES.map(([clave, nombre]) => {
      const st = stats.find((s) => s.source === nombre);
      const cb = el("input", {
        type: "checkbox",
        checked: ajustes[clave],
        onchange: (ev) => {
          ajustes[clave] = ev.target.checked;
          guardarAjustes();
          pintar();
        },
      });
      return el(
        "label",
        { class: ajustes[clave] ? "" : "apagada" },
        cb,
        nombre,
        el("span", { class: "n", textContent: st ? (st.ok ? num(st.count) : "error") : "—" }),
      );
    }),
  );
}

function activar(clave) {
  if (clave === "prowlarr" && !ajustes.prowlarr_key) {
    abrirAjustes();
    return;
  }
  ajustes[clave] = true;
  guardarAjustes();
  pintar();
}

// ---------- Tabla ----------
const claveDe = (t) => t.info_hash || t.link;

async function abrir(t) {
  try {
    await invoke("abrir_enlace", { link: t.link });
  } catch (err) {
    aviso(String(err));
  }
}

function pintarTabla(lista) {
  document.querySelectorAll("th[data-col]").forEach((th) => {
    th.classList.remove("asc", "desc");
    if (th.dataset.col === orden.col) th.classList.add(orden.dir);
  });
  $("btn-relevancia").classList.toggle("activo", orden.col === "score");

  const filas = lista.slice(0, limite).map((t) => {
    const n = nivel(t);
    const sub = [t.kind ? NOMBRE_TIPO[t.kind] : null, t.info_hash ? t.info_hash.slice(0, 8) : null]
      .filter(Boolean)
      .join(" · ");
    const esMagnet = t.link.startsWith("magnet:");
    const tr = el(
      "tr",
      {
        class: claveDe(t) === seleccionado ? "sel" : "",
        onclick: () => seleccionar(t),
        ondblclick: () => abrir(t),
      },
      el(
        "td",
        { class: "nombre" },
        el("b", {}, nuevosVista.has(claveDe(t)) ? el("span", { class: "nuevo", textContent: "Nuevo" }) : null, t.name),
        sub ? el("small", { textContent: sub }) : null,
      ),
      el("td", { class: "num mono", textContent: formatoTamano(t.size) }),
      el(
        "td",
        { class: "sl" },
        el(
          "div",
          { class: "nums mono" },
          el("span", { textContent: num(t.seeders), style: { color: n.id === "muerta" ? "var(--apagado)" : n.color } }),
          el("span", { class: "l", textContent: `/ ${num(t.leechers)}` }),
        ),
        el("div", { class: "barra" }, el("div", { style: { width: anchoSeeds(t.seeders), background: n.color } })),
      ),
      el("td", { class: "fecha", textContent: formatoFecha(t.date) }),
      el("td", {}, ...t.sources.map((s) => el("span", { class: "chip", textContent: s }))),
      el(
        "td",
        { class: "acciones" },
        botonEstrella(t),
        el("button", {
          type: "button",
          class: "magnet",
          textContent: esMagnet ? "Magnet" : ".torrent",
          title: "Abrir con tu cliente de torrents (qBittorrent…)",
          onclick: (ev) => {
            ev.stopPropagation();
            abrir(t);
          },
        }),
      ),
    );
    return tr;
  });
  document.querySelector("#tabla tbody").replaceChildren(...filas);

  $("btn-mas").hidden = lista.length <= limite;
  $("btn-mas").textContent = `Mostrar más (${num(Math.min(200, lista.length - limite))})`;
  $("vacio").textContent =
    resultados.length === 0
      ? buscando
        ? "Buscando…"
        : horaBusqueda
          ? "Sin resultados."
          : "Escribe algo y pulsa Buscar."
      : lista.length === 0
        ? "Ningún resultado pasa los filtros."
        : "";
  const COLS = { name: "nombre", size: "tamaño", seeders: "seeders", date: "fecha", sources: "fuentes" };
  const orden_txt = orden.col === "score" ? "mejor coincidencia" : `${COLS[orden.col]} ${orden.dir === "asc" ? "↑" : "↓"}`;
  $("estado").textContent = resultados.length
    ? `mostrando ${num(Math.min(limite, lista.length))} de ${num(lista.length)}${lista.length !== resultados.length ? ` (filtrados de ${num(resultados.length)})` : ""} · orden: ${orden_txt}`
    : "";
}

// ---------- Detalle ----------
function seleccionar(t) {
  seleccionado = claveDe(t);
  $("detalle").classList.add("abierto");
  pintar();
}

function cerrarDetalle() {
  $("detalle").classList.remove("abierto");
}
$("btn-cerrar-detalle").addEventListener("click", cerrarDetalle);

const TEXTO_SALUD = {
  excelente: "Excelente. Muchos seeders: debería descargar a buena velocidad.",
  buena: "Buena. Hay seeders suficientes para descargarlo sin problemas.",
  baja: "Baja. Pocos seeders: puede ir lento o quedarse a medias.",
  muerta: "Sin seeders ahora mismo. Probablemente no se pueda descargar.",
};

let actual = null;

function pintarDetalle() {
  actual = seleccionado ? resultados.find((t) => claveDe(t) === seleccionado) : null;
  $("detalle-vacio").hidden = !!actual;
  $("detalle-contenido").hidden = !actual;
  if (!actual) return;
  const t = actual;
  const n = nivel(t);
  const p = puntuacion(t);
  $("d-nombre").textContent = t.name;
  $("d-puntos").textContent = p;
  $("d-anillo").style.background = `conic-gradient(${n.color} 0 ${p}%, #22262e ${p}% 100%)`;
  $("d-texto").textContent = TEXTO_SALUD[n.id];
  $("d-tam").textContent = formatoTamano(t.size);
  $("d-ratio").textContent = t.seeders
    ? (t.seeders / Math.max(1, t.leechers)).toLocaleString("es-ES", { maximumFractionDigits: 1 })
    : "—";
  $("d-seeds").textContent = num(t.seeders);
  $("d-seeds").style.color = n.id === "muerta" ? "" : n.color;
  $("d-leech").textContent = num(t.leechers);
  $("d-fecha").textContent = formatoFecha(t.date);
  $("d-trackers").textContent = t.link.startsWith("magnet:") ? trackers(t.link) : "—";
  $("d-hash").textContent = t.info_hash || "La fuente no da el hash (enlace a .torrent).";
  $("d-fuentes").replaceChildren(
    ...t.sources.map((s) => {
      const st = stats.find((x) => x.source === s);
      return el(
        "div",
        {},
        el("span", { class: "punto ok" }),
        s,
        el("span", { class: "tenue derecha", textContent: st ? `${num(st.ms)} ms` : "" }),
      );
    }),
  );
  $("d-copiar-hash").disabled = !t.info_hash;
  const fav = esFavorito(t);
  $("d-favorito").textContent = fav ? "★ En favoritos" : "☆ Guardar en favoritos";
  $("d-favorito").classList.toggle("activo", fav);
  $("d-abrir").textContent = t.link.startsWith("magnet:") ? "Abrir en el cliente de torrents" : "Descargar .torrent";
}

$("d-abrir").addEventListener("click", () => actual && abrir(actual));
$("d-favorito").addEventListener("click", () => actual && alternarFavorito(actual));
$("d-copiar-magnet").addEventListener("click", () => actual && copiar(actual.link, "Enlace copiado"));
$("d-copiar-hash").addEventListener("click", () => actual && copiar(actual.info_hash, "Hash copiado"));

async function copiar(texto, msg) {
  try {
    await navigator.clipboard.writeText(texto);
    aviso(msg);
  } catch {
    aviso("No se pudo copiar");
  }
}

let avisoTimer = 0;
function aviso(texto) {
  $("aviso").textContent = texto;
  $("aviso").classList.add("visible");
  clearTimeout(avisoTimer);
  avisoTimer = setTimeout(() => $("aviso").classList.remove("visible"), 2200);
}

// ---------- Pie ----------
function pintarPie() {
  const ok = stats.filter((s) => s.ok).length;
  const mal = errores.length;
  const apagadas = CLAVES.filter((k) => !ajustes[k]).length;
  const partes = [];
  if (horaBusqueda) {
    partes.push(`${ok} ${ok === 1 ? "fuente" : "fuentes"} OK`);
    if (mal) partes.push(`${mal} con error`);
  }
  if (apagadas) partes.push(`${apagadas} ${apagadas === 1 ? "desactivada" : "desactivadas"}`);
  if (pendientes.length) partes.push(`esperando a: ${pendientes.join(", ")}`);
  $("pie-fuentes").textContent = partes.join(" · ");
  $("pie-errores").textContent = errores.map((e) => `${e.source}: ${e.message}`).join("  ·  ");
  $("pie-tiempo").textContent = horaBusqueda
    ? `Última búsqueda: ${horaBusqueda.toLocaleTimeString("es-ES", { hour: "2-digit", minute: "2-digit" })}${duracion ? ` · ${(duracion / 1000).toLocaleString("es-ES", { maximumFractionDigits: 2 })} s` : ""}`
    : "";
}

// ---------- Pintar todo ----------
function pintar() {
  const filtrados = filtrar(resultados);
  // Al abrir una alerta, sus resultados nuevos van arriba del todo.
  const esNuevo = (t) => (nuevosVista.has(claveDe(t)) ? 1 : 0);
  const lista = [...filtrados].sort((a, b) => esNuevo(b) - esNuevo(a) || comparar(a, b));
  const s = $("f-seeds").value;
  document.querySelectorAll("#seeds-rapidos button").forEach((b) => {
    b.classList.toggle("activo", (b.dataset.v === "0" && !s) || b.dataset.v === s);
  });
  pintarTipos();
  pintarKpis(filtrados);
  pintarFuentes();
  pintarGraficas(filtrados);
  pintarTabla(lista);
  pintarDetalle();
  pintarPie();
  pintarRecientes();
  pintarBotonAlerta();
}

// Mientras se busca, el reloj de "Tiempo de búsqueda" avanza.
setInterval(() => {
  if (buscando) pintarKpis(filtrar(resultados));
}, 200);

iniciarBiblioteca({
  ajustes: () => ajustes,
  abrir,
  copiar,
  aviso,
  formatoTamano,
  formatoFecha,
  cargarBusqueda,
  repintar: () => pintar(),
});

pintar();
