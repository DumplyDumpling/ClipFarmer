// Aozora – die beweglichen Teile des gleichnamigen Designs: Himmel (Wolken,
// Lichtpunkte, Sonnenringe), Papierflieger beim neuen Clip, Sterne beim Behalten.
// Titelleiste, Hinweise und Takt kommen aus shell.js.
'use strict';

(() => {
  const S = window.cfShell;
  const { $, NS, rand } = S;
  const active = () => S.active('aozora');
  const motion = () => active() && S.motion();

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

  // Bewegte Teile (vom Takt der Shell gesteuert)
  const anim = { clouds: [], motes: [], sparks: [], rays: null, sun: null, rings: [], leaf: null, word: null };
  let nextGlint = 4;

  function build() {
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

  function tick(t) {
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
  }

  // Ruhestellung (z. B. bei „Animationen reduzieren“): Wolken an ihren festen Plätzen.
  function reset() {
    for (const c of anim.clouds) c.el.style.removeProperty('transform');
    for (const m of [...anim.motes, ...anim.sparks]) { m.el.style.removeProperty('opacity'); m.el.style.removeProperty('transform'); }
    for (const el of [anim.rays, anim.sun, ...anim.rings]) el?.style.removeProperty('transform');
    anim.leaf?.style.removeProperty('--leaf');
  }

  function leave() {
    reset();
    $('sky').innerHTML = '';
    for (const k of ['clouds', 'motes', 'sparks', 'rings']) anim[k] = [];
    anim.rays = anim.sun = null;
  }

  S.register('aozora', { build, tick, reset, leave });

  // ------------------------------------------------------------- Effekte
  const PLANE = `<svg viewBox="0 0 32 32" xmlns="${NS}"><path d="M2 6 30 16 9 16Z" fill="#fff"/><path d="M2 26 30 16 9 16Z" fill="#cfe4f6"/>
    <path d="M2 6 30 16 2 26 9 16Z" fill="none" stroke="#1e2738" stroke-width="1.5" stroke-linejoin="round"/><path d="M9 16H30" stroke="#1e2738" stroke-width="1.1"/></svg>`;

  // Papierflieger auf einer Bogenbahn (durch den Himmel) von a nach b.
  function flyPlane(a, b) {
    if (!motion() || !a || !b) return;
    const [x0, y0] = a, [x1, y1] = b;
    const cx = (x0 + x1) / 2 + (x1 - x0) * 0.15;
    const cy = Math.max(20, Math.min(y0, y1) - 160);
    const d = `M ${x0.toFixed(1)} ${y0.toFixed(1)} Q ${cx.toFixed(1)} ${cy.toFixed(1)} ${x1.toFixed(1)} ${y1.toFixed(1)}`;
    const layer = S.fxLayer();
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
      S.ring(x1, y1, '#e85d4a');
      plane.animate([{ opacity: 0.85 }, { opacity: 0, transform: 'scale(.3)' }], { duration: 200, fill: 'forwards' });
      svg.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 600, fill: 'forwards' });
    }, dur);
    setTimeout(() => { plane.remove(); svg.remove(); }, dur + 700);
  }

  // Ein paar Sterne fliegen zu „Saved“ in der Seitenleiste.
  function flyStars(sources, target) {
    if (!motion() || !target) return;
    const [tx, ty] = target;
    const layer = S.fxLayer();
    sources.slice(0, 6).forEach(([sx, sy], i) => {
      for (let k = 0; k < 3; k++) {
        const s = document.createElement('div');
        s.className = 'fx-star';
        const cx = (sx + tx) / 2 + rand(-60, 60), cy = Math.min(sy, ty) - rand(60, 140);
        s.style.offsetPath = `path("M ${sx} ${sy} Q ${cx} ${cy} ${tx} ${ty}")`;
        s.style.offsetRotate = '0deg';
        layer.appendChild(s);
        const a = s.animate([
          { offsetDistance: '0%', transform: 'scale(.3) rotate(0deg)', opacity: 0 },
          { offsetDistance: '15%', transform: 'scale(1.2) rotate(90deg)', opacity: 1, offset: 0.15 },
          { offsetDistance: '100%', transform: 'scale(.5) rotate(320deg)', opacity: 0.9 },
        ], { duration: 820 + k * 90, delay: i * 70 + k * 80, easing: 'cubic-bezier(.5,0,.3,1)', fill: 'both' });
        a.onfinish = () => s.remove();
      }
    });
    setTimeout(() => {
      S.ring(tx, ty, '#f2a33d');
      S.bump(S.savedRow());
    }, 900 + Math.min(sources.length, 6) * 70);
  }

  document.addEventListener('cf:clip-saved', () => {
    if (!active()) return;
    const grid = $('grid');
    const gr = grid.getBoundingClientRect();
    const to = gr.width ? [gr.left + Math.min(130, gr.width / 2), gr.top + 70] : S.center(document.querySelector('.tab[data-view="library"]'));
    flyPlane(S.clipOrigin(), to);
  });

  document.addEventListener('cf:saved', (e) => {
    if (!active() || !e.detail.saved) return;
    const li = S.savedRow();
    const c = S.center(li);
    const target = c ? [li.getBoundingClientRect().left + 22, c[1]] : null;
    let sources = e.detail.paths.map(S.cardFor).filter(Boolean).map((card) => {
      const r = card.getBoundingClientRect();
      return [r.right - 50, r.bottom - 26];
    });
    if (!sources.length && $('ed-save').getBoundingClientRect().width) sources = [S.center($('ed-save'))];
    flyStars(sources, target);
  });
})();
