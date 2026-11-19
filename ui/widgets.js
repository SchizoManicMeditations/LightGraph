// Inline controls used inside nodes. Each returns an element and calls
//   onInput(value)  while the value changes (dragging)
//   onCommit(value) once the change is finished (drag released, Enter pressed...)

export function h(tag, attrs = {}, children = []) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === "class") el.className = v;
    else if (k === "text") el.textContent = v;
    else if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else el.setAttribute(k, v);
  }
  for (const c of [].concat(children)) if (c != null) el.append(c);
  return el;
}

function decimals(min, max, step) {
  if (step && step >= 1) return 0;
  if (max - min >= 100) return 0;
  if (max - min >= 10) return 1;
  return 2;
}

export function formatNumber(v, min, max, step, unit) {
  const d = decimals(min, max, step);
  const s = Number(v).toFixed(d);
  return unit ? `${s} ${unit}` : s;
}

/** Blender-style number field: drag sideways to scrub (Shift = fine), click to type. */
export function sliderField({ label, value, min, max, step = 0, unit = "", onInput, onCommit }) {
  let v = Number(value);
  const fill = h("div", { class: "fill" });
  const val = h("span", { class: "fval" });
  const el = h("div", { class: "field", tabindex: "0" }, [fill, h("span", { class: "flabel", text: label }), val]);

  const clamp = (x) => Math.min(max, Math.max(min, x));
  // Without a step, keep 1/1000 of the range (no 283.75005762 in the project file).
  const q = step || Math.pow(10, Math.floor(Math.log10((max - min) / 1000 || 1e-3)));
  const quantize = (x) => +(Math.round(x / q) * q).toFixed(6);
  const show = () => {
    fill.style.width = `${((clamp(v) - min) / (max - min || 1)) * 100}%`;
    val.textContent = formatNumber(v, min, max, step, unit);
  };
  show();

  let start = null;
  el.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || el.querySelector("input")) return;
    e.stopPropagation();
    el.setPointerCapture(e.pointerId);
    start = { x: e.clientX, v, moved: false };
  });
  el.addEventListener("pointermove", (e) => {
    if (!start) return;
    const dx = e.clientX - start.x;
    if (!start.moved && Math.abs(dx) < 3) return;
    start.moved = true;
    const width = el.getBoundingClientRect().width;
    const k = e.shiftKey ? 0.1 : 1;
    v = clamp(quantize(start.v + (dx / width) * (max - min) * k));
    show();
    onInput?.(v);
  });
  el.addEventListener("pointerup", () => {
    if (!start) return;
    const moved = start.moved;
    start = null;
    if (moved) onCommit?.(v);
    else edit();
  });
  el.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !el.querySelector("input")) edit();
  });

  function edit() {
    const input = h("input", { type: "text", value: String(+v.toFixed(4)) });
    el.append(input);
    input.focus();
    input.select();
    let done = false;
    const finish = (apply) => {
      if (done) return;
      done = true;
      const x = parseFloat(input.value);
      input.remove();
      if (apply && Number.isFinite(x)) {
        v = clamp(x);
        show();
        onInput?.(v);
        onCommit?.(v);
      }
      el.focus();
    };
    input.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Enter") finish(true);
      if (e.key === "Escape") finish(false);
    });
    input.addEventListener("blur", () => finish(true));
    input.addEventListener("pointerdown", (e) => e.stopPropagation());
  }

  el.setValue = (x) => {
    v = Number(x);
    show();
  };
  return el;
}

const toHex = (c) =>
  "#" + c.map((x) => Math.round(Math.min(1, Math.max(0, x)) * 255).toString(16).padStart(2, "0")).join("");
const fromHex = (s) => [1, 3, 5].map((i) => parseInt(s.slice(i, i + 2), 16) / 255);
export const cssColor = (c) => `rgb(${c.map((x) => Math.round(Math.min(1, Math.max(0, x)) * 255)).join(",")})`;

/** Color swatch that opens the system color picker. */
export function colorField({ label, value, onInput, onCommit }) {
  let c = value;
  const chip = h("span", { class: "chip" });
  const picker = h("input", { type: "color" });
  const el = h("div", { class: "field color", tabindex: "0" }, [h("span", { class: "flabel", text: label }), chip, picker]);
  const show = () => {
    chip.style.background = cssColor(c);
    picker.value = toHex(c);
  };
  show();
  el.addEventListener("pointerdown", (e) => e.stopPropagation());
  el.addEventListener("click", () => picker.click());
  picker.addEventListener("input", () => {
    c = fromHex(picker.value);
    show();
    onInput?.(c);
  });
  picker.addEventListener("change", () => onCommit?.(c));
  return el;
}

export function selectField({ value, options, onCommit }) {
  const sel = h("select", {}, options.map((o) => h("option", { value: o, text: o })));
  sel.value = value;
  sel.addEventListener("pointerdown", (e) => e.stopPropagation());
  sel.addEventListener("change", () => onCommit?.(sel.value));
  return h("div", { class: "select-wrap" }, [sel]);
}

export function textField({ value, onCommit }) {
  const input = h("input", { class: "text-input", type: "text", value, spellcheck: "false" });
  input.addEventListener("pointerdown", (e) => e.stopPropagation());
  input.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Enter") input.blur();
  });
  input.addEventListener("change", () => onCommit?.(input.value));
  return input;
}
