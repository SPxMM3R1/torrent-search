// Historial de búsquedas, favoritos y búsquedas guardadas con alertas.
// Todo se guarda en el propio equipo (localStorage de la ventana).
//
// Las alertas se comprueban solas mientras la app está abierta: cada cierto
// tiempo se repite la búsqueda en segundo plano y, si aparecen torrents que no
// se habían visto antes (p. ej. el capítulo nuevo de una serie), se muestra una
// notificación de Windows.

const { invoke } = window.__TAURI__.core;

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
  e.append(...hijos.filter((h) => h !== null && h !== undefined && h !== false));
  return e;
}

function leer(clave, porDefecto) {
  try {
    const v = JSON.parse(localStorage.getItem(clave));
    return v ?? porDefecto;
  } catch {
    return porDefecto;
  }
}
const escribir = (clave, valor) => localStorage.setItem(clave, JSON.stringify(valor));

export const claveDe = (t) => t.info_hash || t.link;
const mismaBusqueda = (a, b) => a.q.toLowerCase() === b.q.toLowerCase() && a.cat === b.cat;

export const NOMBRE_CAT = {
  todo: "Todo",
  video: "Vídeo",
  series: "Series",
  musica: "Música",
  libros: "Libros",
  software: "Software",
  juegos: "Juegos",
  anime: "Anime",
  otros: "Otros",
};

// ---------- Filtros (los mismos que el panel lateral) ----------
// `crudos` son los textos de los campos: { min, max, seeds, texto }.
const GB = 1024 ** 3;

export function parseFiltros(crudos = {}) {
  const palabras = String(crudos.texto || "").trim().toLowerCase().split(/\s+/).filter(Boolean);
  return {
    min: parseFloat(crudos.min),
    max: parseFloat(crudos.max),
    seeds: parseInt(crudos.seeds, 10),
    incluir: palabras.filter((w) => !w.startsWith("-")),
    excluir: palabras.filter((w) => w.startsWith("-") && w.length > 1).map((w) => w.slice(1)),
  };
}

export function pasaFiltros(t, f) {
  if (!isNaN(f.min) && t.size < f.min * GB) return false;
  if (!isNaN(f.max) && f.max > 0 && t.size > f.max * GB) return false;
  if (!isNaN(f.seeds) && t.seeders < f.seeds) return false;
  const n = t.name.toLowerCase();
  if (f.incluir.some((w) => !n.includes(w))) return false;
  if (f.excluir.some((w) => n.includes(w))) return false;
  return true;
}

function textoFiltros(c = {}) {
  const p = [];
  if (c.min) p.push(`≥ ${c.min} GB`);
  if (c.max) p.push(`≤ ${c.max} GB`);
  if (c.seeds) p.push(`≥ ${c.seeds} seeders`);
  if (c.texto) p.push(`«${c.texto}»`);
  return p.join(" · ");
}

// ---------- Dependencias que pone main.js ----------
let ctx = {
  ajustes: () => ({}),
  abrir: async () => {},
  copiar: async () => {},
  aviso: () => {},
  formatoTamano: (b) => String(b),
  formatoFecha: (s) => String(s),
  cargarBusqueda: () => {},
  repintar: () => {},
};

// =====================================================================
// Historial
// =====================================================================
const MAX_HISTORIAL = 300;

function historial() {
  let h = leer("historial", null);
  if (!h) {
    // Primera vez: se importan las "búsquedas recientes" de versiones anteriores.
    const viejas = leer("recientes", []);
    h = viejas.map((q, i) => ({ q, cat: "todo", at: Date.now() - i * 1000, n: null, veces: 1 }));
    escribir("historial", h);
  }
  return h;
}

export function registrarBusqueda(q, cat) {
  const h = historial();
  const previa = h.find((x) => mismaBusqueda(x, { q, cat }));
  const resto = h.filter((x) => x !== previa);
  escribir(
    "historial",
    [{ q, cat, at: Date.now(), n: null, veces: (previa?.veces || 0) + 1 }, ...resto].slice(0, MAX_HISTORIAL),
  );
}

