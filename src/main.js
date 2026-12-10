// Interfaz del buscador. Habla con el núcleo Rust mediante invoke().
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);

// ---------- Ajustes (se guardan en el propio equipo) ----------
const AJUSTES_POR_DEFECTO = {
  knaben: true,
  apibay: true,
  torrentscsv: true,
  yts: true,
  nyaa: true,
  animetosho: true,
  archive: true,
  prowlarr: false,
  prowlarr_url: "http://localhost:9696",
  prowlarr_key: "",
};

function cargarAjustes() {
  try {
    return { ...AJUSTES_POR_DEFECTO, ...JSON.parse(localStorage.getItem("ajustes") || "{}") };
  } catch {
    return { ...AJUSTES_POR_DEFECTO };
  }
}

let ajustes = cargarAjustes();

const FUENTES = ["knaben", "apibay", "torrentscsv", "yts", "nyaa", "animetosho", "archive", "prowlarr"];

function abrirAjustes() {
  for (const f of FUENTES) $(`s-${f}`).checked = ajustes[f];
  $("s-prowlarr-url").value = ajustes.prowlarr_url;
  $("s-prowlarr-key").value = ajustes.prowlarr_key;
  $("ajustes").showModal();
}

$("ajustes").addEventListener("close", () => {
  if ($("ajustes").returnValue !== "ok") return;
  ajustes = {
    ...Object.fromEntries(FUENTES.map((f) => [f, $(`s-${f}`).checked])),
    prowlarr_url: $("s-prowlarr-url").value.trim(),
    prowlarr_key: $("s-prowlarr-key").value.trim(),
  };
  localStorage.setItem("ajustes", JSON.stringify(ajustes));
});

$("btn-ajustes").addEventListener("click", abrirAjustes);

// ---------- Búsqueda ----------
let resultados = [];
let orden = { col: "score", dir: "desc" };
let busquedaActual = 0;
let pendientes = []; // fuentes que aún no han respondido

function mostrarErrores(errors) {
  $("errores").textContent = errors.map((e) => `${e.source}: ${e.message}`).join("  ·  ");
}

// Cada vez que una fuente responde, el núcleo manda la lista unida hasta ese momento.
listen("progreso", ({ payload }) => {
  if (payload.search_id !== busquedaActual) return; // respuesta de una búsqueda anterior
  resultados = payload.results;
  mostrarErrores(payload.errors);
  pendientes = payload.pending;
  pintar();
});

$("form-busqueda").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const query = $("q").value.trim();
  if (!query) return;

  const activas = FUENTES.filter((k) => ajustes[k]);
  if (activas.length === 0) {
    $("errores").textContent = "No hay ninguna fuente activa. Actívalas en Ajustes (⚙).";
    return;
  }

  const id = ++busquedaActual;
  $("btn-buscar").textContent = "Buscando…";
  $("errores").textContent = "";
  $("estado").textContent = "Buscando…";
  resultados = [];
  pendientes = [];
  pintar();

  try {
    const r = await invoke("buscar", {
      searchId: id,
      query,
      category: $("categoria").value,
      settings: ajustes,
    });
    if (id !== busquedaActual) return; // ya se lanzó otra búsqueda
    resultados = r.results;
    pendientes = [];
    mostrarErrores(r.errors);
    pintar();
  } catch (err) {
    if (id === busquedaActual) $("errores").textContent = String(err);
  } finally {
    if (id === busquedaActual) $("btn-buscar").textContent = "Buscar";
  }
});

// Los filtros se aplican al momento, sin volver a buscar.
for (const id of ["f-min", "f-max", "f-seeds", "f-texto"]) {
  $(id).addEventListener("input", () => pintar());
}

$("btn-relevancia").addEventListener("click", () => {
  orden = { col: "score", dir: "desc" };
  pintar();
});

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

// ---------- Pintar la tabla ----------
function formatoTamano(bytes) {
  if (!bytes) return "—";
  const u = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  let n = bytes;
  while (n >= 1024 && i < u.length - 1) {
    n /= 1024;
    i++;
  }
  return `${n.toFixed(i >= 3 ? 2 : i === 0 ? 0 : 1)} ${u[i]}`;
}

function formatoFecha(segundos) {
  if (!segundos) return "—";
  return new Date(segundos * 1000).toLocaleDateString("es-ES");
}

function filtrar(lista) {
  const GB = 1024 ** 3;
  const min = parseFloat($("f-min").value);
  const max = parseFloat($("f-max").value);
  const seeds = parseInt($("f-seeds").value, 10);
  const texto = $("f-texto").value.trim().toLowerCase();

  return lista.filter((t) => {
    if (!isNaN(min) && t.size < min * GB) return false;
    if (!isNaN(max) && max > 0 && t.size > max * GB) return false;
    if (!isNaN(seeds) && t.seeders < seeds) return false;
    if (texto && !t.name.toLowerCase().includes(texto)) return false;
    return true;
  });
}

function celda(texto, clase) {
  const td = document.createElement("td");
  td.textContent = texto;
  if (clase) td.className = clase;
  return td;
}

// Para no repintar miles de filas, se muestran como máximo estas.
const MAX_FILAS = 1500;

function pintar() {
  const todas = filtrar(resultados).sort(comparar);
  const lista = todas.slice(0, MAX_FILAS);
  $("btn-relevancia").classList.toggle("activo", orden.col === "score");

  document.querySelectorAll("th[data-col]").forEach((th) => {
    th.classList.remove("asc", "desc");
    if (th.dataset.col === orden.col) th.classList.add(orden.dir);
  });

  const tbody = document.querySelector("#tabla tbody");
  tbody.replaceChildren();

  for (const t of lista) {
    const tr = document.createElement("tr");
    const nombre = celda(t.name, "nombre");
    nombre.title = t.info_hash ? `Hash: ${t.info_hash}` : "";
    tr.append(
      nombre,
      celda(formatoTamano(t.size), "num"),
      celda(t.seeders, "num seeds"),
      celda(t.leechers, "num"),
      celda(formatoFecha(t.date), "num"),
      celda(t.sources.join(", "), "fuente"),
    );

    const tdBtn = document.createElement("td");
    const btn = document.createElement("button");
    btn.className = "magnet";
    btn.textContent = t.link.startsWith("magnet:") ? "Magnet" : ".torrent";
    btn.title = "Abrir con tu cliente de torrents (qBittorrent…)";
    btn.addEventListener("click", async () => {
      try {
        await invoke("abrir_enlace", { link: t.link });
      } catch (err) {
        $("errores").textContent = String(err);
      }
    });
    tdBtn.appendChild(btn);
    tr.appendChild(tdBtn);
    tbody.appendChild(tr);
  }

  const buscando = $("btn-buscar").textContent !== "Buscar";
  $("vacio").textContent =
    resultados.length === 0
      ? buscando ? "Buscando…" : "Sin resultados."
      : todas.length === 0 ? "Ningún resultado pasa los filtros." : "";
  let estado = resultados.length ? `${todas.length} de ${resultados.length} resultados` : "";
  if (todas.length > MAX_FILAS) estado += ` (se muestran ${MAX_FILAS})`;
  if (pendientes.length) estado += `${estado ? " · " : ""}esperando a: ${pendientes.join(", ")}`;
  $("estado").textContent = estado;
}
