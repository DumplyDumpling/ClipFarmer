// ClipFarmer-Oberfläche: Funktion. Das Aussehen kommt aus style.css bzw.
// aozora.css/outlaw.css, Effekte der aufwendigen Designs aus shell.js, aozora.js
// und outlaw.js – sie hören auf die cf:…-Ereignisse, die hier ausgelöst werden.
'use strict';

const { invoke, convertFileSrc } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
window.addEventListener('error', (e) => invoke('log_js', { msg: `${e.message} (${e.filename}:${e.lineno})` }));
window.addEventListener('unhandledrejection', (e) => invoke('log_js', { msg: 'Promise: ' + String(e.reason) }));

// Ereignis für shell.js und die Designs (Animationen, Hinweise). Ohne Zuhörer passiert nichts.
const emit = (name, detail) => document.dispatchEvent(new CustomEvent('cf:' + name, { detail }));
const root = document.documentElement;
// Designs mit eigener Titelleiste, Hinweisen und Animationen.
const RICH_DESIGNS = ['aozora', 'outlaw'];
const richDesign = () => RICH_DESIGNS.includes(root.dataset.design);
// Aufwendige Übergänge nur dort und ohne „Animationen reduzieren“.
const fancy = () => richDesign() && !root.classList.contains('reduce-motion')
  && !matchMedia('(prefers-reduced-motion: reduce)').matches;

// Kurze Rückmeldung: in Aozora/Outlaw als eingeblendeter Hinweis, sonst als Dialog.
function notify(msg, kind = 'info') {
  if (richDesign() && window.cfToast) window.cfToast(msg, kind);
  else alert(msg);
}

// Farbe einer Tonspur nach ihrer Bedeutung (zeigen Aozora/Outlaw), sonst nach Position.
function trackTone(name, i) {
  const n = String(name).toLowerCase();
  const k = /spotify|musik|music/.test(n) ? 0 : /mic|mikro/.test(n) ? 1 : /discord|voice|team/.test(n) ? 2
    : /rest|spiel|game/.test(n) ? 3 : /gesamt|mix|alle/.test(n) ? 4 : i % 6;
  return `var(--track-${k})`;
}

// ------------------------------------------------------------------ Helfer
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
function fmtDur(s) {
  s = Math.max(0, s || 0);
  const m = Math.floor(s / 60), r = s - m * 60;
  return `${m}:${r.toFixed(1).padStart(4, '0')}`;
}
const fmtSize = (b) => (b >= 1e9 ? (b / 1e9).toFixed(2) + ' GB' : (b / 1e6).toFixed(1) + ' MB');
const fmtDate = (unix) => new Date(unix * 1000).toLocaleString('de-DE', { dateStyle: 'short', timeStyle: 'short' });
const fileName = (p) => String(p).split(/[\\/]/).pop();
function showError(e) { alert(String(e)); }

// Datei aus dem Fenster ziehen (z. B. nach Discord): erst nach ein paar Pixeln
// Mausbewegung, damit ein normaler Klick ein Klick bleibt.
function attachDrag(el, getPath) {
  el.addEventListener('click', (ev) => ev.stopPropagation());
  el.addEventListener('mousedown', (ev) => {
    if (ev.button !== 0) return;
    ev.preventDefault();
    ev.stopPropagation();
    const sx = ev.clientX, sy = ev.clientY;
    const move = (m) => {
      if (Math.abs(m.clientX - sx) + Math.abs(m.clientY - sy) > 6) {
        cleanup();
        const p = getPath();
        if (p) invoke('drag_file', { path: p }).catch(showError);
      }
    };
    const cleanup = () => {
      window.removeEventListener('mousemove', move);
      window.removeEventListener('mouseup', cleanup);
    };
    window.addEventListener('mousemove', move);
    window.addEventListener('mouseup', cleanup);
  });
}

// ------------------------------------------------------------------ Ansichten
let currentView = 'library';
function show(view) {
  if (currentView === 'settings' && view !== 'settings' && settingsDirty()) {
    if (!confirm('Einstellungen wurden geändert, aber nicht gespeichert. Trotzdem wechseln?')) return;
  }
  const from = currentView;
  currentView = view;
  const swap = () => {
    for (const v of ['library', 'editor', 'settings']) $('view-' + v).classList.toggle('hidden', v !== view);
    document.querySelectorAll('.tab').forEach((t) =>
      t.classList.toggle('active', t.dataset.view === view || (view === 'editor' && t.dataset.view === 'library')));
    document.body.dataset.view = view;
  };
  if (from !== view && fancy() && document.startViewTransition) document.startViewTransition(swap);
  else swap();
  if (view !== 'editor') $('video').pause();
  if (view === 'settings' && !settings) loadSettings();
  emit('view', view);
}
document.querySelectorAll('.tab').forEach((t) => t.addEventListener('click', () => show(t.dataset.view)));

// ------------------------------------------------------------------ Status
let clipperRunning = false;
let clipsSaved = null;
async function pollStatus() {
  let r;
  try { r = await invoke('ipc_call', { req: { cmd: 'status' } }); } catch (e) { r = { ok: false }; }
  const dot = $('st-dot');
  if (!r.ok) {
    clipperRunning = false;
    dot.className = '';
    $('st-text').textContent = 'ClipFarmer läuft nicht – keine Aufnahme';
    $('st-buffer').textContent = '';
    $('st-gauge').style.setProperty('--fill', '0%');
    $('st-tracks').textContent = '';
    $('st-hotkey').textContent = '–';
    $('btn-clipper').textContent = 'Clipper starten';
    $('btn-clip').disabled = true;
    emit('status', null);
    return;
  }
  const s = r.status;
  clipperRunning = true;
  dot.className = s.state;
  let text = s.text;
  if (s.last_error && s.state !== 'recording') text += ' – ' + s.last_error;
  $('st-text').textContent = text;
  $('st-buffer').textContent = `Buffer ${Math.round(s.buffered_secs)} s (Clip: ${s.seconds_before} s davor + ${s.seconds_after} s danach)`;
  const fill = s.seconds_before > 0 ? Math.min(1, s.buffered_secs / s.seconds_before) : 1;
  $('st-gauge').style.setProperty('--fill', (fill * 100).toFixed(1) + '%');
  $('st-tracks').innerHTML = s.tracks.map((t, i) =>
    `<span class="trk" style="--tc:${trackTone(t.name, i)}" title="${esc(t.device ?? '–')}">${esc(t.name)}<span class="dev">: ${esc(t.device ?? '–')}</span></span>`).join('<span class="dot"> · </span>') || 'kein Ton';
  // Tasten einzeln, damit die Designs sie als Tastenkappen zeigen können.
  $('st-hotkey').innerHTML = s.hotkey ? s.hotkey.split('+').map((k) => `<kbd>${esc(k)}</kbd>`).join('<span class="plus">+</span>') : 'nicht registriert';
  $('btn-clipper').textContent = 'Clipper beenden';
  $('btn-clip').disabled = false;
  if (clipsSaved !== null && s.clips_saved !== clipsSaved) {
    loadLibrary();
    if (s.clips_saved > clipsSaved) emit('clip-saved', s);
  }
  clipsSaved = s.clips_saved;
  emit('status', s);
}
setInterval(pollStatus, 1000);

$('btn-clip').addEventListener('click', async () => {
  const r = await invoke('ipc_call', { req: { cmd: 'clip' } });
  if (!r.ok) showError(r.error);
  else emit('clip-requested');
});
$('btn-clipper').addEventListener('click', async () => {
  if (clipperRunning) {
    if (!confirm('Hintergrundaufnahme beenden? Danach werden keine Clips mehr aufgenommen.')) return;
    await invoke('ipc_call', { req: { cmd: 'quit' } });
  } else {
    await invoke('start_clipper').catch(showError);
  }
  setTimeout(pollStatus, 1500);
});

