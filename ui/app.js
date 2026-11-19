// Glue: WebSocket to the engine, undo history, top bar, settings, import/export.

import { createEditor } from "./editor.js";
import { createPreview } from "./preview.js";
import { h } from "./widgets.js";

const $ = (id) => document.getElementById(id);

let ws = null;
let project = null; // {layout, fps, graph, view}
let doc = { nodes: [], links: [] };
const history = { stack: [], index: -1 };

// ------------------------------------------------------------------ engine connection

function send(msg) {
  if (ws && ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify(msg));
}

let graphTimer = null;
function sendGraph() {
  clearTimeout(graphTimer);
  graphTimer = setTimeout(() => send({ type: "graph", graph: doc }), 30);
}

// Param drags send at most once per animation frame per key.
const pendingParams = new Map();
let paramFrame = 0;
function sendParam(node, key, value) {
  pendingParams.set(`${node}\u0000${key}`, { node, key, value });
  if (!paramFrame) {
    paramFrame = requestAnimationFrame(() => {
      paramFrame = 0;
      for (const p of pendingParams.values()) send({ type: "param", ...p });
      pendingParams.clear();
    });
  }
}

function connect() {
  setPill("pill-conn", "connecting…", null);
  ws = new WebSocket(`ws://${location.host}/ws`);
  ws.binaryType = "arraybuffer";
  ws.onmessage = (e) => {
    if (typeof e.data !== "string") return preview.push(e.data);
    const msg = JSON.parse(e.data);
    if (msg.type === "hello") hello(msg);
    else if (msg.type === "monitor") editor.applyMonitor(msg.nodes);
    else if (msg.type === "status") status(msg);
  };
  ws.onopen = () => setPill("pill-conn", "engine connected", true);
  ws.onclose = () => {
    setPill("pill-conn", "engine offline — retrying", false);
    setTimeout(connect, 1000);
  };
}

function hello(msg) {
  editor.setRegistry(msg.registry);
  editor.setTemplates(msg.templates);
  project = msg.project;
  doc = project.graph || { nodes: [], links: [] };
  history.stack = [JSON.stringify(doc)];
  history.index = 0;
  editor.setDoc(doc);
  if (project.view && Number.isFinite(project.view.zoom)) {
    // Saved views are relative to the canvas centre so they survive window resizes.
    const r = $("canvas").getBoundingClientRect();
    editor.setView({ x: r.width / 2 + project.view.x, y: r.height / 2 + project.view.y, zoom: project.view.zoom });
  } else {
    requestAnimationFrame(() => editor.frameAll());
  }
}

let lastWarnings = "";
function status(s) {
  setPill("pill-engine", `${s.fps} fps`, null);
  const osc = $("pill-osc");
  osc.querySelector(".pill-text").textContent = s.oscRate > 0 ? `${s.oscRate}/s  ${s.lastOsc}` : s.lastOsc ? `idle  ${s.lastOsc}` : "no messages yet";
  osc.classList.toggle("live", s.oscRate > 0);
  const w = (s.warnings || []).join("\n");
  if (w !== lastWarnings) {
    lastWarnings = w;
    for (const line of s.warnings || []) toast(line, "warn");
  }
  if (project) {
    project.layout = s.layout;
    project.fps = s.targetFps;
  }
  showOutput(s.mode || "live", s.power || { amps: 0, scale: 1 });
}

// ------------------------------------------------------------------ output (master stage)

const OUTPUT_DEFAULTS = { master: 1, white: [1, 1, 1], maxAmps: 0, maPerPixel: 25, flip: "" };

function showOutput(mode, power) {
  const limiting = mode === "live" && power.scale < 0.999;
  const amps = power.amps.toFixed(1);
  const label = mode === "blackout" ? "BLACKOUT" : mode === "release" ? "released"
    : limiting ? `${amps} A · ${Math.round(power.scale * 100)}%` : `${amps} A`;
  const pill = $("pill-out");
  pill.querySelector(".pill-text").textContent = label;
  pill.classList.toggle("blackout", mode === "blackout");
  pill.classList.toggle("release", mode === "release");
  pill.classList.toggle("limiting", limiting);
  for (const b of document.querySelectorAll("#set-mode button")) b.classList.toggle("on", b.dataset.mode === mode);

  const max = project?.output?.maxAmps || 0;
  const bar = $("power-bar");
  bar.style.width = max > 0 ? `${Math.min(100, (power.amps / max) * 100)}%` : "0";
  bar.parentElement.classList.toggle("limiting", limiting);
  $("power-text").textContent = max > 0
    ? `Estimated ${amps} A of ${max} A${limiting ? ` — dimming to ${Math.round(power.scale * 100)}%` : ""}`
    : `Estimated ${amps} A · limiter off`;
}

function fillOutputForm() {
  const o = (project.output = { ...OUTPUT_DEFAULTS, ...(project.output || {}) });
  $("set-master").value = Math.round(o.master * 100);
  ["set-wr", "set-wg", "set-wb"].forEach((id, i) => ($(id).value = Math.round(o.white[i] * 100)));
  $("set-amps").value = o.maxAmps;
  $("set-ma").value = o.maPerPixel;
  $("set-flip").value = o.flip;
}

