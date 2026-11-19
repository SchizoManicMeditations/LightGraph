// UI smoke test: drives the editor in headless Chrome over the DevTools protocol with real mouse
// and keyboard events, and checks the graph document and the engine's autosaved project.
//
//   1. start the engine on a throwaway project:
//        engine/target/debug/lightgraph --project <tmp>/smoke.json --no-browser
//   2. node tools/ui_smoke.mjs <tmp>/smoke.json
//
// Needs Node 22+ (built-in WebSocket) and Chrome or Edge. Set CHROME=path to override.

import { spawn } from "node:child_process";
import { existsSync, readFileSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const projectPath = process.argv[2];
const URL_ = process.env.LIGHTGRAPH_URL || "http://127.0.0.1:7700/";
const candidates = [
  process.env.CHROME,
  "C:/Program Files/Google/Chrome/Application/chrome.exe",
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
  "/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser",
].filter(Boolean);
const chromePath = candidates.find((p) => existsSync(p));
if (!chromePath) throw new Error("no Chrome/Edge found; set CHROME=path");

const port = 9333;
const profile = mkdtempSync(join(tmpdir(), "lg-smoke-"));
const chrome = spawn(chromePath, [
  "--headless=new", `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`,
  "--window-size=1600,1000", "--no-first-run", URL_,
], { stdio: "ignore" });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failures = 0;
function check(name, ok, detail = "") {
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${detail ? "  — " + detail : ""}`);
  if (!ok) failures++;
}

async function target() {
  for (let i = 0; i < 50; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      const page = list.find((t) => t.type === "page" && t.url.startsWith(URL_));
      if (page) return page.webSocketDebuggerUrl;
    } catch {}
    await sleep(200);
  }
  throw new Error("Chrome didn't open the page");
}

const ws = new WebSocket(await target());
await new Promise((r) => (ws.onopen = r));
let nextId = 1;
const pending = new Map();
ws.onmessage = (e) => {
  const m = JSON.parse(e.data);
  if (m.id && pending.has(m.id)) {
    pending.get(m.id)(m);
    pending.delete(m.id);
  }
};
const cdp = (method, params = {}) =>
  new Promise((resolve) => {
    const id = nextId++;
    pending.set(id, resolve);
    ws.send(JSON.stringify({ id, method, params }));
  });
const evaluate = async (expr) => {
  const r = await cdp("Runtime.evaluate", { expression: expr, returnByValue: true, awaitPromise: true });
  if (r.result?.exceptionDetails) throw new Error(JSON.stringify(r.result.exceptionDetails));
  return r.result?.result?.value;
};
const center = (selector) =>
  evaluate(`(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return null;
    const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
const mouse = (type, x, y, extra = {}) =>
  cdp("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1, ...extra });
async function dragTo(from, to, steps = 8) {
  await mouse("mouseMoved", from.x, from.y, { buttons: 0 });
  await mouse("mousePressed", from.x, from.y);
  for (let i = 1; i <= steps; i++) {
    await mouse("mouseMoved", from.x + ((to.x - from.x) * i) / steps, from.y + ((to.y - from.y) * i) / steps);
  }
  await mouse("mouseReleased", to.x, to.y);
  await sleep(80);
}
const key = async (key, code, modifiers = 0, text) => {
  await cdp("Input.dispatchKeyEvent", { type: "keyDown", key, code, modifiers, text });
  await cdp("Input.dispatchKeyEvent", { type: "keyUp", key, code, modifiers });
  await sleep(50);
};
const typeText = async (s) => {
  for (const ch of s) await cdp("Input.dispatchKeyEvent", { type: "char", text: ch });
  await sleep(80);
};
const doc = () => evaluate("JSON.parse(JSON.stringify(window.lightgraph.doc))");
const sock = (node, dir, key) => `.node[data-id="${node}"] .sock.${dir}[data-key="${key}"]`;

try {
  await cdp("Runtime.enable");
  const errors = [];
  ws.addEventListener("message", (e) => {
    const m = JSON.parse(e.data);
    if (m.method === "Runtime.exceptionThrown") errors.push(m.params.exceptionDetails.exception?.description);
  });
  for (let i = 0; i < 40 && !(await evaluate("!!document.querySelector('.node')")); i++) await sleep(150);
  check("nodes rendered", await evaluate("document.querySelectorAll('.node').length") === 9);
  check("wires rendered", await evaluate("document.querySelectorAll('#wires path.wire').length") === 10);

  // 1. Re-link: drag Ableton Mid Hit onto Strobe Pulse (replaces the Low Hit wire).
  await dragTo(await center(sock("ableton", "out", "mid_hit")), await center(sock("strobe", "in", "pulse")));
  let d = await doc();
  const pulse = d.links.filter((l) => l.to === "strobe" && l.toSocket === "pulse");
  check("drag output -> input links", pulse.length === 1 && pulse[0].fromSocket === "mid_hit", JSON.stringify(pulse));

  // 2. Type mismatch: Low Level (value) onto Strobe Color (color) must not link.
  await dragTo(await center(sock("ableton", "out", "low_env")), await center(sock("strobe", "in", "color")));
  d = await doc();
  check("type mismatch rejected", !d.links.some((l) => l.to === "strobe" && l.toSocket === "color"));

  // 3. Drop a wire on empty space -> add menu -> search -> Enter adds a connected node.
  const from = await center(sock("ableton", "out", "high_hit"));
  await dragTo(from, { x: from.x + 40, y: from.y + 380 });
  check("add menu opens on empty drop", await evaluate("!!document.querySelector('.menu')"));
  await typeText("envel");
  await key("Enter", "Enter");
  d = await doc();
  const env = d.nodes.find((n) => n.type === "envelope");
  check("menu adds node", !!env);
  check("new node auto-linked", !!env && d.links.some((l) => l.to === env.id && l.toSocket === "trigger" && l.fromSocket === "high_hit"));

  // 3b. Shift+A browse: Enter opens the first category's flyout, ↓ + Enter adds its 2nd node.
  const canvasPt = await center("#canvas");
  await mouse("mouseMoved", canvasPt.x + 300, canvasPt.y + 250, { buttons: 0 });
  await key("A", "KeyA", 8, "A");
  check("Shift+A opens browse menu", await evaluate("document.querySelectorAll('.menu-folder').length") >= 5);
  check("first category flyout is open", await evaluate("!document.querySelector('.menu.sub').hidden"));
  const countBefore = (await doc()).nodes.length;
  await key("Enter", "Enter");
  await key("ArrowDown", "ArrowDown");
  await key("Enter", "Enter");
  d = await doc();
  check("browse + Enter adds the node", d.nodes.length === countBefore + 1 && d.nodes.at(-1).type === "osc_in", d.nodes.at(-1).type);
  check("menu closed after adding", await evaluate("!document.querySelector('.menu')"));
  await key("z", "KeyZ", 2);

  // 4. Undo removes it, redo brings it back.
  await key("z", "KeyZ", 2);
  d = await doc();
  check("undo", !d.nodes.some((n) => n.type === "envelope"));
  await key("z", "KeyZ", 2 | 8);
  d = await doc();
  check("redo", d.nodes.some((n) => n.type === "envelope"));

  // 5. Pick a wire up off an input and drop it on empty space -> link removed.
  const onInput = await center(sock("out", "in", "light"));
  await dragTo(onInput, { x: onInput.x - 120, y: onInput.y + 260 });
  d = await doc();
  check("detach wire removes link", !d.links.some((l) => l.to === "out"));
  await key("z", "KeyZ", 2);

  // 6. Scrub the Strobe Length field and check the engine saved it.
  const field = await evaluate(`(() => { const rows = [...document.querySelectorAll('.node[data-id="strobe"] .field')];
    const f = rows.find(r => r.textContent.includes('Length')); const r = f.getBoundingClientRect();
    return { x: r.left + 20, y: r.top + r.height / 2, w: r.width }; })()`);
  await dragTo(field, { x: field.x + field.w * 0.25, y: field.y });
  d = await doc();
  const len = d.nodes.find((n) => n.id === "strobe").params.length;
  check("slider scrub changes param", len > 100, `length=${len}`);

  // 7. Select + delete with X, then node count.
  const head = await center('.node[data-id="lfo"] .node-head');
  await mouse("mousePressed", head.x, head.y);
  await mouse("mouseReleased", head.x, head.y);
  await key("x", "KeyX", 0, "x");
  d = await doc();
  check("X deletes selected node", !d.nodes.some((n) => n.id === "lfo") && !d.links.some((l) => l.from === "lfo"));

  // 8. Node drag moves it.
  const before = d.nodes.find((n) => n.id === "fill");
  const fh = await center('.node[data-id="fill"] .node-head');
  await dragTo(fh, { x: fh.x + 50, y: fh.y + 30 });
  d = await doc();
  const after = d.nodes.find((n) => n.id === "fill");
  check("node drag", Math.abs(after.x - before.x - 50 / (await evaluate("window.lightgraph.editor.view.zoom"))) < 2);

  // 9. Autosave reached the engine.
  if (projectPath) {
    await sleep(1600);
    const saved = JSON.parse(readFileSync(projectPath, "utf8"));
    check("engine autosaved the edits",
      !saved.graph.nodes.some((n) => n.id === "lfo") && saved.graph.nodes.some((n) => n.type === "envelope")
      && saved.graph.nodes.find((n) => n.id === "strobe").params.length > 100);
  }
  check("no page exceptions", errors.length === 0, errors.join(" | "));
} finally {
  ws.close();
  chrome.kill();
  await sleep(500);
  try { rmSync(profile, { recursive: true, force: true }); } catch {}
}
console.log(failures ? `\n${failures} check(s) failed` : "\nall UI checks passed");
process.exit(failures ? 1 : 0);
