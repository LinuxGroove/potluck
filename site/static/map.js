// The public world map (docs/public-maps-plan.md): a world from above, cut
// into tiles, with pan and zoom on a plain canvas and nothing else to load.
// The page gives it `<div data-map="/api/public/map/WORLD">`.
// Mouse drag or touch pans, wheel or pinch zooms, the arrow keys and + and -
// work too, and so does a game pad (left stick pans, the triggers zoom).
(function () {
  'use strict';
  var box = document.querySelector('[data-map]');
  if (!box) return;
  var base = box.getAttribute('data-map');
  var cv = document.createElement('canvas');
  cv.tabIndex = 0;
  cv.setAttribute('aria-label', 'World map');
  cv.style.cssText = 'width:100%;height:100%;display:block;background:#2a4a7a;touch-action:none;outline:none';
  box.appendChild(cv);
  var read = document.createElement('div');
  read.className = 'map-read';
  box.appendChild(read);
  var ctx = cv.getContext('2d');
  var info = null, view = { x: 192, z: 192, s: 1 }, tiles = {}, dirty = true;
  var MIN = 1 / 16, MAX = 8;

  var size = function () {
    var r = box.getBoundingClientRect(), d = window.devicePixelRatio || 1;
    cv.width = Math.max(1, Math.round(r.width * d));
    cv.height = Math.max(1, Math.round(r.height * d));
    dirty = true;
  };
  var scale = function () { return view.s * (window.devicePixelRatio || 1); };
  var tile = function (z, x, y) {
    var k = z + '/' + x + '/' + y;
    if (k in tiles) return tiles[k];
    var img = new Image();
    tiles[k] = { img: img, ok: false };
    img.onload = function () { tiles[k].ok = true; dirty = true; };
    img.onerror = function () { tiles[k].none = true; };
    img.src = base + '/' + k + '.png?v=' + info.rev;
    return tiles[k];
  };
  var draw = function () {
    dirty = false;
    ctx.fillStyle = '#2a4a7a';
    ctx.fillRect(0, 0, cv.width, cv.height);
    if (!info) return;
    var s = scale(), z = Math.max(0, Math.min(info.max_zoom, Math.floor(-Math.log2(s) + 1e-6)));
    var span = info.tile * Math.pow(2, z), ts = span * s;
    var w = cv.width / s, h = cv.height / s;
    var x0 = Math.floor((view.x - w / 2) / span), x1 = Math.floor((view.x + w / 2) / span);
    var y0 = Math.floor((view.z - h / 2) / span), y1 = Math.floor((view.z + h / 2) / span);
    ctx.imageSmoothingEnabled = s < 1;
    for (var ty = y0; ty <= y1; ty++) {
      for (var tx = x0; tx <= x1; tx++) {
        if (tx < 0 || ty < 0 || tx * span >= info.bounds[2] + span || ty * span >= info.bounds[3] + span) continue;
        var t = tile(z, tx, ty);
        if (!t.ok) continue;
        var px = Math.round((tx * span - view.x) * s + cv.width / 2), py = Math.round((ty * span - view.z) * s + cv.height / 2);
        ctx.drawImage(t.img, px, py, Math.ceil(ts) + 1, Math.ceil(ts) + 1);
      }
    }
    // a scale bar in blocks
    var bar = 100, px = bar * s;
    while (px < 80 * (window.devicePixelRatio || 1) && bar < 10000) { bar *= 2; px = bar * s; }
    ctx.fillStyle = '#fff';
    var bx = 16, by = cv.height - 16;
    ctx.fillRect(bx, by, px, 3);
    ctx.font = (12 * (window.devicePixelRatio || 1)) + 'px sans-serif';
    ctx.fillText(bar + ' blocks', bx, by - 6);
  };
  var clamp = function () {
    if (!info) return;
    view.s = Math.max(MIN, Math.min(MAX, view.s));
    view.x = Math.max(-256, Math.min(info.bounds[2] + 256, view.x));
    view.z = Math.max(-256, Math.min(info.bounds[3] + 256, view.z));
    dirty = true;
  };
  var zoomAt = function (f, cx, cy) {
    var s0 = scale(), wx = view.x + (cx - cv.width / 2) / s0, wz = view.z + (cy - cv.height / 2) / s0;
    view.s *= f; clamp();
    var s1 = scale();
    view.x = wx - (cx - cv.width / 2) / s1; view.z = wz - (cy - cv.height / 2) / s1; clamp();
  };
  var at = function (e) {
    var r = cv.getBoundingClientRect(), d = window.devicePixelRatio || 1;
    return { x: (e.clientX - r.left) * d, y: (e.clientY - r.top) * d };
  };
  var pointers = {}, last = 0;
  cv.addEventListener('pointerdown', function (e) {
    cv.setPointerCapture(e.pointerId); cv.focus();
    pointers[e.pointerId] = at(e);
    last = 0;
  });
  cv.addEventListener('pointermove', function (e) {
    var p = at(e), s = scale(), ids = Object.keys(pointers);
    if (info) read.textContent = 'x ' + Math.round(view.x + (p.x - cv.width / 2) / s) + '  z ' + Math.round(view.z + (p.y - cv.height / 2) / s);
    if (!(e.pointerId in pointers)) return;
    if (ids.length === 1) {
      view.x -= (p.x - pointers[e.pointerId].x) / s;
      view.z -= (p.y - pointers[e.pointerId].y) / s;
      clamp();
    } else if (ids.length === 2) {
      var o = ids.filter(function (i) { return +i !== e.pointerId; })[0];
      var a = pointers[o], b0 = pointers[e.pointerId];
      var d0 = Math.hypot(a.x - b0.x, a.y - b0.y), d1 = Math.hypot(a.x - p.x, a.y - p.y);
      if (d0 > 0 && d1 > 0) zoomAt(d1 / d0, (a.x + p.x) / 2, (a.y + p.y) / 2);
    }
    pointers[e.pointerId] = p;
  });
  var up = function (e) { delete pointers[e.pointerId]; };
  cv.addEventListener('pointerup', up);
  cv.addEventListener('pointercancel', up);
  cv.addEventListener('wheel', function (e) {
    e.preventDefault();
    var p = at(e);
    zoomAt(e.deltaY < 0 ? 1.25 : 0.8, p.x, p.y);
  }, { passive: false });
  cv.addEventListener('keydown', function (e) {
    var step = 80 / view.s, k = e.key;
    if (k === 'ArrowLeft') view.x -= step; else if (k === 'ArrowRight') view.x += step;
    else if (k === 'ArrowUp') view.z -= step; else if (k === 'ArrowDown') view.z += step;
    else if (k === '+' || k === '=') zoomAt(1.25, cv.width / 2, cv.height / 2);
    else if (k === '-') zoomAt(0.8, cv.width / 2, cv.height / 2);
    else return;
    e.preventDefault(); clamp();
  });
  var pad = function () {
    var gp = (navigator.getGamepads && navigator.getGamepads()) || [];
    for (var i = 0; i < gp.length; i++) {
      var g = gp[i];
      if (!g) continue;
      var ax = g.axes[0] || 0, ay = g.axes[1] || 0;
      if (Math.abs(ax) > 0.2 || Math.abs(ay) > 0.2) { view.x += ax * 6 / view.s; view.z += ay * 6 / view.s; clamp(); }
      var zin = g.buttons[7] && g.buttons[7].value > 0.3, zout = g.buttons[6] && g.buttons[6].value > 0.3;
      if (zin) zoomAt(1.03, cv.width / 2, cv.height / 2);
      if (zout) zoomAt(0.97, cv.width / 2, cv.height / 2);
    }
  };
  var frame = function () {
    pad();
    if (dirty) draw();
    requestAnimationFrame(frame);
  };
  window.addEventListener('resize', size);
  size();
  fetch(base).then(function (r) { return r.ok ? r.json() : null; }).then(function (d) {
    if (!d) { read.textContent = 'There is no map for this world yet.'; return; }
    info = d;
    var b = d.bounds;
    view.x = (b[0] + b[2]) / 2; view.z = (b[1] + b[3]) / 2;
    var fit = Math.min(cv.width / Math.max(1, b[2] - b[0]), cv.height / Math.max(1, b[3] - b[1])) / (window.devicePixelRatio || 1);
    view.s = Math.max(MIN, Math.min(MAX, fit * 0.9));
    dirty = true;
  }).catch(function () { read.textContent = 'The map is not available right now.'; });
  frame();
})();
