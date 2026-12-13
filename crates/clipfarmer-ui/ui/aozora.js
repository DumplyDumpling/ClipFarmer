// Aozora – die beweglichen Teile des gleichnamigen Designs: Himmel, eigene
// Titelleiste, Aufnahme-Anzeige, Hinweise, Flug-Animationen und das Lineal der
// Zeitleiste. Hört nur auf die cf:…-Ereignisse aus app.js; in anderen Designs
// passiert hier nichts Sichtbares.
'use strict';

(() => {
  const { invoke } = window.__TAURI__.core;
  const root = document.documentElement;
  const $ = (id) => document.getElementById(id);
  const NS = 'http://www.w3.org/2000/svg';
  const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const active = () => root.dataset.design === 'aozora';
  const motion = () => active() && !root.classList.contains('reduce-motion')
    && !matchMedia('(prefers-reduced-motion: reduce)').matches;
  const rand = (a, b) => a + Math.random() * (b - a);
  const fmtTime = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;

  // ------------------------------------------------------------ Symbole
  // Linien-Symbole (24er Raster) als CSS-Masken: --i-name
  const ICONS = {
    refresh: '<path d="M20 12a8 8 0 0 1-14.3 4.9M4 12a8 8 0 0 1 14.3-4.9"/><path d="M18.6 3v4.2h-4.2M5.4 21v-4.2h4.2"/>',
    folder: '<path d="M3.5 7.5a2 2 0 0 1 2-2h3.8l2 2.2h7.2a2 2 0 0 1 2 2v7.8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>',
    checks: '<path d="M3.5 12.5 7 16l7-8M11 15.5l1 1L20.5 7"/>',
    x: '<path d="m6.5 6.5 11 11M17.5 6.5l-11 11"/>',
    unstar: '<path d="m12 4 2.4 4.9 5.4.8-3.9 3.8.9 5.4-4.8-2.6-4.8 2.6.9-5.4-3.9-3.8 5.4-.8z"/><path d="m4 4 16 16"/>',
    trash: '<path d="M4.5 7h15M9.5 7V4.5h5V7M6.5 7l.9 12.5h9.2L17.5 7M10 11v5M14 11v5"/>',
    pencil: '<path d="m4.5 19.5 1-4.5L15.8 4.7a1.8 1.8 0 0 1 2.5 0l1 1a1.8 1.8 0 0 1 0 2.5L9 18.5zM13.5 7l3.5 3.5"/>',
    copy: '<rect x="8.5" y="8.5" width="11" height="11" rx="2.2"/><path d="M15.5 8.5V6.2a1.7 1.7 0 0 0-1.7-1.7H6.2a1.7 1.7 0 0 0-1.7 1.7v7.6a1.7 1.7 0 0 0 1.7 1.7h2.3"/>',
    bolt: '<path d="M13 3.5 5.5 13.5h6l-1 7 7.5-10h-6z"/>',
    gem: '<path d="m12 3.5 1.9 6.6 6.6 1.9-6.6 1.9-1.9 6.6-1.9-6.6L3.5 12l6.6-1.9z"/>',
    plane: '<path d="M20.5 3.5 3.5 10.3l6.6 2.7 2.7 6.6z"/><path d="M20.5 3.5 10.1 13"/>',
    play: '<path d="M8 5.5v13l10.5-6.5z"/>',
    check: '<path d="m5 12.5 4.5 4.5L19 7.5"/>',
    undo: '<path d="M9 14.5 4.5 10 9 5.5"/><path d="M4.5 10H14a5.5 5.5 0 0 1 0 11h-3"/>',
    reset: '<path d="M4.5 12a7.5 7.5 0 1 0 2.2-5.3"/><path d="M4.5 4v4h4"/>',
    capture: '<path d="M4 8.5V6a2 2 0 0 1 2-2h2.5M15.5 4H18a2 2 0 0 1 2 2v2.5M20 15.5V18a2 2 0 0 1-2 2h-2.5M8.5 20H6a2 2 0 0 1-2-2v-2.5"/><circle cx="12" cy="12" r="3.3" fill="#000"/>',
    expand: '<path d="M3.5 12h17M7 8.5 3.5 12 7 15.5M17 8.5l3.5 3.5-3.5 3.5"/>',
    in: '<path d="M8 5H5.5v14H8"/><path d="M19.5 12H10m4-4-4 4 4 4"/>',
    out: '<path d="M16 5h2.5v14H16"/><path d="M4.5 12H14m-4-4 4 4-4 4"/>',
    plus: '<path d="M12 5v14M5 12h14"/>',
    key: '<rect x="3" y="6.5" width="18" height="11" rx="2.5"/><path d="M7 10.5h.01M10.5 10.5h.01M14 10.5h.01M17.5 10.5h.01M8 14h8"/>',
    grid: '<rect x="4" y="4" width="7" height="7" rx="1.8"/><rect x="13" y="4" width="7" height="7" rx="1.8"/><rect x="4" y="13" width="7" height="7" rx="1.8"/><rect x="13" y="13" width="7" height="7" rx="1.8"/>',
    inbox: '<path d="m4 13.5 2.4-7.2a1.5 1.5 0 0 1 1.4-1h8.4a1.5 1.5 0 0 1 1.4 1l2.4 7.2v4a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 17.5z"/><path d="M4 13.5h4.5l1.2 2h4.6l1.2-2H20"/>',
    star: '<path d="m12 3.8 2.5 5.1 5.6.8-4 3.9 1 5.6-5.1-2.7-5 2.7 1-5.6-4.1-3.9 5.6-.8z" fill="#000"/>',
    'star-fill': '<path d="m12 2.5 2.9 6 6.6.9-4.8 4.6 1.2 6.5L12 17.4l-5.9 3.1 1.2-6.5-4.8-4.6 6.6-.9z" fill="#000" stroke="none"/>',
    info: '<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5.5M12 7.8h.01"/>',
    search: '<circle cx="10.5" cy="10.5" r="6.5"/><path d="m15.5 15.5 4.5 4.5"/>',
  };
  for (const [name, body] of Object.entries(ICONS)) {
    const svg = `<svg xmlns="${NS}" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`;
    root.style.setProperty('--i-' + name, `url("data:image/svg+xml,${encodeURIComponent(svg)}")`);
  }

  // ------------------------------------------------------------- Himmel
  // Wolken im Cel-Shading-Stil: Schattenform + hellere, nach oben versetzte Form.
  const CLOUD_SHAPES = {
    a: {
      vb: '0 0 300 130',
      shade: [[70, 94, 38], [118, 72, 46], [176, 60, 54], [234, 82, 40], [268, 100, 24]],
      shadeRect: [40, 90, 236, 30, 15],
      light: [[66, 86, 32], [113, 62, 40], [170, 50, 46], [226, 72, 32], [262, 94, 16]],
    },
    b: {
      vb: '0 0 360 90',
      shade: [[50, 60, 22], [90, 48, 30], [140, 40, 34], [190, 46, 30], [240, 52, 26], [290, 58, 20]],
      shadeRect: [30, 56, 280, 22, 11],
      light: [[88, 42, 24], [138, 33, 28], [186, 40, 24], [236, 47, 20], [50, 55, 15]],
    },
    c: {
      vb: '0 0 160 80',
      shade: [[40, 52, 22], [78, 40, 30], [118, 50, 24]],
      shadeRect: [22, 50, 120, 18, 9],
      light: [[76, 34, 24], [40, 46, 16], [114, 44, 17]],
    },
  };
  function cloudSvg(kind, tint) {
    const s = CLOUD_SHAPES[kind];
    const circles = (list) => list.map(([x, y, r]) => `<circle cx="${x}" cy="${y}" r="${r}"/>`).join('');
    const [rx, ry, rw, rh, rr] = s.shadeRect;
    return `<svg viewBox="${s.vb}" xmlns="${NS}">
      <g fill="${tint ? '#c3d5ee' : '#cddff3'}">${circles(s.shade)}<rect x="${rx}" y="${ry}" width="${rw}" height="${rh}" rx="${rr}"/></g>
      <g fill="${tint ? '#e9f1fb' : '#ffffff'}">${circles(s.light)}</g>
    </svg>`;
  }
  // y, Breite, Dauer (s), Startphase 0..1, Deckkraft, Form, Ruheposition, bläulicher (Ferne)
  const CLOUDS = [
    [16, 130, 300, 0.10, 0.55, 'c', '58vw', true],
    [40, 250, 330, 0.62, 0.60, 'b', '18vw', true],
    [28, 170, 290, 0.35, 0.50, 'a', '82vw', true],
    [66, 310, 210, 0.80, 0.86, 'a', '36vw', false],
    [100, 150, 180, 0.22, 0.82, 'c', '70vw', false],
    [118, 430, 160, 0.48, 0.95, 'a', '4vw', false],
    [150, 390, 150, 0.05, 0.92, 'b', '60vw', false],
  ];

  // Drei Ringe um die Sonne – je eine eigene Ebene, damit das Drehen nichts neu zeichnet.
  function hudSvg() {
    let ticks = '';
    for (let i = 0; i < 72; i++) {
      const a = (i / 72) * Math.PI * 2;
      const r1 = 196, r2 = i % 6 === 0 ? 184 : 190;
      const p = (r) => `${(260 + Math.cos(a) * r).toFixed(1)} ${(260 + Math.sin(a) * r).toFixed(1)}`;
      ticks += `M${p(r1)}L${p(r2)}`;
    }
    const ring = (cls, body) => `<svg class="hud-ring ${cls}" viewBox="0 0 520 520" xmlns="${NS}">${body}</svg>`;
    return ring('r1', `
        <defs><path id="az-hud-p" d="M260 260m-172 0a172 172 0 1 1 344 0a172 172 0 1 1-344 0"/></defs>
        <circle cx="260" cy="260" r="160" fill="none" stroke="rgba(255,255,255,.4)" stroke-dasharray="2 7"/>
        <text font-family="Martian Mono, monospace" font-size="9" letter-spacing="3" fill="rgba(255,255,255,.62)">
          <textPath href="#az-hud-p">AOZORA · SKY LOG · ALT 2400 · HDG 072 · WIND 4 KT · 青空 · CLIPFARMER</textPath>
        </text>`)
      + ring('r2', `
        <circle cx="260" cy="260" r="196" fill="none" stroke="rgba(255,255,255,.22)"/>
        <path d="${ticks}" stroke="rgba(255,255,255,.4)" stroke-width="1"/>`)
      + ring('r3', `
        <path d="M260 34a226 226 0 0 1 196 113" fill="none" stroke="rgba(255,216,138,.75)" stroke-width="2" stroke-linecap="round"/>
        <path d="M64 373a226 226 0 0 1-24-60" fill="none" stroke="rgba(255,255,255,.5)" stroke-width="2" stroke-linecap="round"/>
        <rect x="452" y="143" width="8" height="8" fill="#ffd88a" transform="rotate(45 456 147)"/>`);
  }

  function routeSvg() {
    const wp = (x, y, label) => `
      <rect x="${x - 4}" y="${y - 4}" width="8" height="8" fill="none" stroke="rgba(255,255,255,.85)" stroke-width="1.3" transform="rotate(45 ${x} ${y})"/>
      <text x="${x + 10}" y="${y - 8}" font-family="Martian Mono, monospace" font-size="8" letter-spacing="1.5" fill="rgba(255,255,255,.7)">${label}</text>`;
    return `<svg class="sky-route" viewBox="0 0 1600 236" preserveAspectRatio="xMinYMin slice" xmlns="${NS}">
      <path class="line" d="M-20 214C200 190 330 168 470 172S760 206 930 168 1240 70 1640 92"
        fill="none" stroke="rgba(255,255,255,.55)" stroke-width="1.3" stroke-dasharray="2 7" stroke-linecap="round"/>
      ${wp(470, 172, 'WP-02 · 2.4K')}${wp(930, 168, 'WP-03')}
    </svg>`;
  }

  // Bewegte Teile (vom Takt unten gesteuert)
  const anim = { clouds: [], motes: [], sparks: [], rays: null, sun: null, rings: [], leaf: null, word: null };
  let skyBuilt = false;
  function buildSky() {
    if (skyBuilt) return;
    skyBuilt = true;
    const sky = $('sky');
    let html = '<div class="sky-grad"></div><div class="sky-rays"></div><div class="sky-sun"></div>' + hudSvg() + '<div class="sky-dots"></div>' + routeSvg();
    for (const [y, w, , , o, kind, x0, far] of CLOUDS) {
      html += `<div class="cloud" style="--y:${y}px;--w:${w}px;--o:${o};--x0:${x0}">${cloudSvg(kind, far)}</div>`;
    }
    html += '<div class="sky-motes">';
    const motes = [], sparks = [];
    for (let i = 0; i < 14; i++) {
      const warm = i % 4 === 0;
      motes.push({ d: rand(7, 14), off: rand(0, 14), dx: rand(-22, 22) });
      html += `<i style="--x:${rand(2, 97).toFixed(1)}%;--y:${rand(24, 190).toFixed(0)}px;--s:${rand(2, 4.2).toFixed(1)}px;`
        + (warm ? '--c:#ffe9b3;--g:rgba(255,206,120,.65)' : '') + '"></i>';
    }
    for (let i = 0; i < 5; i++) {
      sparks.push({ d: rand(6, 11), off: rand(0, 11) });
      html += `<b style="--x:${rand(8, 92).toFixed(1)}%;--y:${rand(18, 150).toFixed(0)}px;--s:${rand(8, 14).toFixed(0)}px"></b>`;
    }
    html += '</div><div class="sky-kanji">青空<span>AOZORA · SKY-LOG 01</span></div>';
    sky.innerHTML = html;
    anim.clouds = [...sky.querySelectorAll('.cloud')].map((el, i) => ({ el, w: CLOUDS[i][1], d: CLOUDS[i][2], phase: CLOUDS[i][3] }));
    anim.motes = [...sky.querySelectorAll('.sky-motes i')].map((el, i) => ({ el, ...motes[i] }));
    anim.sparks = [...sky.querySelectorAll('.sky-motes b')].map((el, i) => ({ el, ...sparks[i] }));
    anim.rays = sky.querySelector('.sky-rays');
    anim.sun = sky.querySelector('.sky-sun');
    anim.rings = [...sky.querySelectorAll('.hud-ring')];
    anim.leaf = document.querySelector('.logo-leaf');
    anim.word = document.querySelector('.wordmark');
  }

  // ------------------------------------------------------------- Takt
  // Alle Dauer-Bewegungen laufen hier mit 24 Bildern/s statt per CSS-Endlosanimation
  // (die würde mit der vollen Bildwiederholrate des Monitors zeichnen). Steht still,
  // wenn das Fenster im Hintergrund/minimiert ist oder „Animationen reduzieren“ an ist.
  const FPS = 24;
  const t0 = performance.now();
  let clock = null;
  let idle = false;
  let nextGlint = 4;
  const dots = () => [$('st-dot'), rec.firstElementChild];
  const BREATH = { recording: 2.4, clipping: 0.9, starting: 1.4, restarting: 1.4 };

  function tick() {
    const t = (performance.now() - t0) / 1000;
    const vw = innerWidth;
    for (const c of anim.clouds) {
      const p = (t / c.d + c.phase) % 1;
      const x = -c.w * 1.1 + p * (vw + c.w * 1.1);
      c.el.style.transform = `translate3d(${x.toFixed(1)}px,0,0)`;
    }
    for (const m of anim.motes) {
      const p = ((t + m.off) / m.d) % 1;
      const o = p < 0.25 ? (p / 0.25) * 0.95 : p < 0.75 ? 0.95 - (p - 0.25) * 0.8 : 0.55 * (1 - (p - 0.75) / 0.25);
      m.el.style.opacity = o.toFixed(3);
      m.el.style.transform = `translate3d(${(m.dx * p).toFixed(1)}px,${(-46 * p).toFixed(1)}px,0) scale(${(0.5 + 0.5 * p).toFixed(3)})`;
    }
    for (const s of anim.sparks) {
      const p = ((t + s.off) / s.d) % 1;
      let o = 0, sc = 0.3, rot = 0;
      if (p > 0.82) {
        const q = (p - 0.82) / 0.18;
        o = q < 0.33 ? q / 0.33 : 1 - (q - 0.33) / 0.67;
        sc = 0.3 + 0.7 * Math.sin(Math.min(1, q * 1.6) * Math.PI / 2);
        rot = q * 90;
      }
      s.el.style.opacity = o.toFixed(3);
      s.el.style.transform = `scale(${sc.toFixed(3)}) rotate(${rot.toFixed(1)}deg)`;
    }
    if (anim.rays) anim.rays.style.transform = `rotate(${((t / 220) * 360 % 360).toFixed(2)}deg)`;
    if (anim.sun) anim.sun.style.transform = `scale(${(1 + 0.05 * Math.sin((t * 2 * Math.PI) / 9)).toFixed(4)})`;
    const ringSpeed = [140, -200, 90];
    anim.rings.forEach((r, i) => { r.style.transform = `rotate(${((t / ringSpeed[i]) * 360 % 360).toFixed(2)}deg)`; });
    if (anim.leaf) anim.leaf.style.setProperty('--leaf', (-9 * (0.5 - 0.5 * Math.cos((t * 2 * Math.PI) / 6))).toFixed(2));
    if (anim.word && t > nextGlint) {
      nextGlint = t + 12;
      anim.word.classList.add('glint');
      setTimeout(() => anim.word.classList.remove('glint'), 1300);
    }
    breathe(t);
    clipProgress();
  }

  // Aufnahmepunkte „atmen“ (schneller, solange ein Clip läuft).
  function breathe(t) {
    for (const el of dots()) {
      if (!el) continue;
      const state = el === $('st-dot') ? el.className : rec.className.replace('a-only', '').trim();
      const period = BREATH[state];
      if (!period) { el.style.removeProperty('--br'); el.style.removeProperty('--bh'); continue; }
      const k = 0.5 - 0.5 * Math.cos((t * 2 * Math.PI) / period);
      el.style.setProperty('--br', (1 + 0.18 * k).toFixed(3));
      el.style.setProperty('--bh', k.toFixed(3));
    }
  }

  function startClock() {
    if (clock || !motion() || idle || document.hidden) return;
    buildSky();
    clock = setInterval(tick, 1000 / FPS);
  }
  function stopClock() {
    clearInterval(clock);
    clock = null;
  }
  // Ruhestellung (z. B. bei „Animationen reduzieren“): Wolken an ihren festen Plätzen.
  function resetSky() {
    for (const c of anim.clouds) c.el.style.removeProperty('transform');
    for (const m of [...anim.motes, ...anim.sparks]) { m.el.style.removeProperty('opacity'); m.el.style.removeProperty('transform'); }
    for (const el of [anim.rays, anim.sun, ...anim.rings]) el?.style.removeProperty('transform');
    anim.leaf?.style.removeProperty('--leaf');
    for (const el of dots()) { el?.style.removeProperty('--br'); el?.style.removeProperty('--bh'); }
  }
  function updateClock() {
    if (motion() && !idle && !document.hidden) startClock();
    else {
      stopClock();
      if (!motion()) resetSky();
    }
  }

  // -------------------------------------------------- Eigene Titelleiste
  // Ziehen an freien Stellen der Leiste und am Kopf der Ansicht; Doppelklick = maximieren.
  function onTitleDown(e) {
    if (e.button !== 0 || !active()) return;
    if (e.target.closest('button, input, select, textarea, a, label, .handle, #a-rec')) return;
    e.preventDefault();
    invoke('win_action', { action: e.detail === 2 ? 'max' : 'drag' }).catch(() => {});
  }
  $('toolbar').addEventListener('mousedown', onTitleDown);
  document.querySelectorAll('.view-head').forEach((h) => h.addEventListener('mousedown', onTitleDown));
  document.querySelectorAll('.winctl [data-win]').forEach((b) =>
    b.addEventListener('click', () => invoke('win_action', { action: b.dataset.win }).catch(() => {})));

  let maxTimer = null;
  const syncMax = () => invoke('win_maximized').then((m) => root.classList.toggle('win-max', m)).catch(() => {});
  window.addEventListener('resize', () => { clearTimeout(maxTimer); maxTimer = setTimeout(syncMax, 120); });
  syncMax();

  // ------------------------------------------- Aufnahme-Anzeige oben
  const rec = document.createElement('div');
  rec.id = 'a-rec';
  rec.className = 'a-only';
  rec.title = 'Hintergrundaufnahme';
  rec.innerHTML = '<i></i><span class="l">…</span><span class="t"></span>';
  $('btn-clip').before(rec);

  let lastState = null;
  let clipStart = 0;      // Nachlauf eines Clips (performance.now): Fortschrittsbalken am Knopf
  let clipEnd = 0;
  let requestedAt = 0;    // „Clip speichern“ geklickt (für den Startpunkt des Fliegers)

  function clipProgress() {
    if (!clipEnd) return;
    const p = Math.min(1, (performance.now() - clipStart) / (clipEnd - clipStart));
    $('btn-clip').style.setProperty('--p', (p * 100).toFixed(1) + '%');
  }
  function startCountdown(secs) {
    clipStart = performance.now();
    clipEnd = clipStart + Math.max(1, secs) * 1000;
    clipProgress();
  }
  function stopCountdown() {
    clipStart = clipEnd = 0;
    $('btn-clip').style.removeProperty('--p');
  }

  document.addEventListener('cf:status', (e) => {
    const s = e.detail;
    const l = rec.querySelector('.l'), t = rec.querySelector('.t');
    if (!s) {
      rec.className = 'a-only';
      l.textContent = 'OFFLINE';
      t.textContent = '';
      if (lastState === 'clipping') stopCountdown();
      lastState = null;
      return;
    }
    rec.className = 'a-only ' + s.state;
    l.textContent = { recording: 'REC', clipping: 'CLIP', starting: 'START', restarting: 'START' }[s.state] || 'STOP';
    if (s.state === 'clipping' && lastState !== 'clipping') startCountdown(s.seconds_after);
    if (s.state !== 'clipping' && lastState === 'clipping') stopCountdown();
    if (s.state === 'clipping') {
      clipProgress(); // auch ohne Takt (Animationen reduziert) einmal pro Sekunde
      const left = Math.max(0, Math.ceil((clipEnd - performance.now()) / 1000));
      t.textContent = left > 0 ? `noch ${left} s` : 'speichert …';
    } else if (s.state === 'recording') {
      t.textContent = `${Math.round(s.buffered_secs)} s · ${s.width}×${s.height}`;
    } else {
      t.textContent = '';
    }
    lastState = s.state;
  });
  document.addEventListener('cf:clip-requested', () => { requestedAt = performance.now(); });

  // ------------------------------------------------------------ Hinweise
  window.cfToast = (msg, kind = 'info', sub = '') => {
    if (!active()) return;
    let box = $('toasts');
    if (!box) {
      box = document.createElement('div');
      box.id = 'toasts';
      document.body.appendChild(box);
    }
    const t = document.createElement('div');
    t.className = 'toast ' + kind;
    t.innerHTML = `<div>${esc(msg)}${sub ? `<small>${esc(sub)}</small>` : ''}</div>`;
    box.appendChild(t);
    while (box.children.length > 4) box.firstElementChild.remove();
    const close = () => {
      if (t.classList.contains('out')) return;
      t.classList.add('out');
      setTimeout(() => t.remove(), motion() ? 380 : 0);
    };
    t.addEventListener('click', close);
    setTimeout(close, 3600);
  };

  // ------------------------------------------------------------- Effekte
  function fxLayer() {
    let l = document.querySelector('.fx-layer');
    if (!l) {
      l = document.createElement('div');
      l.className = 'fx-layer';
      document.body.appendChild(l);
    }
    return l;
  }
  const center = (el) => {
    const r = el.getBoundingClientRect();
    return r.width ? [r.left + r.width / 2, r.top + r.height / 2] : null;
  };
  function ring(x, y, color) {
    const r = document.createElement('div');
    r.className = 'fx-ring';
    r.style.left = x + 'px';
    r.style.top = y + 'px';
    if (color) r.style.setProperty('--ring', color);
    fxLayer().appendChild(r);
    setTimeout(() => r.remove(), 800);
  }

  const PLANE = `<svg viewBox="0 0 32 32" xmlns="${NS}"><path d="M2 6 30 16 9 16Z" fill="#fff"/><path d="M2 26 30 16 9 16Z" fill="#cfe4f6"/>
    <path d="M2 6 30 16 2 26 9 16Z" fill="none" stroke="#1e2738" stroke-width="1.5" stroke-linejoin="round"/><path d="M9 16H30" stroke="#1e2738" stroke-width="1.1"/></svg>`;

  // Papierflieger auf einer Bogenbahn (durch den Himmel) von a nach b.
  function flyPlane(a, b) {
    if (!motion() || !a || !b) return;
    const [x0, y0] = a, [x1, y1] = b;
    const cx = (x0 + x1) / 2 + (x1 - x0) * 0.15;
    const cy = Math.max(20, Math.min(y0, y1) - 160);
    const d = `M ${x0.toFixed(1)} ${y0.toFixed(1)} Q ${cx.toFixed(1)} ${cy.toFixed(1)} ${x1.toFixed(1)} ${y1.toFixed(1)}`;
    const layer = fxLayer();
    const svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('class', 'fx-trail');
    svg.innerHTML = `<path d="${d}" fill="none" stroke="rgba(255,255,255,.85)" stroke-width="4" stroke-linecap="round"/>
      <path d="${d}" fill="none" stroke="#3a8bd0" stroke-width="1.6" stroke-linecap="round"/>`;
    layer.appendChild(svg);
    const plane = document.createElement('div');
    plane.className = 'fx-plane';
    plane.innerHTML = PLANE;
    plane.style.offsetPath = `path("${d}")`;
    layer.appendChild(plane);
    const dur = 1250, easing = 'cubic-bezier(.45,.05,.3,1)';
    plane.animate([
      { offsetDistance: '0%', transform: 'scale(.55)', opacity: 0 },
      { offsetDistance: '8%', transform: 'scale(.9)', opacity: 1, offset: 0.08 },
      { offsetDistance: '55%', transform: 'scale(1.3)', offset: 0.55 },
      { offsetDistance: '100%', transform: 'scale(.6)', opacity: 0.85 },
    ], { duration: dur, easing, fill: 'forwards' });
    for (const p of svg.querySelectorAll('path')) {
      const len = p.getTotalLength();
      p.style.strokeDasharray = `${len}`;
      p.animate([{ strokeDashoffset: len }, { strokeDashoffset: 0 }], { duration: dur, easing, fill: 'forwards' });
    }
    setTimeout(() => {
      ring(x1, y1, '#e85d4a');
      plane.animate([{ opacity: 0.85 }, { opacity: 0, transform: 'scale(.3)' }], { duration: 200, fill: 'forwards' });
      svg.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 600, fill: 'forwards' });
    }, dur);
    setTimeout(() => { plane.remove(); svg.remove(); }, dur + 700);
  }

  // Ein paar Sterne fliegen zu „Saved“ in der Seitenleiste.
  function flyStars(sources, target) {
    if (!motion() || !target) return;
    const [tx, ty] = target;
    const layer = fxLayer();
    sources.slice(0, 6).forEach(([sx, sy], i) => {
      for (let k = 0; k < 3; k++) {
        const s = document.createElement('div');
        s.className = 'fx-star';
        const cx = (sx + tx) / 2 + rand(-60, 60), cy = Math.min(sy, ty) - rand(60, 140);
        s.style.offsetPath = `path("M ${sx} ${sy} Q ${cx} ${cy} ${tx} ${ty}")`;
        s.style.offsetRotate = '0deg';
        layer.appendChild(s);
        const anim = s.animate([
          { offsetDistance: '0%', transform: 'scale(.3) rotate(0deg)', opacity: 0 },
          { offsetDistance: '15%', transform: 'scale(1.2) rotate(90deg)', opacity: 1, offset: 0.15 },
          { offsetDistance: '100%', transform: 'scale(.5) rotate(320deg)', opacity: 0.9 },
        ], { duration: 820 + k * 90, delay: i * 70 + k * 80, easing: 'cubic-bezier(.5,0,.3,1)', fill: 'both' });
        anim.onfinish = () => s.remove();
      }
    });
    setTimeout(() => {
      ring(tx, ty, '#f2a33d');
      const li = document.querySelector('#cat-list li[data-cat="saved"]');
      if (li) { li.classList.remove('bump'); void li.offsetWidth; li.classList.add('bump'); }
    }, 900 + Math.min(sources.length, 6) * 70);
  }

  const cardFor = (path) => [...document.querySelectorAll('#grid .card')].find((c) => c.dataset.path === path);

  // ------------------------------------------------------------ Ereignisse
  document.addEventListener('cf:clip-saved', (e) => {
    const s = e.detail;
    const name = s.last_clip ? String(s.last_clip).split(/[\\/]/).pop() : '';
    window.cfToast('Clip gespeichert', 'clip', name);
    const fromButton = performance.now() - requestedAt < 15 * 60 * 1000 && requestedAt > 0;
    requestedAt = 0;
    const from = center(fromButton ? $('btn-clip') : rec) || center(rec);
    const grid = $('grid');
    const gr = grid.getBoundingClientRect();
    const to = gr.width ? [gr.left + Math.min(130, gr.width / 2), gr.top + 70] : center(document.querySelector('.tab[data-view="library"]'));
    flyPlane(from, to);
  });

  document.addEventListener('cf:saved', (e) => {
    const { paths, saved } = e.detail;
    const n = paths.length;
    window.cfToast(saved ? (n === 1 ? 'In „Saved“ verschoben' : `${n} Clips in „Saved“ verschoben`)
      : (n === 1 ? 'Aus „Saved“ genommen' : `${n} Clips aus „Saved“ genommen`), saved ? 'saved' : 'info',
    saved ? 'Von „Alle auswählen“ ausgenommen' : '');
    if (!saved) return;
    const li = document.querySelector('#cat-list li[data-cat="saved"]');
    const target = li && center(li) ? [li.getBoundingClientRect().left + 22, center(li)[1]] : null;
    let sources = paths.map(cardFor).filter(Boolean).map((c) => {
      const r = c.getBoundingClientRect();
      return [r.right - 50, r.bottom - 26];
    });
    if (!sources.length && $('ed-save').getBoundingClientRect().width) sources = [center($('ed-save'))];
    flyStars(sources, target);
  });

  document.addEventListener('cf:export-done', (e) => {
    const d = e.detail;
    window.cfToast('Export fertig', 'export', String(d.path).split(/[\\/]/).pop());
  });

  // Lineal unter der Zeitleiste und Kennzeile am Video
  function renderRuler(dur) {
    const el = $('tl-ruler');
    el.innerHTML = '';
    if (!(dur > 0)) return;
    const MINOR = { 1: 0.5, 2: 0.5, 5: 1, 10: 2, 15: 5, 30: 5, 60: 10, 120: 30, 300: 60, 600: 120 };
    const major = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600].find((s) => dur / s <= 12) || 600;
    const minor = MINOR[major];
    let html = '';
    const n = Math.floor(dur / minor + 1e-6);
    for (let i = 0; i <= n; i++) {
      const t = i * minor;
      const isMajor = Math.abs(t / major - Math.round(t / major)) < 1e-6;
      const label = isMajor && t > 0 && dur - t > major * 0.35 ? `<b>${fmtTime(t)}</b>` : '';
      html += `<i class="tk${isMajor ? ' mj' : ''}" style="left:${((t / dur) * 100).toFixed(3)}%">${label}</i>`;
    }
    el.innerHTML = html;
  }
  document.addEventListener('cf:editor', (e) => {
    const c = e.detail;
    renderRuler(c.duration_secs);
    const meta = [c.width && c.height ? `${c.width}×${c.height}` : '', fmtTime(c.duration_secs || 0),
      `${c.audio_tracks.length} ${c.audio_tracks.length === 1 ? 'SPUR' : 'SPUREN'}`, c.game ? String(c.game).toUpperCase() : ''];
    $('vframe').dataset.meta = '▶ ' + meta.filter(Boolean).join(' · ');
  });

  // Design oder „Animationen reduzieren“ gewechselt: Himmel bei Bedarf aufbauen, Reste aufräumen.
  document.addEventListener('cf:design', () => {
    if (active()) buildSky();
    else {
      $('toasts')?.remove();
      document.querySelector('.fx-layer')?.remove();
      stopCountdown();
    }
    updateClock();
    syncMax();
  });

  // Fenster im Hintergrund oder minimiert: Takt anhalten (spart Leistung, z. B. im Spiel).
  let idleTimer = null;
  window.addEventListener('blur', () => {
    clearTimeout(idleTimer);
    idleTimer = setTimeout(() => { idle = true; updateClock(); }, 4000);
  });
  window.addEventListener('focus', () => {
    clearTimeout(idleTimer);
    idle = false;
    updateClock();
  });
  document.addEventListener('visibilitychange', updateClock);

  if (active()) buildSky();
  idle = !document.hasFocus();
  updateClock();
})();