// ------------------------------------------------------------------ Bibliothek
let lib = { dir: '', saved_dir: '', clips: [], ui: { design: 'original', exports_to_saved: true } };
let category = 'all';    // all | new | saved
let gameFilter = null;   // null = alle, '' = ohne Spiel
const NO_GAME = 'Ohne Spiel';
const selected = new Set(); // Pfade
let anchorPath = null;      // für Umschalt+Klick

// Exporte erkennt man an der Endung, die ClipFarmer anhängt.
const isEdited = (c) => /_(schnitt|discord)(_\d+)?$/i.test(c.name);

// Design umschalten. Für das nächste Öffnen merkt sich das Fenster die Wahl
// (index.html setzt sie vor dem ersten Bild); die Titelleiste stellt Rust um.
let frameFor = null;
function applyDesign(name, reduceMotion) {
  const d = name || 'original';
  const before = root.dataset.design;
  const motionBefore = root.classList.contains('reduce-motion');
  root.dataset.design = d;
  root.classList.toggle('reduce-motion', !!reduceMotion);
  try {
    localStorage.setItem('cf.design', d);
    localStorage.setItem('cf.reduceMotion', reduceMotion ? '1' : '0');
  } catch (_) { /* egal */ }
  if (frameFor !== d) {
    frameFor = d;
    invoke('win_frame', { design: d }).catch((e) => invoke('log_js', { msg: 'win_frame: ' + e }));
  }
  if (before !== d || motionBefore !== !!reduceMotion) emit('design', d);
}

let libLoaded = false;
async function loadLibrary() {
  const before = libLoaded ? new Set(lib.clips.map((c) => c.name)) : null;
  try {
    lib = await invoke('library_list');
    libLoaded = true;
    freshNames = before ? new Set(lib.clips.filter((c) => !before.has(c.name)).map((c) => c.name)) : new Set();
  } catch (e) {
    $('lib-info').textContent = 'Fehler: ' + e;
    return;
  }
  applyDesign(lib.ui.design, lib.ui.reduce_motion);
  // Auswahl auf noch vorhandene Clips beschränken.
  const present = new Set(lib.clips.map((c) => c.path));
  for (const p of [...selected]) if (!present.has(p)) selected.delete(p);
  renderSide();
  renderGrid();
}

function inCategory(c) {
  return category === 'all' || (category === 'saved' ? c.saved : !c.saved);
}

function renderSide() {
  const cats = $('cat-list');
  cats.innerHTML = '';
  const n = { all: lib.clips.length, new: lib.clips.filter((c) => !c.saved).length, saved: lib.clips.filter((c) => c.saved).length };
  for (const [key, label] of [['all', 'Alle Clips'], ['new', 'Nicht gespeichert'], ['saved', '<span class="o-only">★ </span>Saved']]) {
    const li = document.createElement('li');
    li.dataset.cat = key;
    li.innerHTML = `<span class="lbl">${label}</span> <span class="cnt">${n[key]}</span>`;
    li.classList.toggle('sel', category === key);
    li.addEventListener('click', () => { category = key; renderSide(); renderGrid(); });
    cats.appendChild(li);
  }
  // Spiele mit Anzahl innerhalb des Bereichs
  const counts = new Map();
  for (const c of lib.clips.filter(inCategory)) {
    const g = c.game || '';
    counts.set(g, (counts.get(g) || 0) + 1);
  }
  const ul = $('game-list');
  ul.innerHTML = '';
  const add = (label, value, num) => {
    const li = document.createElement('li');
    li.innerHTML = `<span class="lbl">${esc(label)}</span> <span class="cnt">${num}</span>`;
    if (value !== null) li.style.setProperty('--gc', gameColor(value));
    else li.classList.add('all-games');
    li.classList.toggle('sel', gameFilter === value);
    li.addEventListener('click', () => { gameFilter = value; renderSide(); renderGrid(); });
    ul.appendChild(li);
  };
  add('Alle Spiele', null, [...counts.values()].reduce((a, b) => a + b, 0));
  [...counts.keys()].filter((g) => g).sort((a, b) => a.localeCompare(b)).forEach((g) => add(g, g, counts.get(g)));
  if (counts.get('')) add(NO_GAME, '', counts.get(''));
}

function visibleClips() {
  const q = $('search').value.trim().toLowerCase();
  const now = Date.now() / 1000;
  const startOfToday = new Date().setHours(0, 0, 0, 0) / 1000;
  const time = $('f-time').value;
  const kind = $('f-kind').value;
  const days = (d) => now - d * 86400;
  let v = lib.clips.filter((c) => inCategory(c)
    && (gameFilter === null || (c.game || '') === gameFilter)
    && (!q || c.name.toLowerCase().includes(q) || (c.game || '').toLowerCase().includes(q))
    && (!kind || (kind === 'edit') === isEdited(c))
    && (time === '' || (time === 'today' && c.modified >= startOfToday)
      || (time === '7' && c.modified >= days(7)) || (time === '30' && c.modified >= days(30))
      || (time === 'older7' && c.modified < days(7)) || (time === 'older30' && c.modified < days(30))));
  const by = {
    new: (a, b) => b.modified - a.modified,
    old: (a, b) => a.modified - b.modified,
    size: (a, b) => b.size_bytes - a.size_bytes,
    long: (a, b) => b.duration_secs - a.duration_secs,
    name: (a, b) => a.name.localeCompare(b.name),
  }[$('sort').value];
  return v.sort(by);
}

let shown = []; // aktuell angezeigte Clips in Reihenfolge (für Umschalt+Klick)
let gridKey = null;           // Filterzustand der letzten Anzeige
let freshNames = new Set();   // seit dem vorigen Laden neu dazugekommen (Namen: Pfade ändern sich beim Verschieben)
let pulse = new Set();        // gerade (ab)gewählte Karten – kleine Animation

// Feste Farbe pro Spiel (Aozora: Raute, Outlaw: Tintenpunkt neben dem Namen).
const GAME_COLORS = ['#3d8fd1', '#f2a541', '#e8604c', '#6f9a4b', '#8d7ad6', '#2fa59a', '#d9739b'];
function gameColor(name) {
  let h = 0;
  for (const ch of String(name)) h = (h * 31 + ch.codePointAt(0)) >>> 0;
  return GAME_COLORS[h % GAME_COLORS.length];
}

const CAT_TITLES = { all: 'Alle Clips', new: 'Nicht gespeichert', saved: 'Saved' };