/** Al terminar la búsqueda se apunta cuántos resultados dio. */
export function anotarResultados(q, cat, n) {
  const h = historial();
  const e = h.find((x) => mismaBusqueda(x, { q, cat }));
  if (!e) return;
  e.n = n;
  escribir("historial", h);
  if ($("dlg-historial")?.open) pintarHistorial();
}

/** Últimas búsquedas distintas (para el panel lateral). */
export function recientes(n = 6) {
  const vistas = new Set();
  const out = [];
  for (const x of historial()) {
    const k = x.q.toLowerCase();
    if (vistas.has(k)) continue;
    vistas.add(k);
    out.push(x);
    if (out.length === n) break;
  }
  return out;
}

function fechaRelativa(ms) {
  const s = (Date.now() - ms) / 1000;
  if (s < 60) return "ahora";
  if (s < 3600) return `hace ${Math.floor(s / 60)} min`;
  if (s < 86400) return `hace ${Math.floor(s / 3600)} h`;
  if (s < 86400 * 7) {
    const d = Math.floor(s / 86400);
    return `hace ${d} ${d === 1 ? "día" : "días"}`;
  }
  return new Date(ms).toLocaleDateString("es-ES", { day: "numeric", month: "short", year: "numeric" });
}

function pintarHistorial() {
  const filtro = $("h-filtro").value.trim().toLowerCase();
  const h = historial().filter((x) => !filtro || x.q.toLowerCase().includes(filtro));
  const filas = h.map((x) =>
    el(
      "li",
      {},
      el(
        "button",
        {
          type: "button",
          class: "item-principal",
          title: "Repetir esta búsqueda",
          onclick: () => {
            $("dlg-historial").close();
            ctx.cargarBusqueda({ q: x.q, cat: x.cat });
          },
        },
        el("b", { textContent: x.q }),
        el("small", {
          textContent: [
            NOMBRE_CAT[x.cat] || x.cat,
            x.n === null ? null : `${x.n.toLocaleString("es-ES")} resultados`,
            x.veces > 1 ? `${x.veces} veces` : null,
            fechaRelativa(x.at),
          ]
            .filter(Boolean)
            .join(" · "),
        }),
      ),
      el("button", {
        type: "button",
        class: "mini",
        textContent: tieneAlerta(x.q, x.cat) ? "🔔 Con alerta" : "🔔 Avisarme",
        disabled: tieneAlerta(x.q, x.cat),
        title: "Guardar como búsqueda con alerta",
        onclick: () => {
          crearAlerta(x.q, x.cat, {});
          pintarHistorial();
        },
      }),
      el("button", {
        type: "button",
        class: "mini quitar",
        textContent: "×",
        title: "Quitar del historial",
        "aria-label": "Quitar del historial",
        onclick: () => {
          escribir(
            "historial",
            historial().filter((y) => !mismaBusqueda(y, x)),
          );
          pintarHistorial();
          ctx.repintar();
        },
      }),
    ),
  );
  $("h-lista").replaceChildren(...filas);
  $("h-vacio").hidden = filas.length > 0;
  $("h-vacio").textContent = filtro ? "Nada coincide con el filtro." : "Aún no has buscado nada.";
  $("h-borrar").disabled = historial().length === 0;
}

// =====================================================================
// Favoritos
// =====================================================================
function favoritos() {
  return leer("favoritos", []);
}

export function esFavorito(t) {
  const k = claveDe(t);
  return favoritos().some((f) => f.key === k);
}

export function alternarFavorito(t) {
  const k = claveDe(t);
  const lista = favoritos();
  if (lista.some((f) => f.key === k)) {
    escribir(
      "favoritos",
      lista.filter((f) => f.key !== k),
    );
    ctx.aviso("Quitado de favoritos");
  } else {
    const { name, info_hash, size, seeders, leechers, date, sources, link, kind } = t;
    lista.unshift({ key: k, name, info_hash, size, seeders, leechers, date, sources, link, kind: kind || null, at: Date.now() });
    escribir("favoritos", lista);
    ctx.aviso("Guardado en favoritos");
  }
  pintarBotones();
  if ($("dlg-favoritos")?.open) pintarFavoritos();
  ctx.repintar();
}

