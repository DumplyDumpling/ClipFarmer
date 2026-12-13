// Gemeinsame Teile der aufwendigen Designs (Aozora, Outlaw): eigene Titelleiste,
// Aufnahme-Anzeige mit Nachlauf-Countdown, Hinweise, Effekt-Helfer, Lineal der
// Zeitleiste und der Takt für Dauer-Bewegungen. Die Designs selbst (aozora.js,
// outlaw.js) melden sich mit cfShell.register(name, {...}) an und hören auf die
// cf:…-Ereignisse aus app.js. In den Original-Designs passiert hier nichts Sichtbares.
'use strict';

window.cfShell = (() => {
  const { invoke } = window.__TAURI__.core;
  const root = document.documentElement;
  const $ = (id) => document.getElementById(id);
  const NS = 'http://www.w3.org/2000/svg';
  const RICH = ['aozora', 'outlaw'];
  const design = () => root.dataset.design;
  const rich = () => RICH.includes(design());
  const motion = () => rich() && !root.classList.contains('reduce-motion')
    && !matchMedia('(prefers-reduced-motion: reduce)').matches;
  const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const rand = (a, b) => a + Math.random() * (b - a);
  const fmtTime = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;

  // Angemeldete Designs: { build(), tick(t), reset(), leave() } – alles optional.
  const designs = {};
  let current = null; // Design, dessen Teile gerade aufgebaut sind

  // ------------------------------------------------------------ Symbole
  // Linien-Symbole (24er Raster) als CSS-Masken: --i-name
  function icons(map) {
    for (const [name, body] of Object.entries(map)) {
      const svg = `<svg xmlns="${NS}" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`;
      root.style.setProperty('--i-' + name, `url("data:image/svg+xml,${encodeURIComponent(svg)}")`);
    }
  }
  icons({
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
  });

  // -------------------------------------------------- Eigene Titelleiste
  // Ziehen an freien Stellen der Leiste und am Kopf der Ansicht; Doppelklick = maximieren.
  function onTitleDown(e) {
    if (e.button !== 0 || !rich()) return;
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
  let clipStart = 0;      // Nachlauf eines Clips (performance.now): Fortschritt am Knopf
  let clipEnd = 0;
  let requestedAt = 0;    // „Clip speichern“ geklickt (Startpunkt für Effekte)

  // Fortschritt des Nachlaufs als --p (Prozent) und --pn (0…1) am Clip-Knopf.
  function clipProgress() {
    if (!clipEnd) return;
    const p = Math.min(1, (performance.now() - clipStart) / (clipEnd - clipStart));
    const b = $('btn-clip');
    b.style.setProperty('--p', (p * 100).toFixed(1) + '%');
    b.style.setProperty('--pn', p.toFixed(4));
  }
  function startCountdown(secs) {
    clipStart = performance.now();
    clipEnd = clipStart + Math.max(1, secs) * 1000;
    $('btn-clip').classList.add('counting');
    clipProgress();
  }
  function stopCountdown() {
    clipStart = clipEnd = 0;
    const b = $('btn-clip');
    b.classList.remove('counting');
    b.style.removeProperty('--p');
    b.style.removeProperty('--pn');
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
    if (!rich()) return;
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

  // ------------------------------------------------------- Effekt-Helfer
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
    if (!el) return null;
    const r = el.getBoundingClientRect();
    return r.width ? [r.left + r.width / 2, r.top + r.height / 2] : null;
  };
  // Kurzes Element in der Effekt-Ebene, das sich nach `ms` selbst entfernt.
  function spawn(cls, x, y, ms, style = {}) {
    const el = document.createElement('div');
    el.className = cls;
    el.style.left = x + 'px';
    el.style.top = y + 'px';
    for (const [k, v] of Object.entries(style)) el.style.setProperty(k, v);
    fxLayer().appendChild(el);
    setTimeout(() => el.remove(), ms);
    return el;
  }
  const ring = (x, y, color) => spawn('fx-ring', x, y, 800, color ? { '--ring': color } : {});
  const cardFor = (path) => [...document.querySelectorAll('#grid .card')].find((c) => c.dataset.path === path);
  const savedRow = () => document.querySelector('#cat-list li[data-cat="saved"]');
  function bump(el) {
    if (!el) return;
    el.classList.remove('bump');
    void el.offsetWidth;
    el.classList.add('bump');
  }

  // Wo ein neuer Clip „herkommt“: vom Knopf, wenn er gerade geklickt wurde, sonst
  // von der Aufnahme-Anzeige (Hotkey). Gilt während der cf:clip-saved-Zuhörer.
  let clipOrigin = null;

  // ------------------------------------------------- Gemeinsame Hinweise
  document.addEventListener('cf:clip-saved', (e) => {
    const s = e.detail;
    const fromButton = requestedAt > 0 && performance.now() - requestedAt < 15 * 60 * 1000;
    requestedAt = 0;
    clipOrigin = (fromButton ? center($('btn-clip')) : null) || center(rec);
    const name = s.last_clip ? String(s.last_clip).split(/[\\/]/).pop() : '';
    window.cfToast('Clip gespeichert', 'clip', name);
  });
  document.addEventListener('cf:saved', (e) => {
    const { paths, saved } = e.detail;
    const n = paths.length;
    window.cfToast(saved ? (n === 1 ? 'In „Saved“ verschoben' : `${n} Clips in „Saved“ verschoben`)
      : (n === 1 ? 'Aus „Saved“ genommen' : `${n} Clips aus „Saved“ genommen`), saved ? 'saved' : 'info',
    saved ? 'Von „Alle auswählen“ ausgenommen' : '');
  });
  document.addEventListener('cf:export-done', (e) => {
    window.cfToast('Export fertig', 'export', String(e.detail.path).split(/[\\/]/).pop());
  });

  // ------------------------------------- Lineal und Kennzeile im Editor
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
    $('vframe').dataset.meta = meta.filter(Boolean).join(' · ');
  });

  // ------------------------------------------------------------- Takt
  // Dauer-Bewegungen laufen mit 24 Bildern/s statt per CSS-Endlosanimation (die
  // würde mit der vollen Bildwiederholrate des Monitors zeichnen). Steht still,
  // wenn das Fenster im Hintergrund/minimiert ist oder „Animationen reduzieren“ an ist.
  const FPS = 24;
  const t0 = performance.now();
  let clock = null;
  let idle = false;
  const BREATH = { recording: 2.4, clipping: 0.9, starting: 1.4, restarting: 1.4 };

  // Aufnahmepunkte „atmen“ (schneller, solange ein Clip läuft): --br/--bh.
  function breathe(t) {
    for (const el of [$('st-dot'), rec.firstElementChild]) {
      const state = el === rec.firstElementChild ? rec.className.replace('a-only', '').trim() : el.className;
      const period = BREATH[state];
      if (!period) { el.style.removeProperty('--br'); el.style.removeProperty('--bh'); continue; }
      const k = 0.5 - 0.5 * Math.cos((t * 2 * Math.PI) / period);
      el.style.setProperty('--br', (1 + 0.18 * k).toFixed(3));
      el.style.setProperty('--bh', k.toFixed(3));
    }
  }
  function tick() {
    const t = (performance.now() - t0) / 1000;
    designs[current]?.tick?.(t);
    breathe(t);
    clipProgress();
  }
  function stopClock() {
    clearInterval(clock);
    clock = null;
  }
  function resetMotion() {
    designs[current]?.reset?.();
    for (const el of [$('st-dot'), rec.firstElementChild]) { el.style.removeProperty('--br'); el.style.removeProperty('--bh'); }
  }
  function updateClock() {
    if (motion() && !idle && !document.hidden) {
      if (!clock) clock = setInterval(tick, 1000 / FPS);
    } else {
      stopClock();
      if (!motion()) resetMotion();
    }
  }

  // Design gewechselt: Teile des alten abbauen, des neuen aufbauen.
  function syncDesign() {
    const d = rich() ? design() : null;
    if (d !== current) {
      stopClock();
      resetMotion();
      designs[current]?.leave?.();
      $('toasts')?.remove();
      document.querySelector('.fx-layer')?.remove();
      current = d;
      designs[current]?.build?.();
    }
    if (!rich()) stopCountdown();
    updateClock();
    syncMax();
  }
  document.addEventListener('cf:design', syncDesign);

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

  // Erst starten, wenn alle Design-Skripte geladen sind und sich angemeldet haben.
  window.addEventListener('DOMContentLoaded', () => {
    idle = !document.hasFocus();
    syncDesign();
  });

  return {
    register(name, impl) { designs[name] = impl; },
    active: (name) => design() === name,
    motion, rich, $, NS, esc, rand, icons,
    fxLayer, center, spawn, ring, cardFor, savedRow, bump,
    rec: () => rec,
    clipOrigin: () => clipOrigin,
  };
})();