function renderGrid() {
  const grid = $('grid');
  grid.innerHTML = '';
  shown = visibleClips();
  const total = lib.clips.reduce((s, c) => s + c.size_bytes, 0);
  const shownSize = shown.reduce((s, c) => s + c.size_bytes, 0);
  $('lib-info').textContent = `Angezeigt: ${shown.length} Clips (${fmtSize(shownSize)}) · Gesamt: ${lib.clips.length} Clips, ${fmtSize(total)} · ${lib.dir}`;
  $('lib-title').textContent = gameFilter === null ? CAT_TITLES[category] : (gameFilter || NO_GAME);
  $('lib-sub').innerHTML = `<b>${shown.length}</b> ${shown.length === 1 ? 'Clip' : 'Clips'} · ${fmtSize(shownSize)}`
    + (shown.length !== lib.clips.length ? `<span class="of"> — von ${lib.clips.length} · ${fmtSize(total)} gesamt</span>` : '');
  $('lib-sub').title = lib.dir;
  // Karten „landen“ nur, wenn Bereich/Filter wechseln – nicht bei jedem Häkchen oder Tastendruck.
  const key = [category, gameFilter, $('f-time').value, $('f-kind').value, $('sort').value].join('|');
  const landing = key !== gridKey;
  const fresh = shown.filter((c) => freshNames.has(c.name)).map((c) => c.path);
  freshNames = new Set();
  gridKey = key;
  grid.classList.toggle('landing', landing);
  if (!shown.length) {
    grid.innerHTML = lib.clips.length
      ? '<div class="muted empty filtered">Keine Clips für diese Filter.</div>'
      : '<div class="muted empty">Keine Clips. Im Spiel den Hotkey drücken – der Clip erscheint hier automatisch.</div>';
  }
  shown.forEach((c, i) => {
    const card = document.createElement('div');
    card.className = 'card' + (selected.has(c.path) ? ' selected' : '') + (pulse.has(c.path) ? ' pulse' : '')
      + (fresh.includes(c.path) ? ' fresh' : '') + (c.saved ? ' is-saved' : '');
    card.dataset.path = c.path;
    card.style.setProperty('--i', Math.min(i, 24));
    card.style.setProperty('--gc', gameColor(c.game || ''));
    card.innerHTML = `
      <input type="checkbox" class="sel-box" title="Auswählen" ${selected.has(c.path) ? 'checked' : ''}>
      ${c.saved ? '<span class="badge" title="In Saved – von „Alle auswählen“ ausgenommen">★ Saved</span>' : ''}
      ${isEdited(c) ? '<span class="badge edit">bearbeitet</span>' : ''}
      <div class="thumb-wrap"><img class="thumb" ${c.thumb ? `src="${convertFileSrc(c.thumb)}"` : ''} alt=""><span class="dur">${fmtDur(c.duration_secs)}</span></div>
      <div class="meta">
        <span class="handle" title="Ziehen, z. B. nach Discord">⠿</span>
        <button class="star" title="${c.saved ? 'Aus Saved nehmen' : 'Behalten: nach Saved verschieben'}">${c.saved ? '★' : '☆'}</button>
        <div class="title" title="${esc(c.name)}">${esc(c.name)}</div>
        <div class="game">${esc(c.game || NO_GAME)}</div>
        <div class="muted info"><span class="date">${fmtDate(c.modified)}</span><i> · </i><span class="d">${fmtDur(c.duration_secs)}</span><i> · </i><span class="size">${fmtSize(c.size_bytes)}</span><i> · </i><span class="tracks">${c.audio_tracks.length} Tonspuren</span></div>
      </div>`;
    card.querySelector('.sel-box').addEventListener('click', (e) => {
      e.stopPropagation();
      clickSelect(c, e.shiftKey ? 'range' : 'toggle');
    });
    card.querySelector('.star').addEventListener('click', (e) => {
      e.stopPropagation();
      setSaved([c.path], !c.saved);
    });
    card.addEventListener('click', (e) => {
      if (e.shiftKey) clickSelect(c, 'range');
      else if (e.ctrlKey) clickSelect(c, 'toggle');
      else openEditor(c);
    });
    attachDrag(card.querySelector('.handle'), () => c.path);
    grid.appendChild(card);
  });
  pulse = new Set();
  updateSelBar();
  if (fresh.length) emit('fresh', fresh);
}

function clickSelect(c, how) {
  if (how === 'range' && anchorPath) {
    const a = shown.findIndex((x) => x.path === anchorPath);
    const b = shown.findIndex((x) => x.path === c.path);
    if (a >= 0 && b >= 0) {
      for (let i = Math.min(a, b); i <= Math.max(a, b); i++) selected.add(shown[i].path);
    }
  } else if (selected.has(c.path)) {
    selected.delete(c.path);
  } else {
    selected.add(c.path);
  }
  pulse.add(c.path);
  anchorPath = c.path;
  renderGrid();
}

function selectedClips() {
  return lib.clips.filter((c) => selected.has(c.path));
}

function updateSelBar() {
  const sel = selectedClips();
  const savedCount = sel.filter((c) => c.saved).length;
  const size = sel.reduce((s, c) => s + c.size_bytes, 0);
  $('sel-info').textContent = sel.length
    ? `${sel.length} ausgewählt · ${fmtSize(size)}` + (savedCount ? ` · davon ${savedCount} in Saved` : '')
    : 'Nichts ausgewählt';
  $('sel-none').disabled = !sel.length;
  $('sel-delete').disabled = !sel.length;
  $('sel-save').disabled = !sel.some((c) => !c.saved);
  $('sel-unsave').disabled = !savedCount;
  $('sel-all').textContent = category === 'saved' ? 'Alle auswählen' : 'Alle auswählen (ohne Saved)';
  $('selbar').classList.toggle('has-sel', sel.length > 0);
}

// "Alle auswählen": alle angezeigten Clips – außer denen in Saved. Nur in der
// Ansicht "★ Saved" selbst werden diese ausgewählt.
function selectAll() {
  for (const c of shown) {
    if ((category === 'saved' || !c.saved) && !selected.has(c.path)) { selected.add(c.path); pulse.add(c.path); }
  }
  renderGrid();
}

function clearSelection() {
  selected.clear();
  renderGrid();
}

async function setSaved(paths, saved) {
  if (ed && paths.includes(ed.clip.path)) releaseEditorFile();
  emit('saved', { paths, saved }); // vor dem Neuzeichnen: Animation startet an den Karten
  try {
    const newPaths = await invoke('clips_set_saved', { paths, saved });
    paths.forEach((p, i) => { if (selected.delete(p)) selected.add(newPaths[i]); });
    await loadLibrary();
    return newPaths;
  } catch (e) {
    showError(e);
    await loadLibrary();
    return null;
  }
}

async function deleteClips(clips) {
  if (!clips.length) return false;
  const saved = clips.filter((c) => c.saved).length;
  const size = clips.reduce((s, c) => s + c.size_bytes, 0);
  let msg = clips.length === 1
    ? `"${clips[0].name}" (${fmtSize(size)}) in den Papierkorb verschieben?`
    : `${clips.length} Clips (${fmtSize(size)}) in den Papierkorb verschieben?`;
  if (saved) msg += `\n\nACHTUNG: ${saved === clips.length && saved === 1 ? 'Dieser Clip liegt' : `${saved} davon liegen`} in „Saved“ (behalten).`;
  if (!confirm(msg)) return false;
  if (ed && clips.some((c) => c.path === ed.clip.path)) releaseEditorFile();
  try {
    await invoke('clips_delete', { paths: clips.map((c) => c.path) });
    for (const c of clips) selected.delete(c.path);
    await loadLibrary();
    return true;
  } catch (e) {
    showError(e);
    await loadLibrary();
    return false;
  }
}

$('sel-all').addEventListener('click', selectAll);
$('sel-none').addEventListener('click', clearSelection);
$('sel-delete').addEventListener('click', () => deleteClips(selectedClips()));
$('sel-save').addEventListener('click', () => setSaved(selectedClips().filter((c) => !c.saved).map((c) => c.path), true));
$('sel-unsave').addEventListener('click', () => setSaved(selectedClips().filter((c) => c.saved).map((c) => c.path), false));