function pintarFavoritos() {
  const filtro = $("f-fav-filtro").value.trim().toLowerCase();
  const lista = favoritos().filter((f) => !filtro || f.name.toLowerCase().includes(filtro));
  const filas = lista.map((f) =>
    el(
      "li",
      {},
      el(
        "div",
        { class: "item-principal" },
        el("b", { textContent: f.name }),
        el("small", {
          textContent: [
            ctx.formatoTamano(f.size),
            `${f.seeders.toLocaleString("es-ES")} seeders al guardarlo`,
            f.sources?.join(", "),
            `guardado ${fechaRelativa(f.at)}`,
          ]
            .filter(Boolean)
            .join(" · "),
        }),
      ),
      el("button", {
        type: "button",
        class: "mini primario",
        textContent: f.link.startsWith("magnet:") ? "Magnet" : ".torrent",
        title: "Abrir con tu cliente de torrents",
        onclick: () => ctx.abrir(f),
      }),
      el("button", {
        type: "button",
        class: "mini",
        textContent: "Copiar",
        title: "Copiar el enlace",
        onclick: () => ctx.copiar(f.link, "Enlace copiado"),
      }),
      el("button", {
        type: "button",
        class: "mini quitar",
        textContent: "×",
        title: "Quitar de favoritos",
        "aria-label": "Quitar de favoritos",
        onclick: () => alternarFavorito(f),
      }),
    ),
  );
  $("f-fav-lista").replaceChildren(...filas);
  $("f-fav-vacio").hidden = filas.length > 0;
  $("f-fav-vacio").textContent = filtro
    ? "Nada coincide con el filtro."
    : "Aún no tienes favoritos. Pulsa la estrella ☆ de un resultado para guardarlo aquí.";
}

// =====================================================================
// Búsquedas guardadas con alertas
// =====================================================================
const INTERVALOS = [
  [15, "cada 15 min"],
  [30, "cada 30 min"],
  [60, "cada hora"],
  [180, "cada 3 horas"],
  [360, "cada 6 horas"],
  [720, "cada 12 horas"],
  [1440, "una vez al día"],
];
const MAX_VISTOS = 5000;
const MAX_NUEVOS = 60;

function alertas() {
  return leer("alertas", []);
}
function guardarAlertas(lista) {
  escribir("alertas", lista);
  pintarBotones();
}

export function tieneAlerta(q, cat) {
  return alertas().some((a) => mismaBusqueda(a, { q, cat }));
}

export function crearAlerta(q, cat, filtrosCrudos) {
  if (tieneAlerta(q, cat)) {
    ctx.aviso("Ya tienes una alerta para esta búsqueda");
    return;
  }
  const a = {
    id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
    q,
    cat,
    filtros: filtrosCrudos || {},
    cada: 60,
    activa: true,
    creada: Date.now(),
    ultima: 0,
    vistos: [],
    fuentesBase: [],
    nuevos: [],
    error: "",
  };
  guardarAlertas([a, ...alertas()]);
  ctx.aviso(`Alerta creada: te avisaré cuando haya resultados nuevos para «${q}»`);
  // La primera comprobación solo memoriza lo que ya existe, sin avisar.
  comprobar(a.id, { silenciosa: true });
  if ($("dlg-alertas")?.open) pintarAlertas();
  pintarLateral();
}

function actualizarAlerta(id, cambios) {
  const lista = alertas();
  const a = lista.find((x) => x.id === id);
  if (!a) return null;
  Object.assign(a, typeof cambios === "function" ? cambios(a) : cambios);
  guardarAlertas(lista);
  return a;
}

function borrarAlerta(id) {
  guardarAlertas(alertas().filter((a) => a.id !== id));
  pintarAlertas();
  pintarLateral();
}

const comprobando = new Set();
let idFondo = 1_000_000_000; // ids altos: la interfaz ignora su progreso

/**
 * Repite la búsqueda de una alerta y compara con lo que ya se había visto.
 * Un resultado cuenta como nuevo solo si alguna de sus fuentes ya había
 * respondido antes: así, si una fuente estaba caída (o se activa una nueva),
 * todo su catálogo no aparece de golpe como "nuevo".
 */
