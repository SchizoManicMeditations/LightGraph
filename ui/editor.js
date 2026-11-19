// The node canvas: renders the graph document, handles pan/zoom, selection, dragging, linking,
// the add menu and live monitor feedback. It edits `doc` in place and reports through `hooks`:
//   hooks.structural()                 nodes/links/positions changed (app saves undo + sends graph)
//   hooks.param(id, key, value, done)  a param changed (done = gesture finished)
//   hooks.poke(id), hooks.view(view), hooks.undo(), hooks.redo(), hooks.toast(msg)

import { h, sliderField, colorField, selectField, textField, cssColor } from "./widgets.js";

const ZOOM_MIN = 0.25;
const ZOOM_MAX = 2;
const GRID = 24;

export function createEditor({ canvas, world, wires, nodesEl, marquee, hooks }) {
  let registry = new Map();
  let templates = []; // ready-wired node groups from the engine (templates.rs)
  let doc = { nodes: [], links: [] };
  const view = { x: 0, y: 0, zoom: 1 };
  const selected = new Set();
  const nodeEls = new Map(); // id -> element
  const outRefs = new Map(); // "id:key" -> {type, sock, readout, meter, swatch}
  const statusEls = new Map(); // id -> element
  const wireEls = new Map(); // link key -> path
  let tempWire = null;
  let mouse = { x: 200, y: 200 }; // last pointer position (client coords)
  let menu = null;

  // ------------------------------------------------------------------ public API

  function setRegistry(defs) {
    registry = new Map(defs.map((d) => [d.type, d]));
  }

  function setTemplates(list) {
    templates = Array.isArray(list) ? list : [];
  }

  function setDoc(next) {
    doc = next;
    for (const id of [...selected]) if (!doc.nodes.some((n) => n.id === id)) selected.delete(id);
    renderAll();
  }

  function setView(v) {
    if (v && Number.isFinite(v.x) && Number.isFinite(v.y) && Number.isFinite(v.zoom)) {
      Object.assign(view, { x: v.x, y: v.y, zoom: clampZoom(v.zoom) });
    }
    applyView();
  }

  // ------------------------------------------------------------------ geometry

  const clampZoom = (z) => Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, z));

  function applyView() {
    world.style.transform = `translate(${view.x}px, ${view.y}px) scale(${view.zoom})`;
    canvas.style.backgroundPosition = `${view.x}px ${view.y}px`;
    canvas.style.backgroundSize = `${GRID * view.zoom}px ${GRID * view.zoom}px`;
  }

  function screenToWorld(cx, cy) {
    const r = canvas.getBoundingClientRect();
    return { x: (cx - r.left - view.x) / view.zoom, y: (cy - r.top - view.y) / view.zoom };
  }

  function sockPos(el) {
    const r = el.getBoundingClientRect();
    return screenToWorld(r.left + r.width / 2, r.top + r.height / 2);
  }

  function curve(a, b) {
    const d = Math.max(40, Math.abs(b.x - a.x) * 0.5);
    return `M ${a.x} ${a.y} C ${a.x + d} ${a.y}, ${b.x - d} ${b.y}, ${b.x} ${b.y}`;
  }

  const linkKey = (l) => `${l.from}:${l.fromSocket}>${l.to}:${l.toSocket}`;
  const sockEl = (id, dir, key) => nodeEls.get(id)?.querySelector(`.sock.${dir}[data-key="${key}"]`);

  // ------------------------------------------------------------------ rendering

  function renderAll() {
    nodesEl.replaceChildren();
    nodeEls.clear();
    outRefs.clear();
    statusEls.clear();
    for (const n of doc.nodes) {
      const el = buildNode(n);
      if (el) {
        nodesEl.append(el);
        nodeEls.set(n.id, el);
      }
    }
    updateWires();
  }

  function paramValue(n, key, fallback) {
    return n.params && n.params[key] !== undefined ? n.params[key] : fallback;
  }

  function setParam(n, key, value, done) {
    n.params = n.params || {};
    n.params[key] = value;
    hooks.param(n.id, key, value, done);
  }

  function buildNode(n) {
    const def = registry.get(n.type);
    if (!def) return null;
    const linked = new Set(doc.links.filter((l) => l.to === n.id).map((l) => l.toSocket));
    const body = h("div", { class: "node-body" });

    for (const o of def.outputs) {
      const sock = h("span", { class: "sock out", "data-type": o.type, "data-key": o.key, "data-node": n.id });
      const row = h("div", { class: "row out" });
      const ref = { type: o.type, sock };
      if (o.type === "value") {
        ref.readout = h("span", { class: "readout" });
        ref.meter = h("i");
        row.append(ref.readout, h("span", { class: "meter" }, [ref.meter]));
      } else if (o.type === "color") {
        ref.swatch = h("span", { class: "swatch-out" });
        row.append(ref.swatch);
      }
      row.append(h("span", { class: "label", text: o.label }), sock);
      body.append(row);
      outRefs.set(`${n.id}:${o.key}`, ref);
    }

    if (def.outputs.length && (def.params.length || def.inputs.length)) body.append(h("div", { class: "sep" }));

    for (const p of def.params) {
      const value = paramValue(n, p.key, p.default);
      const row = h("div", { class: "row" });
      if (p.kind === "number") {
        row.append(sliderField({
          label: p.label, value, min: p.min, max: p.max, step: p.step,
          onInput: (v) => setParam(n, p.key, v, false),
          onCommit: (v) => setParam(n, p.key, v, true),
        }));
      } else if (p.kind === "enum") {
        row.append(h("span", { class: "plabel", text: p.label }),
          selectField({ value, options: p.options, onCommit: (v) => setParam(n, p.key, v, true) }));
      } else {
        row.append(h("span", { class: "plabel", text: p.label }),
          textField({ value, onCommit: (v) => setParam(n, p.key, v, true) }));
      }
      body.append(row);
    }

    for (const i of def.inputs) {
      const sock = h("span", { class: "sock in", "data-type": i.type, "data-key": i.key, "data-node": n.id });
      const row = h("div", { class: "row in" }, [sock]);
      if (!linked.has(i.key) && i.type === "value") {
        row.append(sliderField({
          label: i.label, value: paramValue(n, i.key, i.default), min: i.min, max: i.max, unit: i.unit,
          onInput: (v) => setParam(n, i.key, v, false),
          onCommit: (v) => setParam(n, i.key, v, true),
        }));
      } else if (!linked.has(i.key) && i.type === "color") {
        row.append(colorField({
          label: i.label, value: paramValue(n, i.key, i.default),
          onInput: (v) => setParam(n, i.key, v, false),
          onCommit: (v) => setParam(n, i.key, v, true),
        }));
      } else {
        row.append(h("span", { class: "label", text: i.label }));
      }
      body.append(row);
    }

    if (def.widgets.includes("button")) {
      const btn = h("button", { class: "fire-btn", text: "FIRE" });
      btn.addEventListener("pointerdown", (e) => {
        e.stopPropagation();
        hooks.poke(n.id);
      });
      body.append(h("div", { class: "row" }, [btn]));
    }

    const status = h("div", { class: "node-status" });
    statusEls.set(n.id, status);
    const el = h("div", { class: "node", "data-id": n.id, title: "" }, [
      h("div", { class: "node-head", title: def.description }, [
        h("span", { class: "node-title", text: def.label }),
        h("span", { class: "node-cat", text: def.category }),
      ]),
      body,
      status,
    ]);
    el.style.transform = `translate(${n.x}px, ${n.y}px)`;
    el.classList.toggle("selected", selected.has(n.id));
    return el;
  }

  function updateWires() {
    const seen = new Set();
    for (const l of doc.links) {
      const a = sockEl(l.from, "out", l.fromSocket);
      const b = sockEl(l.to, "in", l.toSocket);
      if (!a || !b) continue;
      const key = linkKey(l);
      seen.add(key);
      let path = wireEls.get(key);
      if (!path) {
        path = document.createElementNS("http://www.w3.org/2000/svg", "path");
        path.classList.add("wire");
        path.dataset.type = a.dataset.type;
        path.dataset.from = `${l.from}:${l.fromSocket}`;
        wires.append(path);
        wireEls.set(key, path);
      }
      path.setAttribute("d", curve(sockPos(a), sockPos(b)));
    }
    for (const [key, path] of wireEls) {
      if (!seen.has(key)) {
        path.remove();
        wireEls.delete(key);
      }
    }
  }

  function refreshSelection() {
    for (const [id, el] of nodeEls) el.classList.toggle("selected", selected.has(id));
  }

  // ------------------------------------------------------------------ monitor

  function flash(el) {
    el.classList.add("fire");
    clearTimeout(el._fireTimer);
    el._fireTimer = setTimeout(() => el.classList.remove("fire"), 110);
  }

  function applyMonitor(nodes) {
    for (const [id, entry] of Object.entries(nodes)) {
      for (const [key, v] of Object.entries(entry.out || {})) {
        const ref = outRefs.get(`${id}:${key}`);
        if (!ref) continue;
        if (ref.type === "trigger" && v > 0) {
          flash(ref.sock);
          for (const path of wires.querySelectorAll(`path[data-from="${id}:${key}"]`)) flash(path);
        } else if (ref.type === "value") {
          ref.readout.textContent = Number(v).toFixed(2);
          ref.meter.style.width = `${Math.max(0, Math.min(1, v)) * 100}%`;
        } else if (ref.type === "color" && Array.isArray(v)) {
          ref.swatch.style.background = cssColor(v);
        }
      }
      const s = statusEls.get(id);
      if (s && s.textContent !== (entry.status || "")) s.textContent = entry.status || "";
    }
  }

  // ------------------------------------------------------------------ edits

  function newId() {
    return "n" + Math.random().toString(36).slice(2, 8);
  }

  function addNode(type, pos) {
    const n = { id: newId(), type, x: Math.round(pos.x), y: Math.round(pos.y), params: {} };
    doc.nodes.push(n);
    return n;
  }

  // Inserts a template with its top-left at `at`. An Ableton In already in the graph on the same
  // channel is reused; the group's output is wired into a WLED Out whose Light input is free.
  function insertTemplate(t, at) {
    const minX = Math.min(...t.nodes.map((n) => n.x));
    const minY = Math.min(...t.nodes.map((n) => n.y));
    const ids = new Map();
    const added = [];
    for (const tn of t.nodes) {
      if (tn.type === "ableton_in") {
        const ch = tn.params?.channel ?? 1;
        const existing = doc.nodes.find((n) => n.type === "ableton_in" && (n.params?.channel ?? 1) == ch);
        if (existing) {
          ids.set(tn.id, existing.id);
          continue;
        }
      }
      const n = {
        id: newId(), type: tn.type,
        x: Math.round(at.x + tn.x - minX), y: Math.round(at.y + tn.y - minY),
        params: JSON.parse(JSON.stringify(tn.params || {})),
      };
      doc.nodes.push(n);
      ids.set(tn.id, n.id);
      added.push(n.id);
    }
    for (const l of t.links) {
      doc.links.push({ from: ids.get(l.from), fromSocket: l.fromSocket, to: ids.get(l.to), toSocket: l.toSocket });
    }
    let wired = false;
    if (t.output) {
      const out = doc.nodes.find((n) => n.type === "wled_out" && !doc.links.some((l) => l.to === n.id && l.toSocket === "light"));
      if (out) wired = connect(ids.get(t.output.node), t.output.socket, out.id, "light");
    }
    selected.clear();
    for (const id of added) selected.add(id);
    renderAll();
    hooks.structural();
    hooks.toast(`Added ${t.label}${wired ? " → WLED Out" : " — mix its last node into your output"}`);
  }

  function wouldCycle(fromNode, toNode) {
    const stack = [toNode];
    const seen = new Set();
    while (stack.length) {
      const id = stack.pop();
      if (id === fromNode) return true;
      if (seen.has(id)) continue;
      seen.add(id);
      for (const l of doc.links) if (l.from === id) stack.push(l.to);
    }
    return false;
  }

  function connect(from, fromSocket, to, toSocket) {
    if (from === to || wouldCycle(from, to)) {
      hooks.toast("That link would make a loop.");
      return false;
    }
    doc.links = doc.links.filter((l) => !(l.to === to && l.toSocket === toSocket));
    doc.links.push({ from, fromSocket, to, toSocket });
    return true;
  }

  function deleteSelected() {
    if (!selected.size) return;
    doc.nodes = doc.nodes.filter((n) => !selected.has(n.id));
    doc.links = doc.links.filter((l) => !selected.has(l.from) && !selected.has(l.to));
    selected.clear();
    renderAll();
    hooks.structural();
  }

  function duplicateSelected() {
    if (!selected.size) return;
    const map = new Map();
    for (const n of doc.nodes.filter((n) => selected.has(n.id))) {
      const copy = JSON.parse(JSON.stringify(n));
      copy.id = newId();
      copy.x += 40;
      copy.y += 40;
      map.set(n.id, copy.id);
      doc.nodes.push(copy);
    }
    for (const l of [...doc.links]) {
      if (map.has(l.from) && map.has(l.to)) {
        doc.links.push({ ...l, from: map.get(l.from), to: map.get(l.to) });
      }
    }
    selected.clear();
    for (const id of map.values()) selected.add(id);
    renderAll();
    hooks.structural();
  }

  function frameAll() {
    const r = canvas.getBoundingClientRect();
    if (!doc.nodes.length) {
      setView({ x: r.width / 2, y: r.height / 2, zoom: 1 });
      hooks.view({ ...view });
      return;
    }
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    for (const n of doc.nodes) {
      const el = nodeEls.get(n.id);
      x0 = Math.min(x0, n.x);
      y0 = Math.min(y0, n.y);
      x1 = Math.max(x1, n.x + (el?.offsetWidth || 214));
      y1 = Math.max(y1, n.y + (el?.offsetHeight || 120));
    }
    const pad = 60;
    const zoom = clampZoom(Math.min((r.width - pad * 2) / (x1 - x0), (r.height - pad * 2) / (y1 - y0), 1.2));
    setView({ zoom, x: r.width / 2 - ((x0 + x1) / 2) * zoom, y: r.height / 2 - ((y0 + y1) / 2) * zoom });
    hooks.view({ ...view });
  }

  // ------------------------------------------------------------------ pointer interactions

  let drag = null;

  canvas.addEventListener("contextmenu", (e) => e.preventDefault());

  canvas.addEventListener("pointerdown", (e) => {
    closeMenu();
    canvas.focus({ preventScroll: true });
    const sock = e.target.closest(".sock");
    const nodeEl = e.target.closest(".node");

    if (e.button === 1 || (e.button === 0 && !sock && !nodeEl && !e.shiftKey && !e.ctrlKey && !e.metaKey)) {
      drag = { kind: "pan", x: e.clientX, y: e.clientY, vx: view.x, vy: view.y, moved: false };
      canvas.classList.add("panning");
    } else if (e.button === 2 && !nodeEl) {
      e.stopPropagation(); // don't let the window's outside-click handler close it again
      openAddMenu(e.clientX, e.clientY);
      return;
    } else if (e.button === 0 && sock) {
      startLink(sock, e);
    } else if (e.button === 0 && nodeEl) {
      const id = nodeEl.dataset.id;
      if (e.shiftKey || e.ctrlKey) {
        selected.has(id) ? selected.delete(id) : selected.add(id);
      } else if (!selected.has(id)) {
        selected.clear();
        selected.add(id);
      }
      refreshSelection();
      const starts = doc.nodes.filter((n) => selected.has(n.id)).map((n) => ({ n, x: n.x, y: n.y }));
      drag = { kind: "nodes", x: e.clientX, y: e.clientY, starts, moved: false };
    } else if (e.button === 0) {
      const p = screenToWorld(e.clientX, e.clientY);
      drag = { kind: "marquee", cx: e.clientX, cy: e.clientY, p, additive: true };
    } else {
      return;
    }
    canvas.setPointerCapture(e.pointerId);
    e.preventDefault();
  });

  canvas.addEventListener("pointermove", (e) => {
    mouse = { x: e.clientX, y: e.clientY };
    if (!drag) return;
    if (drag.kind === "pan") {
      const dx = e.clientX - drag.x, dy = e.clientY - drag.y;
      if (Math.abs(dx) + Math.abs(dy) > 2) drag.moved = true;
      view.x = drag.vx + dx;
      view.y = drag.vy + dy;
      applyView();
    } else if (drag.kind === "nodes") {
      const dx = (e.clientX - drag.x) / view.zoom, dy = (e.clientY - drag.y) / view.zoom;
      if (Math.abs(dx) + Math.abs(dy) > 1) drag.moved = true;
      for (const s of drag.starts) {
        s.n.x = Math.round(s.x + dx);
        s.n.y = Math.round(s.y + dy);
        const el = nodeEls.get(s.n.id);
        if (el) el.style.transform = `translate(${s.n.x}px, ${s.n.y}px)`;
      }
      updateWires();
    } else if (drag.kind === "link") {
      moveLink(e);
    } else if (drag.kind === "marquee") {
      const r = canvas.getBoundingClientRect();
      const x0 = Math.min(drag.cx, e.clientX), y0 = Math.min(drag.cy, e.clientY);
      Object.assign(marquee.style, {
        left: `${x0 - r.left}px`, top: `${y0 - r.top}px`,
        width: `${Math.abs(e.clientX - drag.cx)}px`, height: `${Math.abs(e.clientY - drag.cy)}px`,
      });
      marquee.hidden = false;
      const a = drag.p, b = screenToWorld(e.clientX, e.clientY);
      const [wx0, wx1] = [Math.min(a.x, b.x), Math.max(a.x, b.x)];
      const [wy0, wy1] = [Math.min(a.y, b.y), Math.max(a.y, b.y)];
      selected.clear();
      for (const n of doc.nodes) {
        const el = nodeEls.get(n.id);
        const w = el?.offsetWidth || 214, hgt = el?.offsetHeight || 100;
        if (n.x < wx1 && n.x + w > wx0 && n.y < wy1 && n.y + hgt > wy0) selected.add(n.id);
      }
      refreshSelection();
    }
  });

  canvas.addEventListener("pointerup", (e) => {
    if (!drag) return;
    const d = drag;
    drag = null;
    canvas.classList.remove("panning");
    if (d.kind === "pan") {
      if (!d.moved && e.button === 0) {
        selected.clear();
        refreshSelection();
      }
      if (d.moved) hooks.view({ ...view });
    } else if (d.kind === "nodes") {
      if (d.moved) hooks.structural();
    } else if (d.kind === "link") {
      endLink(e, d);
    } else if (d.kind === "marquee") {
      marquee.hidden = true;
    }
  });

  canvas.addEventListener("wheel", (e) => {
    if (e.target.closest(".menu")) return;
    e.preventDefault();
    const r = canvas.getBoundingClientRect();
    const px = e.clientX - r.left, py = e.clientY - r.top;
    const z = clampZoom(view.zoom * Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0015)));
    view.x = px - ((px - view.x) * z) / view.zoom;
    view.y = py - ((py - view.y) * z) / view.zoom;
    view.zoom = z;
    applyView();
    clearTimeout(canvas._viewTimer);
    canvas._viewTimer = setTimeout(() => hooks.view({ ...view }), 300);
  }, { passive: false });

  // ------------------------------------------------------------------ linking

  function startLink(sock, e) {
    const id = sock.dataset.node, key = sock.dataset.key, type = sock.dataset.type;
    let from = null, to = null, detached = false;
    if (sock.classList.contains("out")) {
      from = { id, key, type };
    } else {
      const existing = doc.links.find((l) => l.to === id && l.toSocket === key);
      if (existing) {
        // Pick the wire up off this input and carry it from its source.
        doc.links = doc.links.filter((l) => l !== existing);
        detached = existing;
        from = { id: existing.from, key: existing.fromSocket, type };
        updateWires();
      } else {
        to = { id, key, type };
      }
    }
    tempWire = document.createElementNS("http://www.w3.org/2000/svg", "path");
    tempWire.classList.add("wire", "temp");
    tempWire.dataset.type = type;
    wires.append(tempWire);
    drag = { kind: "link", from, to, type, detached, target: null };
    document.body.classList.add("linking");
    for (const s of nodesEl.querySelectorAll(".sock")) {
      s.classList.toggle("dim", !compatible(drag, s));
    }
    moveLink(e);
  }

  function compatible(d, s) {
    if (s.dataset.type !== d.type) return false;
    if (d.from) return s.classList.contains("in") && s.dataset.node !== d.from.id;
    return s.classList.contains("out") && s.dataset.node !== d.to.id;
  }

  function moveLink(e) {
    const p = screenToWorld(e.clientX, e.clientY);
    const under = document.elementFromPoint(e.clientX, e.clientY)?.closest(".sock");
    const target = under && compatible(drag, under) ? under : null;
    if (drag.target && drag.target !== target) drag.target.classList.remove("target");
    if (target) target.classList.add("target");
    drag.target = target;
    if (drag.from) {
      const a = sockPos(sockEl(drag.from.id, "out", drag.from.key));
      tempWire.setAttribute("d", curve(a, target ? sockPos(target) : p));
    } else {
      const b = sockPos(sockEl(drag.to.id, "in", drag.to.key));
      tempWire.setAttribute("d", curve(target ? sockPos(target) : p, b));
    }
  }

  function endLink(e, d) {
    tempWire?.remove();
    tempWire = null;
    document.body.classList.remove("linking");
    for (const s of nodesEl.querySelectorAll(".sock.dim, .sock.target")) s.classList.remove("dim", "target");
    const t = d.target;
    if (t) {
      const ok = d.from
        ? connect(d.from.id, d.from.key, t.dataset.node, t.dataset.key)
        : connect(t.dataset.node, t.dataset.key, d.to.id, d.to.key);
      if (!ok && d.detached) doc.links.push(d.detached);
      renderAll();
      hooks.structural();
    } else if (d.detached) {
      // Dropped a picked-up wire on empty space: it's removed.
      renderAll();
      hooks.structural();
    } else {
      openAddMenu(e.clientX, e.clientY, d.from ? { from: d.from } : { to: d.to });
    }
  }

  // ------------------------------------------------------------------ add menu

  // Blender-style Shift+A: browse categories (each opens a flyout of its nodes) or just start
  // typing to search every node. Keyboard: ↑↓ move, → / Enter open a category, ← back, Enter add.
  function openAddMenu(cx, cy, pending = null) {
    closeMenu();
    const at = screenToWorld(cx, cy);
    const defs = [...registry.values()].filter((d) => {
      if (pending?.from) return d.inputs.some((i) => i.type === pending.from.type);
      if (pending?.to) return d.outputs.some((o) => o.type === pending.to.type);
      return true;
    });
    // Templates appear as their own folder (not when adding from a dragged wire).
    if (!pending) {
      for (const t of templates) {
        defs.push({ type: `template:${t.key}`, label: t.label, category: "Templates", description: t.description,
          inputs: [], outputs: [{ type: "field" }], template: t });
      }
    }
    const categories = [...new Set(defs.map((d) => d.category))];
    const input = h("input", { type: "text", placeholder: pending ? "Search to add and connect…" : "Search…", spellcheck: "false" });
    const title = h("div", { class: "menu-title", text: pending ? "Add & Connect" : "Add" });
    const list = h("div", { class: "menu-list" });
    const el = h("div", { class: "menu" }, [title, input, list]);
    const sub = h("div", { class: "menu sub" });
    sub.hidden = true;
    document.body.append(el, sub);
    const x = Math.min(cx, window.innerWidth - 270), y = Math.min(cy, window.innerHeight - 430);
    el.style.left = `${Math.max(8, x)}px`;
    el.style.top = `${Math.max(8, y)}px`;

    // col 0 = main list (categories or search results), col 1 = the category flyout.
    let mainRows = [], subRows = [], col = 0, activeMain = 0, activeSub = 0, openCat = null;

    const nodeItem = (d, onEnter) => {
      const types = [...new Set(d.outputs.map((o) => o.type))];
      const item = h("div", { class: "menu-item", title: d.description }, [
        h("span", { class: "mi-label", text: d.label }),
        h("span", { class: "mi-dots" }, types.map((t) => {
          const i = h("i");
          i.style.setProperty("--c", `var(--t-${t})`);
          return i;
        })),
      ]);
      item.addEventListener("pointerenter", onEnter);
      item.addEventListener("pointerdown", (e) => {
        e.stopPropagation();
        pick(d);
      });
      return item;
    };

    const highlight = () => {
      mainRows.forEach((r, i) => {
        r.el.classList.toggle("active", col === 0 && i === activeMain);
        r.el.classList.toggle("open", r.cat != null && r.cat === openCat);
      });
      subRows.forEach((r, i) => r.el.classList.toggle("active", col === 1 && i === activeSub));
      (col === 0 ? mainRows[activeMain] : subRows[activeSub])?.el.scrollIntoView({ block: "nearest" });
    };

    const openFlyout = (cat) => {
      if (openCat === cat && !sub.hidden) return;
      openCat = cat;
      sub.replaceChildren(h("div", { class: "menu-cat", text: cat }));
      subRows = [];
      for (const d of defs.filter((d) => d.category === cat)) {
        const index = subRows.length;
        const item = nodeItem(d, () => { col = 1; activeSub = index; highlight(); });
        sub.append(item);
        subRows.push({ el: item, def: d });
      }
      sub.hidden = false;
      const row = mainRows.find((r) => r.cat === cat)?.el.getBoundingClientRect();
      const mr = el.getBoundingClientRect();
      const left = mr.right + 4 + 250 > window.innerWidth ? mr.left - 254 : mr.right + 4;
      sub.style.left = `${left}px`;
      sub.style.top = `${Math.max(8, Math.min((row?.top ?? mr.top) - 34, window.innerHeight - sub.offsetHeight - 8))}px`;
      activeSub = 0;
    };
    const closeFlyout = () => {
      openCat = null;
      sub.hidden = true;
      subRows = [];
      col = 0;
    };

    const render = () => {
      const q = input.value.trim().toLowerCase();
      list.replaceChildren();
      mainRows = [];
      closeFlyout();
      if (!q) {
        // Browse: one row per category.
        for (const cat of categories) {
          const count = defs.filter((d) => d.category === cat).length;
          const index = mainRows.length;
          const row = h("div", { class: "menu-item menu-folder" }, [
            h("span", { class: "mi-label", text: cat }),
            h("span", { class: "mi-count", text: String(count) }),
            h("span", { class: "mi-arrow", text: "›" }),
          ]);
          row.addEventListener("pointerenter", () => {
            col = 0;
            activeMain = index;
            openFlyout(cat);
            highlight();
          });
          row.addEventListener("pointerdown", (e) => e.stopPropagation());
          list.append(row);
          mainRows.push({ el: row, cat });
        }
      } else {
        // Search: flat results under category headings.
        let cat = null;
        for (const d of defs.filter((d) => `${d.label} ${d.category} ${d.description}`.toLowerCase().includes(q))) {
          if (d.category !== cat) {
            cat = d.category;
            list.append(h("div", { class: "menu-cat", text: cat }));
          }
          const index = mainRows.length;
          const row = nodeItem(d, () => { activeMain = index; highlight(); });
          list.append(row);
          mainRows.push({ el: row, def: d });
        }
        if (!mainRows.length) list.append(h("div", { class: "menu-empty", text: "No matching nodes" }));
      }
      activeMain = 0;
      highlight();
    };

    const pick = (def) => {
      closeMenu();
      if (def.template) return insertTemplate(def.template, at);
      const n = addNode(def.type, pending ? { x: at.x + (pending.from ? 30 : -244), y: at.y - 20 } : at);
      if (pending?.from) {
        const i = def.inputs.find((i) => i.type === pending.from.type);
        if (i) connect(pending.from.id, pending.from.key, n.id, i.key);
      } else if (pending?.to) {
        const o = def.outputs.find((o) => o.type === pending.to.type);
        if (o) connect(n.id, o.key, pending.to.id, pending.to.key);
      }
      selected.clear();
      selected.add(n.id);
      renderAll();
      hooks.structural();
    };

    const enter = () => {
      if (col === 1) return subRows[activeSub] && pick(subRows[activeSub].def);
      const row = mainRows[activeMain];
      if (!row) return;
      if (row.def) return pick(row.def);
      openFlyout(row.cat);
      col = 1;
      highlight();
    };

    const move = (dir) => {
      if (col === 1) {
        activeSub = Math.max(0, Math.min(subRows.length - 1, activeSub + dir));
      } else {
        activeMain = Math.max(0, Math.min(mainRows.length - 1, activeMain + dir));
        if (mainRows[activeMain]?.cat) openFlyout(mainRows[activeMain].cat);
      }
      highlight();
    };

    input.addEventListener("input", render);
    input.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "ArrowDown") { move(1); e.preventDefault(); }
      else if (e.key === "ArrowUp") { move(-1); e.preventDefault(); }
      else if (e.key === "ArrowRight" && col === 0 && mainRows[activeMain]?.cat) { enter(); e.preventDefault(); }
      else if (e.key === "ArrowLeft" && col === 1) { col = 0; highlight(); e.preventDefault(); }
      else if (e.key === "Enter") { enter(); e.preventDefault(); }
      else if (e.key === "Escape") {
        if (col === 1) { col = 0; highlight(); } else closeMenu();
      }
    });
    // Clicking inside either panel keeps typing focus in the search box.
    for (const m of [el, sub]) {
      m.addEventListener("pointerdown", (e) => {
        e.stopPropagation();
        if (e.target !== input) requestAnimationFrame(() => input.focus());
      });
    }
    menu = { el, sub, contains: (t) => el.contains(t) || sub.contains(t) };
    render();
    if (!pending && categories.length) openFlyout(categories[0]);
    highlight();
    input.focus();
  }

  function closeMenu() {
    if (menu) {
      menu.el.remove();
      menu.sub.remove();
      menu = null;
    }
  }

  window.addEventListener("pointerdown", (e) => {
    if (menu && !menu.contains(e.target)) closeMenu();
  });

  // ------------------------------------------------------------------ keyboard

  window.addEventListener("keydown", (e) => {
    if (e.target.closest?.("input, select, textarea")) return;
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    if (e.shiftKey && k === "a") {
      openAddMenu(mouse.x, mouse.y);
      e.preventDefault();
    } else if (!mod && (k === "x" || k === "delete" || k === "backspace")) {
      deleteSelected();
      e.preventDefault();
    } else if (mod && k === "d") {
      duplicateSelected();
      e.preventDefault();
    } else if (mod && k === "z") {
      e.shiftKey ? hooks.redo() : hooks.undo();
      e.preventDefault();
    } else if (mod && k === "y") {
      hooks.redo();
      e.preventDefault();
    } else if (mod && k === "a") {
      doc.nodes.forEach((n) => selected.add(n.id));
      refreshSelection();
      e.preventDefault();
    } else if (!mod && (k === "home" || k === "f")) {
      frameAll();
      e.preventDefault();
    } else if (k === "escape") {
      closeMenu();
      selected.clear();
      refreshSelection();
    }
  });

  window.addEventListener("resize", updateWires);
  applyView();

  return {
    setRegistry, setTemplates, setDoc, setView, applyMonitor, frameAll, updateWires,
    openAddMenu: () => {
      const r = canvas.getBoundingClientRect();
      openAddMenu(r.left + r.width / 2 - 130, r.top + 80);
    },
    get view() { return { ...view }; },
  };
}