window.addEventListener('keydown', (e) => {
  if (currentView !== 'library') return;
  const a = document.activeElement;
  if (a.tagName === 'INPUT' && ['text', 'search', 'number'].includes(a.type)) return;
  if (e.ctrlKey && (e.key === 'a' || e.key === 'A')) { e.preventDefault(); selectAll(); }
  else if (e.key === 'Escape') clearSelection();
  else if (e.key === 'Delete' && selected.size) { e.preventDefault(); deleteClips(selectedClips()); }
});

listen('thumb-ready', (e) => {
  const { path, thumb } = e.payload;
  const c = lib.clips.find((x) => x.path === path);
  if (c) c.thumb = thumb;
  const card = [...document.querySelectorAll('.card')].find((el) => el.dataset.path === path);
  if (card) card.querySelector('.thumb').src = convertFileSrc(thumb);
});

$('search').addEventListener('input', renderGrid);
for (const id of ['sort', 'f-time', 'f-kind']) $(id).addEventListener('change', renderGrid);
$('btn-refresh').addEventListener('click', loadLibrary);
$('btn-open-dir').addEventListener('click', () => lib.dir && invoke('open_path', { path: category === 'saved' ? lib.saved_dir : lib.dir }));

// ------------------------------------------------------------------ Editor
let ed = null;
const video = $('video');

function openEditor(clip) {
  const dur = clip.duration_secs;
  const individual = clip.audio_tracks.filter((n) => n !== 'Gesamt').length;
  ed = {
    clip,
    start: 0,
    end: dur,
    tracks: clip.audio_tracks.map((name, index) => ({
      index, name,
      // Standard: alle Einzelspuren mischen; "Gesamt" nur, wenn es nichts anderes gibt
      // (sonst wäre alles doppelt).
      on: name === 'Gesamt' ? individual === 0 : true,
      vol: 100,
    })),
  };
  lastExport = null;
  $('x-result').classList.add('hidden');
  $('x-progress').classList.add('hidden');
  $('ed-name').value = clip.name;
  $('x-to-saved').checked = lib.ui.exports_to_saved;
  updateSaveButton();
  video.muted = true; // Ton kommt aus dem Mischer (alle Spuren)
  video.src = convertFileSrc(clip.path);
  renderTracks();
  updateTrim();
  show('editor');
  shownVals.clear();
  startFrames();
  setupMixer(clip);
  emit('editor', clip);
}

// ---- Live-Mischer: jede Tonspur als eigenes <audio>, über Web Audio gemischt
// (Lautstärke bis 200 %, Pegelanzeige), synchron zum stummen Video.
let mixer = null;
let mixerToken = 0;
let actx = null;

function teardownMixer() {
  mixerToken++;
  if (!mixer) return;
  for (const p of mixer.players) {
    p.audio.pause();
    p.audio.removeAttribute('src');
    p.audio.load();
    try { p.source.disconnect(); p.gain.disconnect(); } catch (_) { /* schon getrennt */ }
  }
  mixer = null;
  if (actx && actx.state === 'running') actx.suspend().catch(() => {});
}

async function setupMixer(clip) {
  teardownMixer();
  const token = mixerToken;
  if (!clip.audio_tracks.length) { $('mix-info').textContent = 'Clip hat keinen Ton.'; return; }
  $('mix-info').textContent = 'Spuren werden geladen …';
  let files;
  try {
    files = await invoke('preview_tracks', { path: clip.path, tracks: clip.audio_tracks.length });
  } catch (e) {
    if (token !== mixerToken) return;
    $('mix-info').textContent = 'Live-Mischung nicht verfügbar (' + e + '). Du hörst nur Spur 1; der Export mischt trotzdem richtig.';
    video.muted = false;
    return;
  }
  if (token !== mixerToken) return;
  actx = actx || new AudioContext();
  const players = files.map((f) => {
    const audio = new Audio();
    audio.crossOrigin = 'anonymous';
    audio.preload = 'auto';
    audio.src = convertFileSrc(f);
    const source = actx.createMediaElementSource(audio);
    const analyser = actx.createAnalyser();
    analyser.fftSize = 1024;
    const gain = actx.createGain();
    source.connect(analyser);      // Pegel vor der Lautstärke: zeigt, ob auf der Spur etwas ist
    source.connect(gain).connect(actx.destination);
    return { audio, source, analyser, gain, buf: new Float32Array(analyser.fftSize) };
  });
  mixer = { players };
  applyGains();
  syncAudio(true);
  if (!video.paused) playAudio(); else pauseAudio();
  $('mix-info').textContent = 'Häkchen = Spur hörbar und im Export. So wie du es hörst, wird es exportiert.';
}

function applyGains() {
  if (!mixer) return;
  ed.tracks.forEach((t, i) => {
    const p = mixer.players[i];
    if (p) p.gain.gain.value = t.on ? t.vol / 100 : 0;
  });
}

function syncAudio(force) {
  if (!mixer) return;
  for (const p of mixer.players) {
    if (force || Math.abs(p.audio.currentTime - video.currentTime) > 0.08) {
      p.audio.currentTime = video.currentTime;
    }
  }
}

function playAudio() {
  if (!mixer) return;
  actx.resume();
  syncAudio(true);
  for (const p of mixer.players) p.audio.play().catch(() => {});
}

function pauseAudio() {
  if (!mixer) return;
  for (const p of mixer.players) p.audio.pause();
  // Im Stillstand nichts mitrechnen lassen (playAudio weckt ihn wieder).
  if (actx && actx.state === 'running') actx.suspend().catch(() => {});
}

video.addEventListener('play', () => {
  // Wiedergabe auf den Ausschnitt begrenzen: außerhalb → am Start beginnen.
  if ($('v-limit').checked && ed && (video.currentTime < ed.start - 0.05 || video.currentTime >= ed.end - 0.05)) {
    video.currentTime = ed.start;
  }
  playAudio();
  $('v-play').textContent = '❚❚ Pause';
});
video.addEventListener('pause', () => { pauseAudio(); $('v-play').textContent = '▶ Play'; });
video.addEventListener('seeking', () => syncAudio(true));
video.addEventListener('waiting', pauseAudio);
video.addEventListener('playing', playAudio);
video.addEventListener('ended', pauseAudio);

function togglePlay() {
  if (!ed) return;
  if (video.paused) video.play(); else video.pause();
}
$('v-play').addEventListener('click', togglePlay);
video.addEventListener('click', togglePlay);
video.addEventListener('dblclick', () => (document.fullscreenElement ? document.exitFullscreen() : video.requestFullscreen()));