export async function comprobar(id, { silenciosa = false } = {}) {
  if (comprobando.has(id)) return;
  const a0 = alertas().find((x) => x.id === id);
  if (!a0) return;
  comprobando.add(id);
  pintarAlertasSiAbierto();
  try {
    const r = await invoke("buscar", {
      searchId: ++idFondo,
      query: a0.q,
      category: a0.cat,
      settings: ctx.ajustes(),
    });
    const okFuentes = (r.stats || []).filter((s) => s.ok).map((s) => s.source);
    if (okFuentes.length === 0) {
      actualizarAlerta(id, {
        ultima: Date.now(),
        error: (r.errors || []).map((e) => `${e.source}: ${e.message}`).join(" · ") || "ninguna fuente respondió",
      });
      return;
    }
    const f = parseFiltros(a0.filtros);
    const lista = (r.results || []).filter((t) => pasaFiltros(t, f));
    let encontrados = [];
    const a = actualizarAlerta(id, (a) => {
      const vistos = new Set(a.vistos);
      const base = new Set(a.fuentesBase);
      const primera = a.ultima === 0 && a.vistos.length === 0;
      const nuevos = [];
      for (const t of lista) {
        const k = claveDe(t);
        if (vistos.has(k)) continue;
        vistos.add(k);
        if (!primera && t.sources.some((s) => base.has(s))) nuevos.push(t);
      }
      okFuentes.forEach((s) => base.add(s));
      encontrados = nuevos;
      const guardados = nuevos.map((t) => ({
        key: claveDe(t),
        name: t.name,
        size: t.size,
        seeders: t.seeders,
        at: Date.now(),
      }));
      return {
        ultima: Date.now(),
        error: "",
        vistos: [...vistos].slice(-MAX_VISTOS),
        fuentesBase: [...base],
        nuevos: [...guardados, ...a.nuevos].slice(0, MAX_NUEVOS),
      };
    });
    if (a && encontrados.length && !silenciosa) avisarNovedades(a, encontrados);
  } catch (err) {
    actualizarAlerta(id, { ultima: Date.now(), error: String(err) });
  } finally {
    comprobando.delete(id);
    pintarAlertasSiAbierto();
    pintarLateral();
  }
}

function avisarNovedades(a, nuevos) {
  const n = nuevos.length;
  const mejor = [...nuevos].sort((x, y) => y.seeders - x.seeders)[0];
  const titulo = `${n} ${n === 1 ? "resultado nuevo" : "resultados nuevos"}: «${a.q}»`;
  const cuerpo = n === 1 ? mejor.name : `${mejor.name} y ${n - 1} más`;
  invoke("notificar", { titulo, cuerpo }).catch(() => {});
  ctx.aviso(titulo);
}

// Comprueba en orden, de una en una, las alertas a las que les toca.
async function ciclo() {
  for (const a of alertas()) {
    if (!a.activa) continue;
    if (Date.now() - a.ultima < a.cada * 60_000) continue;
    await comprobar(a.id);
  }
}

/** Abre una alerta: carga su búsqueda y marca sus novedades como vistas. */
function abrirAlerta(a) {
  const nuevos = new Set(a.nuevos.map((x) => x.key));
  actualizarAlerta(a.id, { nuevos: [] });
  $("dlg-alertas").close();
  ctx.cargarBusqueda({ q: a.q, cat: a.cat, filtros: a.filtros, nuevos });
  pintarLateral();
}

function pintarAlertasSiAbierto() {
  if ($("dlg-alertas")?.open) pintarAlertas();
}

function estadoAlerta(a) {
  if (comprobando.has(a.id)) return "comprobando…";
  if (!a.ultima) return "aún sin comprobar";
  const partes = [`comprobada ${fechaRelativa(a.ultima)}`];
  if (a.activa) {
    const falta = a.ultima + a.cada * 60_000 - Date.now();
    partes.push(falta <= 0 ? "próxima: enseguida" : `próxima en ${Math.ceil(falta / 60_000)} min`);
  } else {
    partes.push("pausada");
  }
  return partes.join(" · ");
}

