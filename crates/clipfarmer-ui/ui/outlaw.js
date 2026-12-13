// Outlaw – die beweglichen Teile des gleichnamigen Designs: Nachtszene (Sterne,
// Tafelberge mit Telegrafenleitung, Laterne, Glut, Staub), Revolvertrommel am
// Clip-Knopf, Blitzpulver beim neuen Clip, Goldnuggets und Wachssiegel beim
// Behalten. Titelleiste, Hinweise und Takt kommen aus shell.js.
'use strict';

(() => {
  const S = window.cfShell;
  const { $, NS, rand } = S;
  const active = () => S.active('outlaw');
  const motion = () => active() && S.motion();

  S.icons({
    quill: '<path d="M19.5 4.5C12 5 7.6 9.6 6.6 17.4c6-.6 10.6-4.8 12.9-12.9z"/><path d="M4 20 14.5 9.5"/>',
    scissors: '<circle cx="6.5" cy="17.5" r="2.8"/><circle cx="17.5" cy="17.5" r="2.8"/><path d="M8.4 15.4 17 4M15.6 15.4 7 4"/>',
    envelope: '<rect x="3" y="5.5" width="18" height="13" rx="1.5"/><path d="m3.6 6.6 8.4 6.9 8.4-6.9"/>',
    camera: '<rect x="3" y="7.5" width="18" height="12" rx="1.5"/><circle cx="12" cy="13.5" r="3.6"/><path d="M8 7.5 9.6 4.8h4.8L16 7.5"/>',
    // Steppenläufer: verfilztes Knäuel mit abstehenden Zweigen
    tumbleweed: '<g stroke-width="1.25"><path d="M12 3.6c3.2-.2 6.5 1.6 7.7 4.6 1.3 3.2.4 7-2.2 9.1-2.7 2.2-6.7 2.6-9.6.8C5 16.4 3.4 13 4 9.9c.6-3.4 4-6.1 8-6.3z"/>'
      + '<path d="M5 9.5c3.2-.8 7.4.6 9.8 4.4 1.2 1.9 1.6 3.9 1.3 5.6M8.4 4.6c-.6 3.4 1 7.3 4.6 9.6 2.1 1.4 4.6 1.8 6.6 1.3M18.9 7.7c-3-.3-6.4 1.4-8.3 4.8-1.4 2.4-1.6 5.1-.8 7.2"/>'
      + '<path d="M4 13.6c2.6 1.7 6.5 2 9.6.4 2.2-1.1 3.8-3 4.4-5M12.5 3.8c1.6 2.6 1.9 6.1.6 9.3-.9 2.2-2.6 4-4.6 4.9M7 18c.9-2.3 3.4-4.3 6.6-4.8 2.4-.4 4.6.1 6.1 1.2M6.3 6.6c2.4 1.3 3.8 4 3.6 7"/>'
      + '<path d="m19.4 6.3 1.8-1.6M3.9 15.9l-1.9 1M15.3 20.2l.8 1.8M4.6 7.4 2.8 6.6M12.2 3.6l.3-1.9"/></g>',
  });

  // ------------------------------------------------ Revolvertrommel am Knopf
  // Sechs Kammern laden sich während des Nachlaufs (--pn aus shell.js), die Trommel
  // dreht je Kammer um 60°. Steht in allen Designs im Knopf, sichtbar nur in Outlaw.
  (() => {
    let ch = '';
    for (let k = 0; k < 6; k++) {
      const a = (k / 6) * Math.PI * 2 - Math.PI / 2;
      const x = (12 + Math.cos(a) * 5.7).toFixed(2), y = (12 + Math.sin(a) * 5.7).toFixed(2);
      ch += `<circle class="ch" cx="${x}" cy="${y}" r="2.2"/><circle class="ld" style="--k:${k}" cx="${x}" cy="${y}" r="1.7"/>`;
    }
    const cyl = document.createElement('span');
    cyl.className = 'cyl ol-only';
    cyl.setAttribute('aria-hidden', 'true');
    cyl.innerHTML = `<svg viewBox="0 0 24 24" xmlns="${NS}">
      <path class="body" d="M12 1.6 14.6 3.2 17.6 3 19.2 5.6 21.8 7.1 21.6 10.1 22.4 12 21.6 13.9 21.8 16.9 19.2 18.4 17.6 21 14.6 20.8 12 22.4 9.4 20.8 6.4 21 4.8 18.4 2.2 16.9 2.4 13.9 1.6 12 2.4 10.1 2.2 7.1 4.8 5.6 6.4 3 9.4 3.2Z"/>
      ${ch}<circle class="pin" cx="12" cy="12" r="1.6"/></svg>`;
    $('btn-clip').prepend(cyl);
  })();

  // ------------------------------------------------------------ Szene
  // Fester Zufall, damit die Landschaft bei jedem Aufbau gleich aussieht.
  function seeded(seed) {
    let s = seed >>> 0;
    return () => {
      s = (s * 1664525 + 1013904223) >>> 0;
      return s / 4294967296;
    };
  }

  // Tafelberge (fern), Boden mit Kakteen und Telegrafenmasten (nah) – für die
  // aktuelle Fensterbreite gezeichnet, damit nichts verzerrt.
  // Koordinaten im Bild: Tafelberge bis y≈52, Boden bei y≈108 – das Bild liegt so,
  // dass der Horizont knapp über den Papieren (≈145 px) im sichtbaren Himmel bleibt.
  const RIDGE_H = 130;
  function ridgeSvg(w) {
    const r = seeded(1899);
    // ferne Tafelberge
    let far = `M0 ${RIDGE_H} L0 102`;
    let x = 0;
    while (x < w) {
      const gap = 30 + r() * 150, rise = 16 + r() * 34, top = 52 + r() * 30, flat = 50 + r() * 190, drop = 14 + r() * 30;
      const base = 99 + r() * 6;
      far += ` L${(x + gap).toFixed(0)} ${base.toFixed(0)} L${(x + gap + rise).toFixed(0)} ${top.toFixed(0)}`
        + ` L${(x + gap + rise + flat).toFixed(0)} ${(top + r() * 3).toFixed(0)} L${(x + gap + rise + flat + drop).toFixed(0)} ${(base + 1).toFixed(0)}`;
      x += gap + rise + flat + drop;
    }
    far += ` L${w} 103 L${w} ${RIDGE_H} Z`;
    // naher Boden: sanfte Hügel
    const ground = (px) => 109 + Math.sin(px / 210) * 3 + Math.sin(px / 77 + 1.3) * 1.5;
    let near = `M0 ${RIDGE_H} L0 ${ground(0).toFixed(1)}`;
    for (let px = 20; px <= w + 20; px += 20) near += ` L${px} ${ground(px).toFixed(1)}`;
    near += ` L${w + 20} ${RIDGE_H} Z`;
    // Kakteen (Saguaro): Stamm und Arme als dicke, runde Linien
    let cacti = '';
    const cactusAt = (cx, h) => {
      const b = ground(cx) + 2, top = b - h;
      const la = b - h * (0.35 + r() * 0.15), ra = b - h * (0.5 + r() * 0.15);
      cacti += `<path d="M${cx} ${b}V${top}" stroke-width="${(h / 6.5).toFixed(1)}"/>`
        + `<path d="M${cx} ${la.toFixed(1)}h-${(h / 5).toFixed(1)}v-${(h / 3.6).toFixed(1)}" stroke-width="${(h / 9).toFixed(1)}"/>`
        + `<path d="M${cx} ${ra.toFixed(1)}h${(h / 5.5).toFixed(1)}v-${(h / 4.2).toFixed(1)}" stroke-width="${(h / 9).toFixed(1)}"/>`;
    };
    for (let cx = 60 + r() * 120; cx < w; cx += 240 + r() * 380) cactusAt(Math.round(cx), 34 + r() * 22);
    // Telegrafenmasten mit durchhängenden Drähten
    let poles = '', wires = '';
    const tops = [];
    for (let px = 90 + r() * 60; px < w + 200; px += 190 + r() * 30) {
      const b = ground(px) + 1, t = b - 66;
      poles += `<path d="M${px.toFixed(1)} ${b.toFixed(1)}V${t.toFixed(1)}" stroke-width="2.6"/><path d="M${(px - 10).toFixed(1)} ${(t + 5).toFixed(1)}h20" stroke-width="2"/>`;
      tops.push([px, t + 5]);
    }
    for (let i = 1; i < tops.length; i++) {
      const [x0, y0] = tops[i - 1], [x1, y1] = tops[i];
      for (const off of [-9, 9]) {
        wires += `<path d="M${(x0 + off).toFixed(1)} ${y0.toFixed(1)}Q${((x0 + x1) / 2 + off).toFixed(1)} ${((y0 + y1) / 2 + 13).toFixed(1)} ${(x1 + off).toFixed(1)} ${y1.toFixed(1)}"/>`;
      }
    }
    return `<svg class="ol-ridge" width="${w}" height="${RIDGE_H}" viewBox="0 0 ${w} ${RIDGE_H}" xmlns="${NS}">
      <path d="${far}" fill="#24171a"/>
      <path d="${near}" fill="#0d0a08"/>
      <g fill="none" stroke="#0d0a08" stroke-linecap="round" stroke-linejoin="round">${cacti}${poles}</g>
      <g fill="none" stroke="rgba(13,10,8,.85)" stroke-width=".9">${wires}</g>
    </svg>`;
  }

  // Sternenfeld: feste Sterne als ein Bild, dazu einzelne, die funkeln.
  function starsSvg(w, h) {
    const r = seeded(77);
    let c = '';
    const n = Math.round(w / 14);
    for (let i = 0; i < n; i++) {
      const y = Math.pow(r(), 1.5) * h;
      c += `<circle cx="${(r() * w).toFixed(1)}" cy="${y.toFixed(1)}" r="${(0.35 + r() * 0.8).toFixed(2)}" opacity="${(0.25 + r() * 0.65 * (1 - y / h)).toFixed(2)}"/>`;
    }
    return `<svg class="ol-stars" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" xmlns="${NS}"><g fill="#fff3d8">${c}</g></svg>`;
  }

  const anim = { twinkles: [], embers: [], dust: [], lantern: null, fire: null, shoot: null };
  let nextShoot = 12;
  let builtFor = 0;

  function build() {
    const sky = $('sky');
    const w = Math.max(innerWidth, 900);
    builtFor = w;
    let html = '<div class="ol-sky"></div>' + starsSvg(w, 120);
    const tw = [];
    for (let i = 0; i < 9; i++) {
      tw.push({ d: rand(3, 7), ph: rand(0, 6.3) });
      html += `<i class="ol-twinkle" style="--x:${rand(3, 97).toFixed(1)}%;--y:${rand(8, 92).toFixed(0)}px;--s:${rand(5, 9).toFixed(1)}px"></i>`;
    }
    html += '<div class="ol-moon"></div><div class="ol-glow"></div>' + ridgeSvg(w)
      + '<div class="ol-ground"></div><div class="ol-lantern"></div><div class="ol-fire"></div>';
    const em = [], du = [];
    for (let i = 0; i < 12; i++) {
      em.push({ d: rand(4.5, 8.5), off: rand(0, 9), amp: rand(10, 34), f: rand(0.6, 1.6), ph: rand(0, 6.3), rise: rand(0.3, 0.55) });
      html += `<i class="ol-ember" style="--x:${rand(66, 99).toFixed(1)}%;--s:${rand(2, 3.6).toFixed(1)}px"></i>`;
    }
    for (let i = 0; i < 10; i++) {
      du.push({ a: rand(0, 6.3), b: rand(0, 6.3), c: rand(0, 6.3) });
      html += `<i class="ol-dust" style="--x:${rand(2, 38).toFixed(1)}%;--y:${rand(28, 78).toFixed(1)}%;--s:${rand(1.4, 2.8).toFixed(1)}px"></i>`;
    }
    html += '<div class="ol-shoot"></div><div class="ol-vignette"></div>';
    sky.innerHTML = html;
    anim.twinkles = [...sky.querySelectorAll('.ol-twinkle')].map((el, i) => ({ el, ...tw[i] }));
    anim.embers = [...sky.querySelectorAll('.ol-ember')].map((el, i) => ({ el, ...em[i] }));
    anim.dust = [...sky.querySelectorAll('.ol-dust')].map((el, i) => ({ el, ...du[i] }));
    anim.lantern = sky.querySelector('.ol-lantern');
    anim.fire = sky.querySelector('.ol-fire');
    anim.shoot = sky.querySelector('.ol-shoot');
  }

  // Unruhiges Licht: Summe einiger Sinuswellen, 0…1.
  const flicker = (t, k) => 0.5 + 0.22 * Math.sin(t * 7.3 + k) + 0.16 * Math.sin(t * 13.1 + 2 * k) + 0.12 * Math.sin(t * 23.7 + 3 * k);

  function tick(t) {
    for (const s of anim.twinkles) {
      const v = Math.max(0, Math.sin((t * 2 * Math.PI) / s.d + s.ph));
      const k = v * v * v;
      s.el.style.opacity = (0.15 + 0.85 * k).toFixed(3);
      s.el.style.transform = `scale(${(0.5 + 0.6 * k).toFixed(3)})`;
    }
    const h = innerHeight;
    for (const e of anim.embers) {
      const p = ((t + e.off) / e.d) % 1;
      const o = p < 0.08 ? p / 0.08 : Math.pow(1 - p, 1.3);
      e.el.style.opacity = o.toFixed(3);
      e.el.style.transform = `translate3d(${(Math.sin(p * 6.28 * e.f + e.ph) * e.amp).toFixed(1)}px,${(-p * h * e.rise).toFixed(1)}px,0) scale(${(1 - 0.55 * p).toFixed(3)})`;
    }
    for (const d of anim.dust) {
      const x = Math.sin(t / 7 + d.a) * 18 + Math.sin(t / 3.1 + d.b) * 5;
      const y = Math.cos(t / 9 + d.a) * 14 + Math.sin(t / 4.3 + d.c) * 4;
      d.el.style.opacity = (0.12 + 0.5 * (0.5 + 0.5 * Math.sin(t / 5 + d.c))).toFixed(3);
      d.el.style.transform = `translate3d(${x.toFixed(1)}px,${y.toFixed(1)}px,0)`;
    }
    if (anim.lantern) anim.lantern.style.opacity = (0.8 + 0.2 * flicker(t, 0)).toFixed(3);
    if (anim.fire) anim.fire.style.opacity = (0.7 + 0.3 * flicker(t * 1.3, 1.7)).toFixed(3);
    if (anim.shoot && t > nextShoot) {
      nextShoot = t + rand(18, 40);
      shootingStar();
    }
  }

  function shootingStar() {
    const el = anim.shoot;
    const x = rand(0.15, 0.85) * innerWidth, y = rand(14, 90);
    const ang = rand(14, 28);
    const dx = Math.cos((ang * Math.PI) / 180) * 300, dy = Math.sin((ang * Math.PI) / 180) * 300;
    el.animate([
      { opacity: 0, transform: `translate(${x}px,${y}px) rotate(${ang}deg) scaleX(.2)` },
      { opacity: 1, transform: `translate(${x + dx * 0.3}px,${y + dy * 0.3}px) rotate(${ang}deg) scaleX(1)`, offset: 0.3 },
      { opacity: 0, transform: `translate(${x + dx}px,${y + dy}px) rotate(${ang}deg) scaleX(.6)` },
    ], { duration: 750, easing: 'cubic-bezier(.3,.1,.5,1)' });
  }

  function reset() {
    for (const s of [...anim.twinkles, ...anim.embers, ...anim.dust]) { s.el.style.removeProperty('opacity'); s.el.style.removeProperty('transform'); }
    anim.lantern?.style.removeProperty('opacity');
    anim.fire?.style.removeProperty('opacity');
  }

  function leave() {
    reset();
    $('sky').innerHTML = '';
    anim.twinkles = anim.embers = anim.dust = [];
    anim.lantern = anim.fire = anim.shoot = null;
    builtFor = 0;
  }

  S.register('outlaw', { build, tick, reset, leave });

  // Breiteres Fenster: Landschaft und Sterne neu zeichnen (schmaler reicht die alte).
  let resizeTimer = null;
  window.addEventListener('resize', () => {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => {
      if (!active() || !builtFor || innerWidth <= builtFor) return;
      build();
      if (!S.motion()) reset();
    }, 250);
  });

  // ------------------------------------------------------------- Effekte
  // Hahn spannen: Trommel dreht einmal, wenn „Clip speichern“ geklickt wird.
  document.addEventListener('cf:clip-requested', () => {
    if (!motion()) return;
    const b = $('btn-clip');
    b.classList.remove('cock');
    void b.offsetWidth;
    b.classList.add('cock');
    setTimeout(() => b.classList.remove('cock'), 500);
  });

  // Blitzpulver wie beim Fotografen um 1900: kurzer warmer Blitz, dann Rauch.
  function flashPowder(at) {
    if (!motion() || !at) return;
    const [x, y] = at;
    const flash = S.spawn('ol-flash', 0, 0, 700, { '--fx': x + 'px', '--fy': y + 'px' });
    flash.animate([{ opacity: 0 }, { opacity: 0.75, offset: 0.1 }, { opacity: 0 }], { duration: 600, easing: 'ease-out' });
    // Der Knopf sitzt ganz oben: Rauch quillt seitlich und etwas nach unten.
    for (let i = 0; i < 9; i++) {
      const p = S.spawn('ol-smoke', x + rand(-14, 14), y + rand(0, 10), 1800);
      const dx = rand(-90, 90), dy = rand(-6, 48), s = rand(1.8, 3.2);
      p.animate([
        { opacity: 0, transform: 'scale(.35)' },
        { opacity: 0.9, transform: `translate(${dx * 0.25}px,${dy * 0.2}px) scale(.9)`, offset: 0.15 },
        { opacity: 0, transform: `translate(${dx}px,${dy}px) scale(${s})` },
      ], { duration: rand(1100, 1600), delay: rand(0, 120), easing: 'cubic-bezier(.2,.7,.3,1)', fill: 'both' });
    }
  }

  document.addEventListener('cf:clip-saved', () => {
    if (active()) flashPowder(S.clipOrigin());
  });

  // Goldnuggets fliegen ins Kontobuch zu „Saved“.
  function flyNuggets(sources, target) {
    if (!motion() || !target) return;
    const [tx, ty] = target;
    sources.slice(0, 6).forEach(([sx, sy], i) => {
      for (let k = 0; k < 4; k++) {
        const n = S.spawn('ol-nugget', 0, 0, 2400);
        const cx = (sx + tx) / 2 + rand(-80, 40), cy = Math.min(sy, ty) - rand(40, 130);
        n.style.offsetPath = `path("M ${sx + rand(-14, 14)} ${sy + rand(-8, 8)} Q ${cx} ${cy} ${tx} ${ty}")`;
        n.style.offsetRotate = '0deg';
        const a = n.animate([
          { offsetDistance: '0%', transform: 'scale(.2) rotate(0deg)', opacity: 0 },
          { offsetDistance: '12%', transform: 'scale(1.4) rotate(120deg)', opacity: 1, offset: 0.12 },
          { offsetDistance: '100%', transform: 'scale(.7) rotate(400deg)', opacity: 1 },
        ], { duration: 760 + k * 70, delay: i * 60 + k * 70, easing: 'cubic-bezier(.55,0,.35,1)', fill: 'both' });
        a.onfinish = () => n.remove();
      }
    });
    setTimeout(() => {
      S.ring(tx, ty, '#e9c47c');
      S.bump(S.savedRow());
    }, 860 + Math.min(sources.length, 6) * 60);
  }

  // Frisch behaltene Clips: das Wachssiegel wird beim nächsten Zeichnen „aufgedrückt“.
  const sealNames = new Map(); // Name → Zeitpunkt
  document.addEventListener('cf:saved', (e) => {
    if (!active() || !e.detail.saved) return;
    const cards = e.detail.paths.map(S.cardFor).filter(Boolean);
    const now = performance.now();
    for (const c of cards) sealNames.set(c.querySelector('.title')?.textContent, now);
    const li = S.savedRow();
    const c = S.center(li);
    const target = c ? [li.getBoundingClientRect().left + 20, c[1]] : null;
    flyNuggets(cards.map((card) => {
      const r = card.getBoundingClientRect();
      return [r.right - 40, r.top + 30];
    }), target);
  });
  new MutationObserver(() => {
    if (!active() || !sealNames.size) return;
    const now = performance.now();
    for (const card of $('grid').querySelectorAll('.card.is-saved')) {
      const name = card.querySelector('.title')?.textContent;
      const at = sealNames.get(name);
      if (at === undefined) continue;
      sealNames.delete(name);
      if (now - at < 5000 && motion()) card.classList.add('sealing');
    }
    for (const [name, at] of sealNames) if (now - at > 5000) sealNames.delete(name);
  }).observe($('grid'), { childList: true });
})();