// Bildschirm-Takt im Editor: Positionsstrich, Zeit, Ende des Ausschnitts, Pegel,
// Nachsynchronisieren. Läuft nur während der Wiedergabe; im Stillstand zeichnen
// Spulen/Laden einmal neu. Geschrieben wird nur, was sich geändert hat.
let lastSync = 0;
let frameOn = false;
const shownVals = new Map();
function setIfChanged(key, apply, value) {
  if (shownVals.get(key) === value) return;
  shownVals.set(key, value);
  apply(value);
}
function startFrames() {
  if (!frameOn) { frameOn = true; requestAnimationFrame(frame); }
}
function frame(now) {
  if (currentView !== 'editor' || !ed) { frameOn = false; return; }
  if (!video.paused && $('v-limit').checked && video.currentTime >= ed.end) {
    video.pause();
    video.currentTime = ed.end;
  }
  if (!video.paused && now - lastSync > 500) { lastSync = now; syncAudio(false); }
  const d = ed.clip.duration_secs || 1;
  setIfChanged('pos', (v) => { $('tl-pos').style.left = v; }, (video.currentTime / d) * 100 + '%');
  setIfChanged('time', (v) => { $('v-time').textContent = v; }, `${fmtDur(video.currentTime)} / ${fmtDur(d)}`);
  if (mixer) {
    mixer.players.forEach((p, i) => {
      const bar = document.getElementById('meter-' + i);
      if (!bar) return;
      let peak = 0;
      if (!video.paused) {
        p.analyser.getFloatTimeDomainData(p.buf);
        for (const s of p.buf) peak = Math.max(peak, Math.abs(s));
      }
      // -60 dB … 0 dB auf 0 … 100 %
      const db = peak > 0 ? 20 * Math.log10(peak) : -100;
      const w = Math.round(Math.max(0, Math.min(100, ((db + 60) / 60) * 100))) + '%';
      if (bar.style.width !== w) bar.style.width = w;
    });
  }
  if (video.paused) { frameOn = false; return; }
  requestAnimationFrame(frame);
}
for (const ev of ['play', 'pause', 'seeking', 'seeked', 'timeupdate', 'loadeddata']) video.addEventListener(ev, startFrames);
function renderTracks() {
  const t = $('ed-tracks');
  t.innerHTML = '<tr><th>An</th><th>Spur</th><th>Pegel</th><th>Lautstärke</th><th></th></tr>';
  if (!ed.tracks.length) return;
  ed.tracks.forEach((tr, i) => {
    const row = document.createElement('tr');
    row.className = 'trk-row' + (tr.on ? '' : ' off');
    row.style.setProperty('--tc', trackTone(tr.name, i));
    row.innerHTML = `
      <td><input type="checkbox" ${tr.on ? 'checked' : ''}></td>
      <td class="tname"><span class="tno">${tr.index + 1}. </span>${esc(tr.name)}</td>
      <td><div class="meter ${tr.on ? '' : 'off'}"><div id="meter-${i}"></div></div></td>
      <td><input type="range" min="0" max="200" step="5" value="${tr.vol}" style="--v:${tr.vol / 2}%"></td>
      <td class="vol">${tr.vol} %</td>`;
    row.querySelector('input[type=checkbox]').addEventListener('change', (e) => {
      tr.on = e.target.checked;
      row.querySelector('.meter').classList.toggle('off', !tr.on);
      row.classList.toggle('off', !tr.on);
      applyGains();
    });
    const setVol = (el, v) => {
      tr.vol = v;
      el.value = v;
      el.style.setProperty('--v', v / 2 + '%');
      row.querySelector('.vol').textContent = v + ' %';
      applyGains();
    };
    row.querySelector('input[type=range]').addEventListener('input', (e) => setVol(e.target, Number(e.target.value)));
    row.querySelector('input[type=range]').addEventListener('dblclick', (e) => setVol(e.target, 100));
    t.appendChild(row);
  });
}

// ---- Zuschneiden
const MIN_LEN = 0.5;

function updateTrim() {
  if (!ed) return;
  const d = ed.clip.duration_secs || 1;
  ed.start = Math.min(Math.max(0, ed.start), Math.max(0, d - MIN_LEN));
  ed.end = Math.min(Math.max(ed.start + MIN_LEN, ed.end), d);
  if (document.activeElement !== $('t-start')) $('t-start').value = ed.start.toFixed(1);
  if (document.activeElement !== $('t-end')) $('t-end').value = ed.end.toFixed(1);
  $('t-len').textContent = `${fmtDur(ed.end - ed.start)} von ${fmtDur(d)}`;
  const l = (ed.start / d) * 100, r = (ed.end / d) * 100;
  $('tl-sel').style.left = l + '%';
  $('tl-sel').style.width = (r - l) + '%';
  $('tl-h-start').style.left = l + '%';
  $('tl-h-end').style.left = r + '%';
  updateEstimate();
}

// Was der Discord-Export bei dieser Länge ergibt (gleiche Regeln wie export.rs).
function updateEstimate() {
  const dur = ed.end - ed.start;
  const max = Number($('x-size').value);
  const hasAudio = ed.tracks.some((t) => t.on);
  const vk = (max * 8 / 1000 / dur) * 0.93 - (hasAudio ? 96 : 0);
  let text;
  if (vk < 150) text = `⚠ ${fmtDur(dur)} passen nicht in ${max / 1e6} MB – Ausschnitt kürzen.`;
  else {
    const h = Math.min(vk >= 2500 ? 1080 : vk >= 1200 ? 720 : vk >= 600 ? 480 : 360, Math.max(ed.clip.height, 360));
    text = `Ausschnitt ${fmtDur(dur)} → ca. ${h}p, ${Math.round(vk)} kbit/s.` + (h < 720 ? ' Kürzer = schärfer.' : '');
  }
  $('x-estimate').textContent = text;
}
$('x-size').addEventListener('change', () => ed && updateEstimate());

function timeAt(clientX) {
  const r = $('timeline').getBoundingClientRect();
  return Math.min(1, Math.max(0, (clientX - r.left) / r.width)) * ed.clip.duration_secs;
}

// Ziehen auf der Zeitleiste: Griffe = Start/Ende, blauer Bereich = beide verschieben,
// sonst Abspielposition.
$('timeline').addEventListener('pointerdown', (e) => {
  if (!ed || e.button !== 0) return;
  e.preventDefault();
  const el = e.currentTarget;
  el.setPointerCapture(e.pointerId);
  const target = e.target.id;
  const t0 = timeAt(e.clientX), s0 = ed.start, e0 = ed.end;
  const wasPlaying = !video.paused;
  if (target === 'tl-h-start' || target === 'tl-h-end') { video.pause(); e.target.classList.add('drag'); }
  const move = (m) => {
    const t = timeAt(m.clientX);
    if (target === 'tl-h-start') {
      ed.start = Math.min(t, ed.end - MIN_LEN);
      video.currentTime = ed.start;
    } else if (target === 'tl-h-end') {
      ed.end = Math.max(t, ed.start + MIN_LEN);
      video.currentTime = ed.end;
    } else if (target === 'tl-sel') {
      const len = e0 - s0;
      const s = Math.min(Math.max(0, s0 + (t - t0)), ed.clip.duration_secs - len);
      ed.start = s; ed.end = s + len;
      video.currentTime = ed.start;
    } else {
      video.currentTime = t;
    }
    updateTrim();
  };
  move(e);
  const up = () => {
    el.removeEventListener('pointermove', move);
    el.removeEventListener('pointerup', up);
    el.removeEventListener('pointercancel', up);
    document.querySelectorAll('.tl-handle').forEach((h) => h.classList.remove('drag'));
    if (target === 'tl-h-end') video.currentTime = Math.max(ed.start, ed.end - 2); // die letzten 2 s
    if (wasPlaying && target !== 'tl-h-start' && target !== 'tl-h-end') video.play();
  };
  el.addEventListener('pointermove', move);
  el.addEventListener('pointerup', up);
  el.addEventListener('pointercancel', up);
});

$('t-start').addEventListener('change', (e) => { ed.start = Number(e.target.value); updateTrim(); video.currentTime = ed.start; });
$('t-end').addEventListener('change', (e) => { ed.end = Number(e.target.value); updateTrim(); });
$('t-set-start').addEventListener('click', () => {
  ed.start = video.currentTime;
  if (ed.end - ed.start < MIN_LEN) ed.end = ed.clip.duration_secs;
  updateTrim();
});
$('t-set-end').addEventListener('click', () => {
  ed.end = video.currentTime;
  if (ed.end - ed.start < MIN_LEN) ed.start = 0;
  updateTrim();
});
$('t-reset').addEventListener('click', () => { ed.start = 0; ed.end = ed.clip.duration_secs; updateTrim(); });