function pintarAlertas() {
  const lista = alertas();
  const items = lista.map((a) => {
    const selector = el(
      "select",
      {
        title: "Cada cuánto se comprueba",
        onchange: (ev) => {
          actualizarAlerta(a.id, { cada: Number(ev.target.value) });
          pintarAlertas();
        },
      },
      ...INTERVALOS.map(([m, txt]) => el("option", { value: m, textContent: txt, selected: m === a.cada })),
    );
    const activa = el("input", {
      type: "checkbox",
      checked: a.activa,
      onchange: (ev) => {
        actualizarAlerta(a.id, { activa: ev.target.checked });
        pintarAlertas();
        pintarLateral();
      },
    });
    const filtros = textoFiltros(a.filtros);
    return el(
      "li",
      { class: `alerta${a.activa ? "" : " pausada"}` },
      el(
        "div",
        { class: "fila-alerta" },
        el(
          "button",
          { type: "button", class: "item-principal", title: "Ver los resultados", onclick: () => abrirAlerta(a) },
          el(
            "b",
            {},
            a.q,
            a.nuevos.length ? el("span", { class: "insignia", textContent: `${a.nuevos.length} nuevos` }) : null,
          ),
          el("small", {
            textContent: [NOMBRE_CAT[a.cat] || a.cat, filtros || null, estadoAlerta(a)].filter(Boolean).join(" · "),
          }),
          a.error ? el("small", { class: "error", textContent: `Último error: ${a.error}` }) : null,
        ),
        el("label", { class: "interruptor", title: "Activar o pausar" }, activa, "Activa"),
        selector,
        el("button", {
          type: "button",
          class: "mini",
          textContent: "Comprobar ahora",
          disabled: comprobando.has(a.id),
          onclick: () => comprobar(a.id),
        }),
        el("button", {
          type: "button",
          class: "mini quitar",
          textContent: "×",
          title: "Borrar alerta",
          "aria-label": "Borrar alerta",
          onclick: () => borrarAlerta(a.id),
        }),
      ),
      a.nuevos.length
        ? el(
            "ul",
            { class: "nuevos" },
            ...a.nuevos.slice(0, 8).map((x) =>
              el(
                "li",
                {},
                el("span", { textContent: x.name }),
                el("small", {
                  textContent: `${ctx.formatoTamano(x.size)} · ${x.seeders.toLocaleString("es-ES")} seeders · ${fechaRelativa(x.at)}`,
                }),
              ),
            ),
            a.nuevos.length > 8 ? el("li", { class: "tenue", textContent: `y ${a.nuevos.length - 8} más…` }) : null,
          )
        : null,
    );
  });
  $("a-lista").replaceChildren(...items);
  $("a-vacio").hidden = items.length > 0;
}

// ---------- Panel lateral y botones de la cabecera ----------
function pintarLateral() {
  const caja = $("lateral-alertas");
  if (!caja) return;
  const lista = alertas();
  caja.replaceChildren(
    ...(lista.length
      ? lista.slice(0, 6).map((a) =>
          el(
            "button",
            {
              type: "button",
              class: a.activa ? "" : "pausada",
              title: `${NOMBRE_CAT[a.cat] || a.cat} · ${estadoAlerta(a)}`,
              onclick: () => abrirAlerta(a),
            },
            el("span", { textContent: a.q }),
            a.nuevos.length ? el("span", { class: "insignia", textContent: a.nuevos.length }) : null,
          ),
        )
      : [el("p", { class: "ayuda", textContent: "Pulsa «Avisarme de novedades» tras una búsqueda." })]),
  );
}

function pintarBotones() {
  const totalNuevos = alertas().reduce((s, a) => s + a.nuevos.length, 0);
  const nFav = favoritos().length;
  const ba = $("btn-alertas");
  if (ba) {
    ba.querySelector(".insignia").textContent = totalNuevos || "";
    ba.title = totalNuevos ? `Alertas: ${totalNuevos} resultados nuevos` : "Alertas";
  }
  const bf = $("btn-favoritos");
  if (bf) bf.title = nFav ? `Favoritos (${nFav})` : "Favoritos";
  document.title = totalNuevos ? `(${totalNuevos}) Buscador de Torrents` : "Buscador de Torrents";
}

