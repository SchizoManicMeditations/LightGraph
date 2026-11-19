// Stage preview: draws the tubes as glowing light columns from the engine's binary frames
// ([1, tubes u16 LE, pixels/tube u16 LE, R,G,B, ...], pixel 0 = bottom of tube 1).

export function createPreview(canvas, meta) {
  const ctx = canvas.getContext("2d");
  let frame = null;
  let dirty = true;

  function resize() {
    const dpr = window.devicePixelRatio || 1;
    const r = canvas.getBoundingClientRect();
    canvas.width = Math.max(1, Math.round(r.width * dpr));
    canvas.height = Math.max(1, Math.round(r.height * dpr));
    dirty = true;
  }
  new ResizeObserver(resize).observe(canvas);

  function push(buffer) {
    const v = new DataView(buffer);
    if (v.getUint8(0) !== 1) return;
    const tubes = v.getUint16(1, true);
    const ppt = v.getUint16(3, true);
    frame = { tubes, ppt, rgb: new Uint8Array(buffer, 5) };
    dirty = true;
  }

  function draw() {
    requestAnimationFrame(draw);
    if (!dirty || !canvas.width) return;
    dirty = false;
    const dpr = window.devicePixelRatio || 1;
    const W = canvas.width / dpr, H = canvas.height / dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.globalCompositeOperation = "source-over";
    ctx.filter = "none";
    ctx.fillStyle = "#070709";
    ctx.fillRect(0, 0, W, H);
    if (!frame) return;

    const { tubes, ppt, rgb } = frame;
    if (meta) meta.textContent = `${tubes} × ${ppt}`;
    const top = 28, bottom = 64, side = 22;
    const th = Math.max(10, H - top - bottom);
    const slot = (W - side * 2) / tubes;
    const tw = Math.max(4, Math.min(18, slot * 0.38));
    const ph = th / ppt;
    const px = (t, i) => {
      const k = (t * ppt + i) * 3;
      return [rgb[k] || 0, rgb[k + 1] || 0, rgb[k + 2] || 0];
    };
    const cx = (t) => side + slot * (t + 0.5);

    // 1. Wide soft glow around each lit pixel.
    ctx.globalCompositeOperation = "lighter";
    ctx.filter = `blur(${Math.max(6, tw * 0.9)}px)`;
    for (let t = 0; t < tubes; t++) {
      for (let i = 0; i < ppt; i++) {
        const [r, g, b] = px(t, i);
        if (r + g + b < 6) continue;
        ctx.fillStyle = `rgba(${r},${g},${b},0.55)`;
        ctx.fillRect(cx(t) - tw * 1.4, top + th - (i + 1) * ph, tw * 2.8, ph + 0.5);
      }
    }

    // 2. Floor bounce: the bottom tenth of each tube lights the floor.
    ctx.filter = "blur(10px)";
    for (let t = 0; t < tubes; t++) {
      let r = 0, g = 0, b = 0;
      const n = Math.max(1, Math.round(ppt / 10));
      for (let i = 0; i < n; i++) {
        const c = px(t, i);
        r += c[0] / n; g += c[1] / n; b += c[2] / n;
      }
      if (r + g + b < 6) continue;
      ctx.fillStyle = `rgba(${r | 0},${g | 0},${b | 0},0.5)`;
      ctx.beginPath();
      ctx.ellipse(cx(t), top + th + 14, slot * 0.45, 7, 0, 0, Math.PI * 2);
      ctx.fill();
    }

    // 3. Tube bodies, then the crisp pixels on top.
    ctx.filter = "none";
    ctx.globalCompositeOperation = "source-over";
    for (let t = 0; t < tubes; t++) {
      ctx.fillStyle = "rgba(255,255,255,0.025)";
      ctx.strokeStyle = "rgba(255,255,255,0.08)";
      ctx.lineWidth = 1;
      roundRect(ctx, cx(t) - tw / 2 - 2, top - 2, tw + 4, th + 4, Math.min(8, tw / 2 + 2));
      ctx.fill();
      ctx.stroke();
    }
    ctx.globalCompositeOperation = "lighter";
    for (let t = 0; t < tubes; t++) {
      for (let i = 0; i < ppt; i++) {
        const [r, g, b] = px(t, i);
        if (r + g + b < 3) continue;
        ctx.fillStyle = `rgb(${r},${g},${b})`;
        ctx.fillRect(cx(t) - tw / 2, top + th - (i + 1) * ph, tw, Math.max(1, ph - (ph > 3 ? 0.6 : 0)));
      }
    }

    // 4. Tube numbers.
    ctx.globalCompositeOperation = "source-over";
    ctx.fillStyle = "#4a4a52";
    ctx.font = "600 10px system-ui, sans-serif";
    ctx.textAlign = "center";
    for (let t = 0; t < tubes; t++) ctx.fillText(String(t + 1), cx(t), H - 18);
  }

  function roundRect(c, x, y, w, h, r) {
    c.beginPath();
    c.moveTo(x + r, y);
    c.arcTo(x + w, y, x + w, y + h, r);
    c.arcTo(x + w, y + h, x, y + h, r);
    c.arcTo(x, y + h, x, y, r);
    c.arcTo(x, y, x + w, y, r);
    c.closePath();
  }

  requestAnimationFrame(draw);
  return { push };
}