window.addEventListener('keydown', (e) => {
  if (currentView !== 'editor' || !ed) return;
  const a = document.activeElement;
  const typing = (a.tagName === 'INPUT' && ['text', 'number', 'search'].includes(a.type)) || ['SELECT', 'TEXTAREA'].includes(a.tagName);
  if (typing || e.ctrlKey || e.altKey) return;
  if (a.type === 'range' && e.key.startsWith('Arrow')) return; // Lautstärkeregler
  // Fokus auf Knopf/Häkchen: Leertaste soll abspielen, nicht den Knopf auslösen.
  if (a !== document.body) a.blur();
  if (e.key === 'i' || e.key === 'I') $('t-set-start').click();
  else if (e.key === 'o' || e.key === 'O') $('t-set-end').click();
  else if (e.key === ' ') { e.preventDefault(); togglePlay(); }
  else if (e.key === 'ArrowLeft') { e.preventDefault(); video.currentTime = Math.max(0, video.currentTime - 1); }
  else if (e.key === 'ArrowRight') { e.preventDefault(); video.currentTime = Math.min(ed.clip.duration_secs, video.currentTime + 1); }
  else if (e.key === ',') video.currentTime = Math.max(0, video.currentTime - 1 / 30);
  else if (e.key === '.') video.currentTime = video.currentTime + 1 / 30;
});

$('ed-back').addEventListener('click', () => show('library'));
$('ed-rename').addEventListener('click', async () => {
  try {
    const p = await invoke('clip_rename', { path: ed.clip.path, newName: $('ed-name').value });
    video.pause();
    const pos = video.currentTime;
    ed.clip.path = p;
    ed.clip.name = fileName(p).replace(/\.mp4$/i, '');
    video.src = convertFileSrc(p);
    video.currentTime = pos;
    setupMixer(ed.clip);
    loadLibrary();
  } catch (e) { showError(e); }
});
// Video und Vorschau-Spuren loslassen, damit die Datei verschoben/gelöscht werden kann.
function releaseEditorFile() {
  video.pause();
  teardownMixer();
  video.removeAttribute('src');
  video.load();
}

function updateSaveButton() {
  $('ed-save').textContent = ed.clip.saved ? '★ In Saved – herausnehmen' : '☆ Behalten (nach Saved)';
}

$('ed-delete').addEventListener('click', async () => {
  const lc = lib.clips.find((c) => c.path === ed.clip.path) || ed.clip;
  if (await deleteClips([lc])) show('library');
});
$('ed-save').addEventListener('click', async () => {
  const pos = video.currentTime;
  const keep = { start: ed.start, end: ed.end, tracks: ed.tracks };
  const r = await setSaved([ed.clip.path], !ed.clip.saved);
  const c = r && lib.clips.find((x) => x.path === r[0]);
  if (!c) { show('library'); return; }
  // Editor mit dem neuen Pfad weiterführen, Schnitt und Mischung behalten.
  openEditor(c);
  Object.assign(ed, keep);
  renderTracks();
  applyGains();
  updateTrim();
  video.currentTime = pos;
});
$('ed-reveal').addEventListener('click', () => invoke('reveal', { path: ed.clip.path }));
attachDrag($('ed-drag'), () => ed && ed.clip.path);
$('ed-copy').addEventListener('click', () => invoke('copy_file', { path: ed.clip.path })
  .then(() => notify('Kopiert. In Discord einfach Strg+V drücken.', 'ok')).catch(showError));

// ---- Export
let exportId = null;
let lastExport = null;

async function startExport(mode) {
  if (exportId !== null) return;
  const mix = ed.tracks.filter((t) => t.on).map((t) => ({ index: t.index, volume: t.vol / 100 }));
  if (mode.kind !== 'copy' && ed.tracks.length && !mix.length && !confirm('Keine Tonspur gewählt – ohne Ton exportieren?')) return;
  $('x-result').classList.add('hidden');
  $('x-progress').classList.remove('hidden');
  $('x-bar').value = 0;
  try {
    exportId = await invoke('export_start', {
      req: { input: ed.clip.path, start: ed.start, end: ed.end, mode, mix, to_saved: $('x-to-saved').checked },
    });
  } catch (e) {
    $('x-progress').classList.add('hidden');
    showError(e);
  }
}
$('x-copy').addEventListener('click', () => startExport({ kind: 'copy' }));
$('x-quality').addEventListener('click', () => startExport({ kind: 'quality' }));
$('x-discord').addEventListener('click', () => startExport({ kind: 'target_size', max_bytes: Number($('x-size').value) }));
$('x-cancel').addEventListener('click', () => exportId !== null && invoke('export_cancel', { id: exportId }));

listen('export-progress', (e) => {
  if (e.payload.id === exportId) $('x-bar').value = e.payload.progress;
});
listen('export-done', (e) => {
  const d = e.payload;
  if (d.id !== exportId) return;
  exportId = null;
  $('x-progress').classList.add('hidden');
  if (!d.ok) {
    if (d.error !== 'abgebrochen') showError('Export fehlgeschlagen: ' + d.error);
    return;
  }
  lastExport = d.path;
  const inSaved = /[\\/]saved[\\/][^\\/]+$/i.test(d.path);
  $('x-result-text').innerHTML = `<b>Fertig:</b> ${esc(fileName(d.path))}${inSaved ? ' <b>(★ in Saved)</b>' : ''}<br>${fmtSize(d.size_bytes)} · ${esc(d.detail)}`;
  $('x-result').classList.remove('hidden');
  loadLibrary();
  emit('export-done', d);
});
attachDrag($('x-drag'), () => lastExport);
$('x-copyfile').addEventListener('click', () => lastExport && invoke('copy_file', { path: lastExport })
  .then(() => notify('Kopiert. In Discord einfach Strg+V drücken.', 'ok')).catch(showError));
$('x-reveal').addEventListener('click', () => lastExport && invoke('reveal', { path: lastExport }));
$('x-open').addEventListener('click', () => lastExport && invoke('open_path', { path: lastExport }));

// ------------------------------------------------------------------ Einstellungen
let settings = null;   // vom Backend: config, defaults, Geräte, Apps
let draft = null;      // bearbeitete Kopie der config
let autostart = false;
const clone = (o) => JSON.parse(JSON.stringify(o));

async function loadSettings() {
  try {
    settings = await invoke('settings_get');
  } catch (e) {
    $('settings-form').textContent = 'Fehler: ' + e;
    return;
  }
  draft = clone(settings.config);
  autostart = settings.autostart;
  renderSettings();
}

function settingsDirty() {
  return settings && (JSON.stringify(draft) !== JSON.stringify(settings.config) || autostart !== settings.autostart);
}

function getPath(obj, path) { return path.split('.').reduce((o, k) => o?.[k], obj); }
function setPath(obj, path, v) {
  const keys = path.split('.');
  const last = keys.pop();
  keys.reduce((o, k) => o[k], obj)[last] = v;
}

// Feld-Bausteine: [Beschriftung, Eingabe-HTML, Hinweis]
function field(label, input, hint) {
  return `<label class="f"><span>${label}</span>${input}</label>${hint ? `<div class="f"><span></span><span class="hint">${hint}</span></div>` : ''}`;
}
const num = (p, min, max, step = 1) => `<input type="number" data-path="${p}" data-type="num" min="${min}" max="${max}" step="${step}">`;
const txt = (p, ph = '') => `<input type="text" data-path="${p}" data-type="text" placeholder="${esc(ph)}">`;
const opt = (p, opts) => `<select data-path="${p}" data-type="text">${opts.map(([v, l]) => `<option value="${v}">${esc(l)}</option>`).join('')}</select>`;
const chk = (p) => `<input type="checkbox" data-path="${p}" data-type="bool">`;
const optPath = (p, ph) => `<input type="text" data-path="${p}" data-type="optpath" placeholder="${esc(ph)}">`;

