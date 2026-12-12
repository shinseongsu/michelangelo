/**
 * The script inside every exported page. It reads only `data-*` attributes written by exportHtml (numbers and
 * strings it generated or sanitized), so it never evaluates anything from the design file.
 *
 * - Pages: `.page` elements; links with `data-goto`/`data-section` switch pages and scroll to sections.
 * - Overlays: `[data-overlay]` elements opened by `data-open` links or tap interactions.
 * - Variant interactions: `[data-ix]` instance roots hold their state in `data-v`; CSS keyed by it does the rest.
 * - Effects: `data-appear`, `data-loop`, `data-st` (scroll transform), `data-ss` (scroll speed), `data-ticker`, `data-te` (text).
 * - Media: `<video>` plays itself; `data-lottie` and `data-rive` layers load a pinned player from a CDN when a page has one.
 *   Their files are only fetched as data: Lottie uses the light build, which does not run expressions.
 */
import { LOTTIE_URL, RIVE_URL, RIVE_WASM_URL } from './media';

export const RUNTIME = String.raw`(function () {
'use strict';
var body = document.body;
var root = document.documentElement;
var pages = [].slice.call(document.querySelectorAll('.page'));
var mode = body.dataset.rm || 'user';
var reduced = mode === 'always' || (mode !== 'ignore' && !!window.matchMedia && matchMedia('(prefers-reduced-motion: reduce)').matches);
if (reduced) root.classList.add('rm');
var LINEAR = !!(window.CSS && CSS.supports && CSS.supports('transition-timing-function', 'linear(0, 1)'));
var current = null;
var scrubs = [], dirEls = [], scrollMoves = [], overlays = [];

function data(el, key) { try { return JSON.parse(el.dataset[key]); } catch (e) { return null; } }
function easing(t) { return (LINEAR && t.l) || t.e; }
function each(list, fn) { [].forEach.call(list, fn); }
function within(scope, sel) { var out = [].slice.call(scope.querySelectorAll(sel)); if (scope.matches(sel)) out.unshift(scope); return out; }
function docTop(el) { var y = 0; for (var e = el; e; e = e.offsetParent) y += e.offsetTop; return y; }

/* ---- motion values to keyframes (individual transform properties, so hover's transform still applies) ---- */
function frame(v, onlyOpacity) {
  v = v || {};
  var k = {};
  if (v.opacity != null) k.opacity = v.opacity;
  if (onlyOpacity) return k;
  k.translate = (v.x || 0) + 'px ' + (v.y || 0) + 'px';
  k.scale = String(v.scale == null ? 1 : v.scale);
  k.rotate = (v.rotate || 0) + 'deg';
  if (v.rotateX || v.rotateY || v.skew) k.transform = 'perspective(800px) rotateX(' + (v.rotateX || 0) + 'deg) rotateY(' + (v.rotateY || 0) + 'deg) skew(' + (v.skew || 0) + 'deg)';
  return k;
}
function play(el, kf, opts) {
  try { return el.animate(kf, opts); } catch (e) { opts.easing = 'ease-out'; return el.animate(kf, opts); }
}
/** Animates between two looks; a missing side is the layer's own design. */
function animate(el, from, to, t, extra) {
  if (el._anim) el._anim.cancel();
  var kf;
  if (from && to) kf = [frame(from, reduced), frame(to, reduced)];
  else if (from) { kf = [frame(from, reduced)]; kf[0].offset = 0; }
  else kf = [frame(to, reduced)];
  var a = play(el, kf, { duration: t.d, delay: t.w + (extra || 0), easing: easing(t), fill: 'both' });
  el._anim = a;
  if (!to) a.onfinish = function () { if (el._anim === a) { a.cancel(); el._anim = null; } };
  return a;
}
/** Shows a look at once and keeps it. */
function hold(el, v) {
  if (el._anim) el._anim.cancel();
  var f = frame(v, reduced);
  var a = el.animate([f, f], { duration: 1, fill: 'both' });
  a.pause();
  el._anim = a;
}

/** Calls onIn when enough of el is in the window, and onOut (with replay) when it leaves. */
function watch(el, o, onIn, onOut) {
  var th = o.th == null ? 0.15 : o.th;
  var shown = false;
  var opts = { threshold: [0, th, 1], rootMargin: '0px 0px ' + (-(o.off || 0)) + 'px 0px' };
  var cb = function (entries) {
    entries.forEach(function (e) {
      var bounds = e.rootBounds ? e.rootBounds.height : innerHeight;
      var enough = e.isIntersecting && (e.intersectionRatio >= th - 0.001 || e.intersectionRect.height >= bounds * th);
      if (enough && !shown) { shown = true; onIn(); if (!o.rp) io.disconnect(); }
      else if (!e.isIntersecting && shown && o.rp) { shown = false; if (onOut) onOut(); }
    });
  };
  var io;
  // The document as root makes rootMargin work inside a sandboxed preview frame too.
  try { opts.root = document; io = new IntersectionObserver(cb, opts); } catch (err) { delete opts.root; io = new IntersectionObserver(cb, opts); }
  io.observe(el);
  return io;
}

/* ---- appear ---- */
function appear(el) {
  var a = data(el, 'appear');
  if (!a) return;
  if (el._io) el._io.disconnect();
  if (a.tr === 'scrollDown' || a.tr === 'scrollUp') { el._ap = a; el._moved = false; if (dirEls.indexOf(el) < 0) dirEls.push(el); return; }
  hold(el, a.from);
  var out = false;
  var enter = function () { animate(el, out ? (a.exit || a.from) : a.from, null, a.t); out = false; };
  if (a.tr === 'load') enter();
  else el._io = watch(el, a, enter, function () { out = true; animate(el, null, a.exit || a.from, a.t); });
}
var lastY = 0, lastDir = 0;
function scrollDirection() {
  var y = scrollY, dir = y > lastY ? 1 : y < lastY ? -1 : 0;
  lastY = y;
  if (!dir || (dir === lastDir && y > 0)) return;
  lastDir = dir;
  dirEls.forEach(function (el) {
    if (!current || !current.contains(el)) return;
    var a = el._ap, want = y > 0 && (a.tr === 'scrollDown') === (dir > 0);
    if (want && !el._moved) { el._moved = true; animate(el, null, a.from, a.t); }
    else if (!want && el._moved) { el._moved = false; animate(el, a.from, null, a.t); }
  });
}

/* ---- loop ---- */
function loop(el) {
  var l = data(el, 'loop');
  if (!l) return;
  var to = frame(l.to, reduced);
  if (reduced && to.opacity == null) return;
  play(el, [to], { duration: l.t.d || 1000, delay: l.t.w, easing: easing(l.t), iterations: Infinity, direction: l.mirror ? 'alternate' : 'normal' });
}

/* ---- scroll transform and scroll speed ---- */
var DEF = { opacity: 1, x: 0, y: 0, scale: 1, rotate: 0 };
function scrub() {
  var vh = innerHeight, y = scrollY;
  scrubs.forEach(function (it) {
    var el = it.el;
    if (!current || !current.contains(el)) return;
    var top = docTop(el), h = el.offsetHeight, v = {};
    if (it.s) {
      var s = it.s, p = s.tr === 'page' ? (y - s.s) / ((s.e - s.s) || 1) : ((y + vh - top) / (vh + h) - s.s) / ((s.e - s.s) || 1);
      p = Math.max(0, Math.min(1, p));
      Object.keys(DEF).forEach(function (k) {
        if (s.from[k] == null && s.to[k] == null) return;
        var a = s.from[k] == null ? DEF[k] : s.from[k], b = s.to[k] == null ? DEF[k] : s.to[k];
        v[k] = a + (b - a) * p;
      });
    }
    if (it.sp != null && !reduced) v.y = (v.y || 0) + (y - (top + h / 2 - vh / 2)) * (1 - it.sp);
    if (v.opacity != null) el.style.opacity = v.opacity;
    if (reduced) return;
    if (v.x != null || v.y != null) el.style.translate = (v.x || 0) + 'px ' + (v.y || 0) + 'px';
    if (v.scale != null) el.style.scale = v.scale;
    if (v.rotate != null) el.style.rotate = v.rotate + 'deg';
  });
}

/* ---- ticker ---- */
function ticker(el) {
  var t = data(el, 'ticker');
  if (!t) return;
  var vertical = t.dir === 'up' || t.dir === 'down';
  var cs = getComputedStyle(el);
  var gap = t.gap != null ? t.gap : parseFloat(vertical ? cs.rowGap : cs.columnGap) || 0;
  var track = document.createElement('div');
  track.className = 'ticker-track';
  track.style.cssText = 'display:flex;flex-shrink:0;flex-direction:' + (vertical ? 'column' : 'row') + ';gap:' + gap + 'px;align-items:' + cs.alignItems + (vertical ? ';height:max-content' : ';width:max-content');
  while (el.firstChild) track.appendChild(el.firstChild);
  el.appendChild(track);
  el.style.overflow = 'hidden';
  var items = [].slice.call(track.children);
  if (!items.length) return;
  var copy = function () {
    items.forEach(function (c) {
      var k = c.cloneNode(true);
      k.setAttribute('aria-hidden', 'true');
      k.removeAttribute('id');
      each(k.querySelectorAll('[id]'), function (x) { x.removeAttribute('id'); });
      track.appendChild(k);
    });
  };
  copy();
  var second = track.children[items.length];
  var dist = vertical ? second.offsetTop - items[0].offsetTop : second.offsetLeft - items[0].offsetLeft;
  if (dist <= 0) return;
  var box = vertical ? el.clientHeight : el.clientWidth;
  for (var sets = 2; sets * dist < box + dist && sets < 50; sets++) copy();
  var speed = t.speed > 0 ? t.speed : 50, back = t.dir === 'right' || t.dir === 'down';
  var f = function (px) { return { transform: (vertical ? 'translateY(' : 'translateX(') + px + 'px)' }; };
  var anim = track.animate(back ? [f(-dist), f(0)] : [f(0), f(-dist)], { duration: (dist / speed) * 1000, iterations: Infinity });
  if (reduced) anim.pause();
  if (t.hover != null) {
    el.addEventListener('mouseenter', function () { anim.playbackRate = t.hover / speed; });
    el.addEventListener('mouseleave', function () { anim.playbackRate = 1; });
  }
}

/* ---- text effect ---- */
function splitText(el) {
  var t = data(el, 'te');
  if (!t) return;
  var text = el.textContent, pieces = [];
  el.textContent = '';
  text.split(/(\s+)/).forEach(function (w) {
    if (!w) return;
    if (/^\s+$/.test(w)) { el.appendChild(document.createTextNode(w)); return; }
    var word = document.createElement('span');
    word.style.display = 'inline-block';
    word.style.whiteSpace = 'pre';
    if (t.split === 'char') {
      Array.from(w).forEach(function (ch) { var c = document.createElement('span'); c.style.display = 'inline-block'; c.textContent = ch; word.appendChild(c); pieces.push(c); });
    } else { word.textContent = w; pieces.push(word); }
    el.appendChild(word);
  });
  var lines = [];
  pieces.forEach(function (p, i) {
    if (t.split !== 'line') { p._i = i; return; }
    var top = Math.round(p.offsetTop);
    if (lines.indexOf(top) < 0) lines.push(top);
    p._i = lines.indexOf(top);
  });
  el._te = { t: t, pieces: pieces };
}
function textEffect(el) {
  var te = el._te;
  if (!te) return;
  var t = te.t;
  if (el._io) el._io.disconnect();
  te.pieces.forEach(function (p) { hold(p, t.from); });
  var enter = function () { te.pieces.forEach(function (p) { animate(p, t.from, null, t.t, p._i * t.st); }); };
  if (t.tr === 'inView') el._io = watch(el, { th: 0.3, rp: t.rp }, enter, function () { te.pieces.forEach(function (p) { hold(p, t.from); }); });
  else enter();
}

/* ---- variant interactions ---- */
function setState(r, k, t) {
  k = String(k);
  if (r.dataset.v === k) return;
  var els = [r].concat([].slice.call(r.querySelectorAll('*')));
  var hidden = els.map(function (el) { return getComputedStyle(el).display === 'none'; });
  if (t) els.forEach(function (el) { el.style.transition = (reduced ? 'opacity ' : 'all ') + t.d + 'ms ' + easing(t) + ' ' + t.w + 'ms'; });
  r.dataset.v = k;
  var ft = t || r._t;
  // Layers that only exist in the new variant fade in, as Framer cross-fades them.
  if (ft && ft.d) els.forEach(function (el, i) { if (hidden[i] && getComputedStyle(el).display !== 'none') play(el, [{ opacity: 0, offset: 0 }], { duration: ft.d, delay: ft.w, easing: 'ease-out' }); });
  if (t) { clearTimeout(r._clear); r._clear = setTimeout(function () { els.forEach(function (el) { el.style.transition = ''; }); }, t.d + t.w + 50); }
  delays(r);
}
function delays(r) {
  (r._timers || []).forEach(clearTimeout);
  r._timers = [];
  var cur = r.dataset.v;
  r._moves.forEach(function (m) {
    if (m.on === 'delay' && m.go[cur] != null) r._timers.push(setTimeout(function () { if (r.dataset.v === cur) setState(r, m.go[cur], m.t); }, m.d || 0));
  });
}
function fire(r, m) { var n = m.go[r.dataset.v]; if (n != null) setState(r, n, m.t); }
function interactions(r) {
  var moves = data(r, 'ix');
  if (!moves) return;
  r._moves = moves;
  r._t = data(r, 't');
  moves.forEach(function (m) {
    if (m.on === 'mouseEnter') r.addEventListener('mouseenter', function () { fire(r, m); });
    else if (m.on === 'mouseLeave') r.addEventListener('mouseleave', function () { fire(r, m); });
    else if (m.on === 'press') r.addEventListener('pointerdown', function (e) {
      if (e.button || e._ix) return;
      var cur = r.dataset.v;
      if (m.go[cur] == null) return;
      e._ix = true;
      setState(r, m.go[cur], m.t);
      var up = function () { removeEventListener('pointerup', up); removeEventListener('pointercancel', up); setState(r, cur, m.t); };
      addEventListener('pointerup', up);
      addEventListener('pointercancel', up);
    });
    else if (m.on === 'inView') watch(r, { th: 0.3, rp: m.rp }, function () { var cur = r.dataset.v; if (m.go[cur] != null) { m.back = cur; setState(r, m.go[cur], m.t); } }, function () { if (m.back != null) setState(r, m.back, m.t); });
    else if (m.on === 'scroll') scrollMoves.push({ r: r, m: m });
  });
  r.addEventListener('click', function (e) {
    if (e._ix) return;
    var cur = r.dataset.v;
    var done = moves.some(function (m) {
      if (m.on !== 'tap') return false;
      if (m.ov) { openOverlay(m.ov); return true; }
      if (m.go[cur] != null) { r._back = cur; setState(r, m.go[cur], m.t); return true; }
      if (m.tg && r._back != null) { var b = r._back; r._back = null; setState(r, b, m.t); return true; }
      return false;
    });
    // The innermost instance handles a tap; outer ones see it as done.
    if (done) e._ix = true;
  });
  delays(r);
}
function scrollInteractions() {
  scrollMoves.forEach(function (it) {
    var r = it.r, m = it.m;
    if (!current || !current.contains(r)) return;
    var past = scrollY >= m.off;
    if (past && !m.past) { m.past = true; var cur = r.dataset.v; if (m.go[cur] != null) { m.back = cur; setState(r, m.go[cur], m.t); } }
    else if (!past && m.past) { m.past = false; if (m.back != null) setState(r, m.back, m.t); }
  });
}

/* ---- overlays ---- */
function openOverlay(id) {
  var o = document.getElementById(id);
  if (!o || !o.hasAttribute('data-overlay') || overlays.indexOf(o) >= 0) return;
  o.classList.remove('off');
  overlays.push(o);
  root.style.overflow = 'hidden';
  if (!o._ready) { o._ready = true; setup(o); }
  play(o, [{ opacity: 0 }, { opacity: 1 }], { duration: reduced ? 0 : 200, easing: 'ease-out' });
  replay(o);
}
function closeOverlay(o) {
  o = o || overlays[overlays.length - 1];
  var i = overlays.indexOf(o);
  if (i < 0) return;
  overlays.splice(i, 1);
  if (!overlays.length) root.style.overflow = '';
  play(o, [{ opacity: 1 }, { opacity: 0 }], { duration: reduced ? 0 : 150, easing: 'ease-in', fill: 'forwards' }).onfinish = function () {
    if (overlays.indexOf(o) < 0) { o.classList.add('off'); o.getAnimations().forEach(function (a) { if (a.effect && a.effect.target === o) a.cancel(); }); }
  };
}

/* ---- pages ---- */
/** One-time work that needs layout: tickers, text splitting, loops, scroll effects, interactions. */
function setup(scope) {
  within(scope, '[data-ticker]').forEach(ticker);
  within(scope, '[data-te]').forEach(splitText);
  within(scope, '[data-loop]').forEach(loop);
  within(scope, '[data-st],[data-ss]').forEach(function (el) { scrubs.push({ el: el, s: data(el, 'st'), sp: el.dataset.ss ? +el.dataset.ss : null }); });
  within(scope, '[data-ix]').forEach(interactions);
}
/** Effects that play each time a page or overlay opens. */
function replay(scope) {
  within(scope, '[data-appear]').forEach(appear);
  within(scope, '[data-te]').forEach(textEffect);
}
function enter(page) {
  // Coming back to a page starts its components over, as a freshly opened page does.
  if (page._ready) within(page, '[data-ix]').forEach(function (r) { if (r._moves) { r.dataset.v = '0'; r._back = null; delays(r); } });
  else { page._ready = true; setup(page); }
  replay(page);
  scrub();
}
var KEYFRAMES = {
  fade: [[{ opacity: 1 }, { opacity: 0 }], [{ opacity: 0 }, { opacity: 1 }]],
  slideLeft: [null, [{ transform: 'translateX(100%)' }, { transform: 'none' }]],
  slideRight: [null, [{ transform: 'translateX(-100%)' }, { transform: 'none' }]],
  slideUp: [null, [{ transform: 'translateY(100%)' }, { transform: 'none' }]],
  push: [[{ transform: 'none' }, { transform: 'translateX(-100%)' }], [{ transform: 'translateX(100%)' }, { transform: 'none' }]],
  scale: [[{ opacity: 1 }, { opacity: 0 }], [{ opacity: 0, transform: 'scale(.92)' }, { opacity: 1, transform: 'none' }]]
};
function show(id, animated) {
  var next = document.getElementById(id);
  if (!next || !next.classList.contains('page') || next === current) return;
  var swap = function () { pages.forEach(function (p) { p.classList.toggle('off', p !== next); }); current = next; scrollTo(0, 0); enter(next); };
  var pt = animated && current ? data(next, 'pt') : null;
  var kf = pt && KEYFRAMES[pt.type];
  if (!kf || (reduced && pt.type !== 'fade')) return swap();
  var opts = { duration: pt.t.d, delay: pt.t.w, easing: easing(pt.t), fill: 'both' };
  root.dataset.pt = pt.type;
  var done = function () { delete root.dataset.pt; };
  if (document.startViewTransition) {
    var vt = document.startViewTransition(swap);
    vt.ready.then(function () {
      if (kf[0]) play(root, kf[0], Object.assign({ pseudoElement: '::view-transition-old(root)' }, opts));
      play(root, kf[1], Object.assign({ pseudoElement: '::view-transition-new(root)' }, opts));
    }).catch(function () {});
    vt.finished.then(done, done);
  } else {
    swap();
    play(next, kf[1], opts).onfinish = done;
  }
}
function scrollToSection(id, smooth, off) {
  var el = current && [].filter.call(current.querySelectorAll('[data-id]'), function (x) { return x.dataset.id === id; })[0];
  if (el) scrollTo({ top: Math.max(0, docTop(el) - off), behavior: smooth && !reduced ? 'smooth' : 'auto' });
}

document.addEventListener('click', function (e) {
  var t = e.target;
  if (t.classList && t.classList.contains('ovl-bg')) { if (t.parentNode.dataset.bgclose !== '0') closeOverlay(t.parentNode); return; }
  var a = t.closest && t.closest('a[data-goto],a[data-section],a[data-open],a[data-close]');
  if (!a) return;
  e.preventDefault();
  var inOverlay = a.closest('[data-overlay]');
  if (a.hasAttribute('data-close')) return closeOverlay(inOverlay);
  if (a.dataset.open) return openOverlay(a.dataset.open);
  if (inOverlay) closeOverlay(inOverlay);
  var other = a.dataset.goto && a.dataset.goto !== (current && current.id);
  if (other) show(a.dataset.goto, true);
  if (a.dataset.section) scrollToSection(a.dataset.section, a.dataset.smooth !== '0' && !other, +a.dataset.offset || 0);
});
document.addEventListener('keydown', function (e) {
  var top = overlays[overlays.length - 1];
  if (e.key === 'Escape' && top && top.dataset.esc !== '0') closeOverlay(top);
});
var ticking = false;
addEventListener('scroll', function () {
  if (ticking) return;
  ticking = true;
  requestAnimationFrame(function () { ticking = false; scrub(); scrollDirection(); scrollInteractions(); });
}, { passive: true });
addEventListener('resize', scrub);

/* ---- media: video speed, Lottie and Rive players ---- */
var libs = {};
function lib(url, name, cb) {
  if (window[name]) return cb(window[name]);
  var l = libs[url];
  if (!l) {
    l = libs[url] = [];
    var s = document.createElement('script');
    s.src = url; s.async = true; s.crossOrigin = 'anonymous';
    s.onload = function () { l.forEach(function (f) { if (window[name]) f(window[name]); }); };
    document.head.appendChild(s);
  }
  l.push(cb);
}
function fileOf(o) { return o.a != null ? (window.__assets || [])[o.a] : o.src; }
each(document.querySelectorAll('video'), function (v) {
  if (v.dataset.rate) v.playbackRate = +v.dataset.rate || 1;
  if (reduced && v.autoplay) { v.autoplay = false; v.pause(); }
});
each(document.querySelectorAll('[data-lottie]'), function (el) {
  var o = data(el, 'lottie');
  if (!o || !fileOf(o)) return;
  lib('${LOTTIE_URL}', 'lottie', function (L) {
    fetch(fileOf(o)).then(function (r) { return r.json(); }).then(function (json) {
      var a = L.loadAnimation({ container: el, renderer: 'svg', loop: o.loop, autoplay: o.auto && !reduced, animationData: json, rendererSettings: { preserveAspectRatio: o.par } });
      a.setSpeed(o.speed || 1);
    }).catch(function () {});
  });
});
each(document.querySelectorAll('canvas[data-rive]'), function (el) {
  var o = data(el, 'rive');
  if (!o || !fileOf(o)) return;
  lib('${RIVE_URL}', 'rive', function (R) {
    R.RuntimeLoader.setWasmUrl('${RIVE_WASM_URL}');
    fetch(fileOf(o)).then(function (r) { return r.arrayBuffer(); }).then(function (buf) {
      var r = new R.Rive({
        canvas: el, buffer: buf, artboard: o.ab, stateMachines: o.sm, animations: o.an, autoplay: o.auto && !reduced,
        layout: new R.Layout({ fit: o.fit, alignment: 'center' }),
        onLoad: function () { r.resizeDrawingSurfaceToCanvas(); }
      });
      if (window.ResizeObserver) new ResizeObserver(function () { r.resizeDrawingSurfaceToCanvas(); }).observe(el);
    }).catch(function () {});
  });
});

var hash = '';
try { hash = decodeURIComponent(location.hash.slice(1)); } catch (e) {}
var target = hash && document.getElementById(hash);
var startPage = target && (target.classList.contains('page') ? target : target.closest('.page'));
show(startPage ? startPage.id : body.dataset.start, false);
if (target && startPage && target !== startPage && target.dataset.id) scrollToSection(target.dataset.id, false, 0);
})();`;