// ---------- Ventanas (se crean aquí para no cargar el HTML) ----------
function dialogo(id, titulo, ...contenido) {
  const d = el(
    "dialog",
    { id, class: "ancho" },
    el(
      "div",
      { class: "dlg-cab" },
      el("h2", { textContent: titulo }),
      el("button", {
        type: "button",
        class: "icono cerrar-dlg",
        textContent: "×",
        "aria-label": "Cerrar",
        onclick: () => d.close(),
      }),
    ),
    ...contenido,
  );
  d.addEventListener("click", (ev) => {
    if (ev.target === d) d.close(); // clic fuera
  });
  document.body.append(d);
  return d;
}

function crearDialogos() {
  dialogo(
    "dlg-historial",
    "Historial de búsquedas",
    el(
      "div",
      { class: "dlg-barra" },
      el("input", { id: "h-filtro", type: "search", placeholder: "Filtrar…", oninput: pintarHistorial }),
      el("button", {
        id: "h-borrar",
        type: "button",
        class: "secundario",
        textContent: "Borrar todo",
        onclick: (ev) => {
          const b = ev.currentTarget;
          if (b.dataset.confirmar) {
            escribir("historial", []);
            delete b.dataset.confirmar;
            b.textContent = "Borrar todo";
            pintarHistorial();
            ctx.repintar();
          } else {
            b.dataset.confirmar = "1";
            b.textContent = "¿Seguro? Pulsa otra vez";
            setTimeout(() => {
              delete b.dataset.confirmar;
              b.textContent = "Borrar todo";
            }, 3000);
          }
        },
      }),
    ),
    el("ul", { id: "h-lista", class: "lista-dlg" }),
    el("p", { id: "h-vacio", class: "ayuda centro" }),
  );

  dialogo(
    "dlg-favoritos",
    "Favoritos",
    el(
      "div",
      { class: "dlg-barra" },
      el("input", { id: "f-fav-filtro", type: "search", placeholder: "Filtrar…", oninput: pintarFavoritos }),
    ),
    el("ul", { id: "f-fav-lista", class: "lista-dlg" }),
    el("p", { id: "f-fav-vacio", class: "ayuda centro" }),
  );

  dialogo(
    "dlg-alertas",
    "Búsquedas guardadas y alertas",
    el("p", {
      class: "ayuda",
      textContent:
        "Mientras la app está abierta, cada búsqueda guardada se repite sola y te llega una notificación de Windows si aparece algo nuevo (por ejemplo, el próximo capítulo de una serie). Se aplican los filtros que tenías al guardarla.",
    }),
    el("ul", { id: "a-lista", class: "lista-dlg" }),
    el("p", {
      id: "a-vacio",
      class: "ayuda centro",
      textContent: "No tienes búsquedas guardadas. Busca algo y pulsa «Avisarme de novedades».",
    }),
  );
}

export function abrirHistorial() {
  $("h-filtro").value = "";
  pintarHistorial();
  $("dlg-historial").showModal();
}
export function abrirFavoritos() {
  $("f-fav-filtro").value = "";
  pintarFavoritos();
  $("dlg-favoritos").showModal();
}
export function abrirAlertas() {
  pintarAlertas();
  $("dlg-alertas").showModal();
}

/** Arranque: recibe de main.js las funciones que necesita. */
export function iniciarBiblioteca(dependencias) {
  ctx = { ...ctx, ...dependencias };
  crearDialogos();
  $("btn-historial")?.addEventListener("click", abrirHistorial);
  $("btn-favoritos")?.addEventListener("click", abrirFavoritos);
  $("btn-alertas")?.addEventListener("click", abrirAlertas);
  $("btn-ver-alertas")?.addEventListener("click", abrirAlertas);
  pintarBotones();
  pintarLateral();
  // Primera ronda al poco de abrir la app y luego cada minuto se mira a quién le toca.
  setTimeout(ciclo, 15_000);
  setInterval(ciclo, 60_000);
  // El texto "próxima en X min" se refresca solo.
  setInterval(() => {
    pintarLateral();
    if ($("dlg-alertas").open) pintarAlertas();
  }, 30_000);
}