function renderSettings() {
  const f = $('settings-form');
  f.innerHTML = `
  <fieldset><legend>Allgemein</legend>
    ${field('Hotkey zum Speichern', `<span class="row"><input type="text" id="hk" data-path="general.hotkey" data-type="text" readonly size="22"><button id="hk-rec">Neu aufnehmen</button></span>`,
      'Auf „Neu aufnehmen“ klicken und die gewünschte Kombination drücken, z. B. Strg+Shift+F9.')}
    ${field('Rückmeldung nach dem Speichern', opt('general.notification', [['both', 'Meldung und Ton'], ['toast', 'Nur Meldung'], ['sound', 'Nur Ton'], ['none', 'Keine']]))}
    ${field('Mit Windows starten', `<input type="checkbox" id="autostart">`, 'Startet die Hintergrundaufnahme bei der Anmeldung (nicht dieses Fenster).')}
    ${field('Speicherordner', `<span class="row"><input type="text" data-path="clip.output_dir" data-type="text" size="50"><button id="pick-out">Durchsuchen …</button></span>`, '%USERPROFILE% usw. werden ersetzt.')}
  </fieldset>
  <fieldset><legend>Darstellung</legend>
    ${field('Designmodus', opt('ui.design', settings.designs),
      'Original = schlicht hell · Original Darkmode = dasselbe dunkel · Aozora = Anime-Himmel · Outlaw = Wilder Westen bei Nacht. Aozora und Outlaw haben eigene Titelleiste und Animationen.')}
    ${field('Animationen reduzieren', chk('ui.reduce_motion'),
      'Für Aozora und Outlaw: Himmel, Glut, Staub und Flug-Effekte bleiben aus – spart etwas Leistung, solange das Fenster offen ist.')}
    ${field('Exporte direkt behalten', chk('ui.exports_to_saved'),
      'Zugeschnittene und Discord-Exporte landen im Unterordner „Saved“ und sind damit von „Alle auswählen → Löschen“ ausgenommen. Lässt sich pro Export im Editor ändern.')}
  </fieldset>
  <fieldset><legend>Clip</legend>
    ${field('Sekunden vor dem Drücken', num('clip.seconds_before', 0, 1800))}
    ${field('Sekunden nach dem Drücken', num('clip.seconds_after', 0, 600))}
    ${field('Erneut drücken während des Nachlaufs', opt('clip.retrigger', [['extend', 'Clip verlängern (ein Clip)'], ['separate', 'Eigener Clip pro Druck']]))}
    ${field('Höchstlänge eines verlängerten Clips (s)', num('clip.max_clip_seconds', 1, 7200))}
  </fieldset>
  <fieldset><legend>Video</legend>
    ${field('Auflösung', `<span class="row">${num('video.width', 320, 7680, 2)} × ${num('video.height', 240, 4320, 2)}
      <select id="res-preset"><option value="">Vorlage …</option><option>1280x720</option><option>1600x900</option><option>1920x1080</option><option>2560x1440</option><option>3840x2160</option></select></span>`,
      'Das Bild wird auf der Grafikkarte auf diese Größe skaliert.')}
    ${field('Bilder pro Sekunde', `<span class="row">${num('video.fps', 1, 240)}<select id="fps-preset"><option value="">Vorlage …</option><option>30</option><option>60</option><option>120</option><option>144</option></select></span>`)}
    ${field('Bitrate (kbit/s)', num('video.bitrate_kbps', 500, 200000, 500), '<span id="br-hint"></span>')}
    ${field('Encoder', opt('video.encoder', [['auto', 'Automatisch (GPU bevorzugt)'], ['amf', 'AMD (AMF)'], ['nvenc', 'NVIDIA (NVENC)'], ['qsv', 'Intel (QuickSync)'], ['x264', 'CPU (x264, langsam)']]))}
    ${field('Monitor', num('video.monitor', 0, 16), '0 = Hauptmonitor, 1 = zweiter Monitor …')}
    ${field('Mauszeiger aufnehmen', chk('video.draw_mouse'))}
  </fieldset>
  <fieldset><legend>Ton</legend>
    ${field('Ton aufnehmen', chk('audio.enabled'))}
    ${field('Zusätzliche Spur „Gesamt“ (alles gemischt)', chk('audio.mix_track'), 'Die meisten Player und Discord spielen nur die erste Spur ab.')}
    ${field('AAC-Bitrate pro Spur (kbit/s)', num('audio.bitrate_kbps', 32, 512, 8))}
    ${field('Ton-Versatz (ms)', num('audio.offset_ms', -1000, 1000, 10), 'Positiv = Ton später. Nur bei Audio-Software mit fester Verzögerung nötig.')}
    <div class="pane-title">Tonspuren (Reihenfolge = Reihenfolge im Clip)</div>
    <table id="tracks-table"></table>
    <div class="row"><button id="tr-add">+ Spur hinzufügen</button><button id="tr-apps">Programmliste aktualisieren</button>
      <span class="muted">Programme mit Ton gerade: <span id="apps-now"></span></span></div>
  </fieldset>
  <fieldset><legend>Erweitert</legend>
    ${field('FFmpeg-Pfad', optPath('general.ffmpeg_path', 'leer = automatisch suchen'))}
    ${field('Ordner für den Ring-Buffer', optPath('general.temp_dir', 'leer = %TEMP%\\ClipFarmer'))}
    ${field('FFmpeg-Priorität', opt('general.ffmpeg_priority', [['above_normal', 'Höher als normal (empfohlen)'], ['normal', 'Normal'], ['high', 'Hoch'], ['below_normal', 'Niedriger als normal']]))}
    ${field('Segmentlänge (s)', num('video.segment_seconds', 1, 10), 'Schnittgenauigkeit am Clip-Anfang. 1 = genau, mehr = etwas sparsamer.')}
    ${field('Log-Detail', opt('general.log_level', [['info', 'Normal'], ['debug', 'Ausführlich'], ['warn', 'Nur Warnungen']]))}
    ${field('Konfigurationsdatei', `<span class="muted">${esc(settings.path)}</span>`)}
  </fieldset>`;

  // Werte eintragen und Änderungen in draft übernehmen
  f.querySelectorAll('[data-path]').forEach((el) => {
    const p = el.dataset.path, type = el.dataset.type;
    const v = getPath(draft, p);
    if (type === 'bool') el.checked = !!v;
    else el.value = v ?? '';
    el.addEventListener(type === 'bool' ? 'change' : 'input', () => {
      let nv;
      if (type === 'bool') nv = el.checked;
      else if (type === 'num') nv = el.value === '' ? 0 : Number(el.value);
      else if (type === 'optpath') nv = el.value.trim() === '' ? null : el.value.trim();
      else nv = el.value;
      setPath(draft, p, nv);
      if (p === 'video.bitrate_kbps') brHint();
    });
  });
  $('autostart').checked = autostart;
  $('autostart').addEventListener('change', (e) => { autostart = e.target.checked; });
  $('hk-rec').addEventListener('click', recordHotkey);
  $('pick-out').addEventListener('click', async () => {
    const p = await invoke('pick_folder');
    if (p) { draft.clip.output_dir = p; renderSettings(); }
  });
  $('res-preset').addEventListener('change', (e) => {
    if (!e.target.value) return;
    const [w, h] = e.target.value.split('x').map(Number);
    draft.video.width = w; draft.video.height = h; renderSettings();
  });
  $('fps-preset').addEventListener('change', (e) => {
    if (!e.target.value) return;
    draft.video.fps = Number(e.target.value); renderSettings();
  });
  $('tr-add').addEventListener('click', () => {
    draft.audio.tracks.push({ name: 'Neue Spur', source: 'apps', apps: [], enabled: true });
    renderTracksTable();
  });
  $('tr-apps').addEventListener('click', async () => {
    settings.audio_apps = await invoke('audio_apps');
    renderTracksTable();
  });
  brHint();
  renderTracksTable();
}