function readOutputForm() {
  const o = { ...OUTPUT_DEFAULTS, ...(project.output || {}) };
  const num = (id, fallback, min, max) => {
    const v = parseFloat($(id).value);
    return Number.isFinite(v) ? Math.min(max, Math.max(min, v)) : fallback;
  };
  const pct = (id, fallback) => num(id, fallback * 100, 0, 100) / 100;
  project.output = {
    master: pct("set-master", o.master),
    white: [pct("set-wr", o.white[0]), pct("set-wg", o.white[1]), pct("set-wb", o.white[2])],
    maxAmps: num("set-amps", o.maxAmps, 0, 1000),
    maPerPixel: num("set-ma", o.maPerPixel, 1, 1000),
    flip: $("set-flip").value.trim(),
  };
  send({ type: "output", output: project.output });
}

for (const id of ["set-master", "set-wr", "set-wg", "set-wb", "set-amps", "set-ma", "set-flip"]) {
  $(id).addEventListener(id === "set-flip" ? "change" : "input", () => project && readOutputForm());
}
for (const b of document.querySelectorAll("#set-mode button")) {
  b.onclick = () => {
    send({ type: "mode", mode: b.dataset.mode });
    showOutput(b.dataset.mode, { amps: 0, scale: 1 });
  };
}
$("pill-out").onclick = (e) => $("btn-settings").onclick(e);

function setPill(id, text, ok) {
  const el = $(id);
  el.querySelector(".pill-text").textContent = text;
  el.classList.toggle("ok", ok === true);
  el.classList.toggle("bad", ok === false);
}

function toast(text, kind = "") {
  const el = h("div", { class: `toast ${kind}`, text });
  $("toasts").append(el);
  setTimeout(() => el.remove(), 4000);
}

// ------------------------------------------------------------------ undo

function pushHistory() {
  const snap = JSON.stringify(doc);
  if (snap === history.stack[history.index]) return;
  history.stack = history.stack.slice(0, history.index + 1);
  history.stack.push(snap);
  if (history.stack.length > 200) history.stack.shift();
  history.index = history.stack.length - 1;
}

function restore(index) {
  if (index < 0 || index >= history.stack.length) return;
  history.index = index;
  doc = JSON.parse(history.stack[index]);
  editor.setDoc(doc);
  sendGraph();
}

// ------------------------------------------------------------------ editor + preview

const preview = createPreview($("stage-canvas"), $("stage-meta"));

const editor = createEditor({
  canvas: $("canvas"),
  world: $("world"),
  wires: $("wires"),
  nodesEl: $("nodes"),
  marquee: $("marquee"),
  hooks: {
    structural() {
      pushHistory();
      sendGraph();
    },
    param(node, key, value, done) {
      sendParam(node, key, value);
      if (done) pushHistory();
    },
    poke(node) {
      send({ type: "poke", node });
    },
    view(v) {
      const r = $("canvas").getBoundingClientRect();
      send({ type: "view", view: { x: v.x - r.width / 2, y: v.y - r.height / 2, zoom: v.zoom } });
    },
    undo: () => restore(history.index - 1),
    redo: () => restore(history.index + 1),
    toast,
  },
});

// ------------------------------------------------------------------ top bar

$("btn-add").onclick = () => editor.openAddMenu();
$("btn-fit").onclick = () => editor.frameAll();
$("btn-stage").onclick = () => {
  $("stage").hidden = !$("stage").hidden;
  editor.updateWires();
};

$("btn-settings").onclick = (e) => {
  e.stopPropagation();
  const pop = $("settings");
  pop.hidden = !pop.hidden;
  if (!pop.hidden && project) {
    $("set-tubes").value = project.layout.tubes;
    $("set-ppt").value = project.layout.pixelsPerTube;
    $("set-fps").value = project.fps;
    fillOutputForm();
  }
};
document.addEventListener("pointerdown", (e) => {
  if (!e.target.closest("#settings, #btn-settings, #pill-out")) $("settings").hidden = true;
});
for (const id of ["set-tubes", "set-ppt"]) {
  $(id).addEventListener("change", () => {
    const layout = { tubes: +$("set-tubes").value || 5, pixelsPerTube: +$("set-ppt").value || 60 };
    send({ type: "layout", layout });
  });
}
$("set-fps").addEventListener("change", () => send({ type: "fps", fps: +$("set-fps").value || 100 }));

$("btn-export").onclick = () => {
  const data = { version: 1, layout: project?.layout, fps: project?.fps, output: project?.output, graph: doc };
  const blob = new Blob([JSON.stringify(data, null, 2)], { type: "application/json" });
  const a = h("a", { href: URL.createObjectURL(blob), download: "lightgraph-project.json" });
  a.click();
  URL.revokeObjectURL(a.href);
};
$("btn-import").onclick = () => $("file-import").click();
$("file-import").addEventListener("change", async (e) => {
  const file = e.target.files[0];
  e.target.value = "";
  if (!file) return;
  try {
    const data = JSON.parse(await file.text());
    const graph = data.graph || data;
    if (!Array.isArray(graph.nodes) || !Array.isArray(graph.links)) throw new Error("no nodes/links");
    doc = graph;
    editor.setDoc(doc);
    pushHistory();
    sendGraph();
    if (data.layout) send({ type: "layout", layout: data.layout });
    if (data.fps) send({ type: "fps", fps: data.fps });
    if (data.output) {
      project.output = { ...OUTPUT_DEFAULTS, ...data.output };
      send({ type: "output", output: project.output });
    }
    requestAnimationFrame(() => editor.frameAll());
    toast(`Loaded ${file.name}`);
  } catch (err) {
    toast(`Couldn't load ${file.name}: ${err.message}`, "warn");
  }
});

// Debug handle for the browser console and automated UI tests (tools/ui_smoke.mjs).
window.lightgraph = { get doc() { return doc; }, editor, history };

connect();