function brHint() {
  const mbMin = (draft.video.bitrate_kbps * 60) / 8 / 1000;
  const el = $('br-hint');
  if (el) el.textContent = `≈ ${mbMin.toFixed(0)} MB pro Minute Clip`;
}

const SOURCES = [
  ['apps', 'Bestimmte Programme'],
  ['rest', 'Alles andere (Spiel, Browser …)'],
  ['microphone', 'Mikrofon'],
  ['system', 'Ganzes Ausgabegerät'],
];

function deviceSelect(list, current) {
  const opts = ['<option value="">(Windows-Standardgerät)</option>'];
  let found = !current;
  for (const d of list) {
    const sel = current && d === current;
    if (sel) found = true;
    opts.push(`<option value="${esc(d)}" ${sel ? 'selected' : ''}>${esc(d)}</option>`);
  }
  if (!found) {
    // In der Config darf ein Teil des Namens stehen (wie beim Hintergrundprogramm).
    const hit = list.find((d) => d.toLowerCase().includes(current.toLowerCase()));
    const label = hit ? `${current} → ${hit}` : `${current} (gerade nicht angeschlossen)`;
    opts.push(`<option value="${esc(current)}" selected>${esc(label)}</option>`);
  }
  return `<select class="dev">${opts.join('')}</select>`;
}

function renderTracksTable() {
  const t = $('tracks-table');
  $('apps-now').textContent = (settings.audio_apps || []).join(', ') || '–';
  t.innerHTML = '<tr><th>Aktiv</th><th>Name</th><th>Quelle</th><th>Programme / Gerät</th><th></th></tr>';
  draft.audio.tracks.forEach((tr, i) => {
    const row = document.createElement('tr');
    let detail = '';
    if (tr.source === 'apps') {
      detail = `<input type="text" class="apps" value="${esc((tr.apps || []).join(', '))}" placeholder="z. B. Spotify.exe, Discord.exe">
        <select class="addapp"><option value="">+ Programm mit Ton hinzufügen …</option>${(settings.audio_apps || []).map((a) => `<option>${esc(a)}</option>`).join('')}</select>`;
    } else if (tr.source === 'rest') {
      detail = '<span class="muted">Automatisch: alle Programme mit Ton, die keine eigene Spur haben.</span>';
    } else if (tr.source === 'microphone') {
      detail = deviceSelect(settings.inputs, tr.device);
    } else {
      detail = deviceSelect(settings.outputs, tr.device);
    }
    row.innerHTML = `
      <td><input type="checkbox" class="en" ${tr.enabled !== false ? 'checked' : ''}></td>
      <td><input type="text" class="name" value="${esc(tr.name)}"></td>
      <td><select class="src">${SOURCES.map(([v, l]) => `<option value="${v}" ${v === tr.source ? 'selected' : ''}>${l}</option>`).join('')}</select></td>
      <td>${detail}</td>
      <td style="white-space:nowrap"><button class="up">↑</button><button class="down">↓</button><button class="del">✕</button></td>`;
    row.querySelector('.en').addEventListener('change', (e) => { tr.enabled = e.target.checked; });
    row.querySelector('.name').addEventListener('input', (e) => { tr.name = e.target.value; });
    row.querySelector('.src').addEventListener('change', (e) => {
      tr.source = e.target.value;
      if (tr.source !== 'apps') delete tr.apps; else tr.apps = tr.apps || [];
      if (tr.source !== 'microphone' && tr.source !== 'system') delete tr.device;
      renderTracksTable();
    });
    const apps = row.querySelector('.apps');
    if (apps) apps.addEventListener('input', (e) => {
      tr.apps = e.target.value.split(',').map((s) => s.trim()).filter(Boolean);
    });
    const add = row.querySelector('.addapp');
    if (add) add.addEventListener('change', (e) => {
      const a = e.target.value;
      if (a && !(tr.apps || []).some((x) => x.toLowerCase() === a.toLowerCase())) tr.apps = [...(tr.apps || []), a];
      renderTracksTable();
    });
    const dev = row.querySelector('.dev');
    if (dev) dev.addEventListener('change', (e) => { tr.device = e.target.value || null; });
    row.querySelector('.up').addEventListener('click', () => { if (i > 0) { [draft.audio.tracks[i - 1], draft.audio.tracks[i]] = [draft.audio.tracks[i], draft.audio.tracks[i - 1]]; renderTracksTable(); } });
    row.querySelector('.down').addEventListener('click', () => { if (i < draft.audio.tracks.length - 1) { [draft.audio.tracks[i + 1], draft.audio.tracks[i]] = [draft.audio.tracks[i], draft.audio.tracks[i + 1]]; renderTracksTable(); } });
    row.querySelector('.del').addEventListener('click', () => { draft.audio.tracks.splice(i, 1); renderTracksTable(); });
    t.appendChild(row);
  });
}

function recordHotkey() {
  const input = $('hk');
  input.value = 'Tastenkombination drücken … (Esc = abbrechen)';
  const handler = (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape') { done(); return; }
    if (['Control', 'Shift', 'Alt', 'Meta', 'AltGraph'].includes(e.key)) return;
    const parts = [];
    if (e.ctrlKey) parts.push('Ctrl');
    if (e.altKey) parts.push('Alt');
    if (e.shiftKey) parts.push('Shift');
    if (e.metaKey) parts.push('Win');
    let k = e.code;
    if (k.startsWith('Key')) k = k.slice(3);
    else if (k.startsWith('Digit')) k = k.slice(5);
    if (!parts.length && !/^F\d+$/.test(k)) {
      input.value = 'Bitte mit Strg, Alt oder Shift kombinieren (oder eine F-Taste) …';
      return;
    }
    parts.push(k);
    draft.general.hotkey = parts.join('+');
    done();
  };
  const done = () => {
    window.removeEventListener('keydown', handler, true);
    input.value = draft.general.hotkey;
  };
  window.addEventListener('keydown', handler, true);
}

$('s-save').addEventListener('click', async () => {
  $('s-msg').textContent = 'Speichere …';
  try {
    const msg = await invoke('settings_save', { config: draft, autostart });
    $('s-msg').textContent = msg;
    applyDesign(draft.ui.design, draft.ui.reduce_motion);
    lib.ui = clone(draft.ui);
    await loadSettings();
    loadLibrary();
    setTimeout(pollStatus, 1500);
  } catch (e) {
    $('s-msg').textContent = 'Nicht gespeichert: ' + e;
  }
});
$('s-revert').addEventListener('click', () => { draft = clone(settings.config); autostart = settings.autostart; renderSettings(); $('s-msg').textContent = 'Verworfen.'; });
$('s-defaults').addEventListener('click', () => {
  draft = clone(settings.defaults);
  renderSettings();
  $('s-msg').textContent = 'Standardwerte geladen – noch nicht gespeichert.';
});

// ------------------------------------------------------------------ Start
pollStatus();
loadLibrary();
