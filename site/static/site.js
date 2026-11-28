// Potluck's website: the field guide's filters, and Tweak on the front page
// (a creature drawn from its creation's own body, with its knobs).
(function () {
  "use strict";

  // ---------- filters over a grid of cards ----------
  document.querySelectorAll("[data-filter]").forEach(function (bar) {
    var grid = document.getElementById(bar.getAttribute("data-filter"));
    if (!grid) return;
    var cards = Array.prototype.slice.call(grid.children);
    var input = bar.querySelector("input");
    var buttons = Array.prototype.slice.call(bar.querySelectorAll("button[data-tag]"));
    var found = bar.querySelector(".found");
    var tag = "";
    function apply() {
      var words = (input && input.value || "").toLowerCase().trim().split(/\s+/).filter(Boolean);
      var shown = 0;
      cards.forEach(function (c) {
        var text = (c.getAttribute("data-search") || c.textContent).toLowerCase();
        var tags = " " + (c.getAttribute("data-tags") || "") + " ";
        var ok = words.every(function (w) { return text.indexOf(w) >= 0; }) && (!tag || tags.indexOf(" " + tag + " ") >= 0);
        c.hidden = !ok;
        if (ok) shown++;
      });
      if (found) found.textContent = shown + " of " + cards.length;
    }
    if (input) input.addEventListener("input", apply);
    buttons.forEach(function (b) {
      b.addEventListener("click", function () {
        var on = b.getAttribute("aria-pressed") !== "true";
        buttons.forEach(function (o) { o.setAttribute("aria-pressed", "false"); });
        b.setAttribute("aria-pressed", on ? "true" : "false");
        tag = on ? b.getAttribute("data-tag") : "";
        apply();
      });
    });
    apply();
    // a link to one card shows it, whatever the filter says
    function reveal() {
      var id = decodeURIComponent(location.hash.slice(1));
      var el = id && document.getElementById(id);
      if (el && el.hidden) {
        if (input) input.value = "";
        tag = "";
        buttons.forEach(function (o) { o.setAttribute("aria-pressed", "false"); });
        apply();
        el.scrollIntoView();
      }
    }
    window.addEventListener("hashchange", reveal);
    reveal();
  });

  // ---------- a creature, drawn from its boxes ----------
  function hex(c) {
    var h = c.replace("#", "");
    return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16)];
  }
  function rotY(v, a) {
    var c = Math.cos(a), s = Math.sin(a);
    return [c * v[0] + s * v[2], v[1], -s * v[0] + c * v[2]];
  }
  function rotX(v, a) {
    var c = Math.cos(a), s = Math.sin(a);
    return [v[0], c * v[1] - s * v[2], s * v[1] + c * v[2]];
  }
  var FACES = [
    [[1, 0, 0], [[1, -1, -1], [1, 1, -1], [1, 1, 1], [1, -1, 1]]],
    [[-1, 0, 0], [[-1, -1, 1], [-1, 1, 1], [-1, 1, -1], [-1, -1, -1]]],
    [[0, 1, 0], [[-1, 1, -1], [-1, 1, 1], [1, 1, 1], [1, 1, -1]]],
    [[0, -1, 0], [[-1, -1, 1], [-1, -1, -1], [1, -1, -1], [1, -1, 1]]],
    [[0, 0, 1], [[-1, -1, 1], [1, -1, 1], [1, 1, 1], [-1, 1, 1]]],
    [[0, 0, -1], [[1, -1, -1], [-1, -1, -1], [-1, 1, -1], [1, 1, -1]]],
  ];
  var LIGHT = (function () { var l = [-0.35, 0.85, 0.4], n = Math.hypot(l[0], l[1], l[2]); return [l[0] / n, l[1] / n, l[2] / n]; })();

  function Creature(canvas, parts) {
    this.canvas = canvas;
    this.parts = parts;
    this.yaw = -0.62;
    this.pitch = 0.42;
    this.speed = 2.2;
    this.hop = 0;
    this.hopV = 0;
    this.colors = {};
    var self = this;
    var drag = null;
    canvas.addEventListener("pointerdown", function (e) { drag = { x: e.clientX, yaw: self.yaw }; canvas.setPointerCapture(e.pointerId); canvas.style.cursor = "grabbing"; });
    canvas.addEventListener("pointermove", function (e) { if (drag) self.yaw = drag.yaw + (e.clientX - drag.x) * 0.012; });
    canvas.addEventListener("pointerup", function () { drag = null; canvas.style.cursor = ""; });
    canvas.addEventListener("keydown", function (e) {
      if (e.key === "ArrowLeft") { self.yaw -= 0.2; e.preventDefault(); }
      if (e.key === "ArrowRight") { self.yaw += 0.2; e.preventDefault(); }
    });
  }
  Creature.prototype.buck = function (force) {
    if (this.hop <= 0.001) this.hopV = 1.2 + force * 0.32;
  };
  Creature.prototype.draw = function (t, still) {
    var cv = this.canvas, dpr = Math.min(window.devicePixelRatio || 1, 2);
    var w = cv.clientWidth, h = cv.clientHeight;
    if (!w || !h) return;
    if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(h * dpr)) { cv.width = Math.round(w * dpr); cv.height = Math.round(h * dpr); }
    var ctx = cv.getContext("2d");
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);
    var self = this, faces = [];
    var swing = still ? 0 : Math.sin(t * this.speed * 2.2) * Math.min(0.55, 0.12 + this.speed * 0.09);
    var bob = still ? 0 : Math.abs(Math.sin(t * this.speed * 2.2)) * 0.03;
    // a hop eases toward its top, so a big buck still stays in the picture
    var lift = 1.3 * (1 - Math.exp(-this.hop / 1.3));
    var legIndex = 0;
    var scale = Math.min(w, h) / 4.1;
    function project(v) {
      v = rotX(rotY(v, self.yaw + Math.PI), self.pitch);
      return [w / 2 + v[0] * scale, h * 0.68 - v[1] * scale, v[2]];
    }
    // the shadow under it, smaller as it leaves the ground
    var s = 1 / (1 + lift * 0.6);
    ctx.save();
    ctx.translate(w / 2, h * 0.68);
    ctx.scale(1, Math.sin(this.pitch) * 0.95);
    ctx.beginPath();
    ctx.arc(0, 0, scale * 1.05 * s, 0, Math.PI * 2);
    ctx.fillStyle = "rgba(0,0,0," + (0.28 * s).toFixed(3) + ")";
    ctx.fill();
    ctx.restore();
    this.parts.forEach(function (p, i) {
      var c = p.at.slice(), half = [p.size[0] / 2, p.size[1] / 2, p.size[2] / 2];
      var col = hex(self.colors[p.name] || p.color);
      var angle = 0;
      if (p.leg) { angle = (legIndex % 2 === 0 ? 1 : -1) * swing; legIndex++; }
      var pivot = [c[0], c[1] + half[1], c[2]];
      for (var f = 0; f < FACES.length; f++) {
        var n = FACES[f][0];
        var pts = FACES[f][1].map(function (k) {
          var v = [k[0] * half[0], k[1] * half[1], k[2] * half[2]];
          var at = [c[0] + v[0], c[1] + v[1], c[2] + v[2]];
          if (angle) {
            // swing a leg about its top
            var rel = [at[0] - pivot[0], at[1] - pivot[1], at[2] - pivot[2]];
            rel = rotX(rel, angle);
            at = [pivot[0] + rel[0], pivot[1] + rel[1], pivot[2] + rel[2]];
          }
          if (p.head) at[1] += bob;
          at[1] += lift;
          return project(at);
        });
        var nn = rotX(rotY(angle ? rotX(n, angle) : n, self.yaw + Math.PI), self.pitch);
        if (nn[2] <= 0.0001) continue;
        var depth = (pts[0][2] + pts[1][2] + pts[2][2] + pts[3][2]) / 4;
        var lit = p.glow ? 1.08 : 0.5 + 0.55 * Math.max(0, nn[0] * LIGHT[0] + nn[1] * LIGHT[1] + nn[2] * LIGHT[2]);
        faces.push({ pts: pts, depth: depth, color: "rgb(" + col.map(function (x) { return Math.min(255, Math.round(x * lit)); }).join(",") + ")", index: i });
      }
    });
    faces.sort(function (a, b) { return a.depth - b.depth; });
    faces.forEach(function (f) {
      ctx.beginPath();
      ctx.moveTo(f.pts[0][0], f.pts[0][1]);
      for (var k = 1; k < 4; k++) ctx.lineTo(f.pts[k][0], f.pts[k][1]);
      ctx.closePath();
      ctx.fillStyle = f.color;
      ctx.strokeStyle = f.color;
      ctx.lineWidth = 0.75;
      ctx.fill();
      ctx.stroke();
    });
  };

  var tweak = document.querySelector("[data-tweak]");
  if (tweak) {
    var data = JSON.parse(document.getElementById(tweak.getAttribute("data-tweak")).textContent);
    var canvas = tweak.querySelector("canvas");
    var creature = new Creature(canvas, data.parts);
    var reduce = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    var code = tweak.querySelector("[data-knob-code]");
    function show(key, text) {
      var out = tweak.querySelector('output[for="' + key + '"]');
      if (out) out.textContent = text;
      if (code) {
        var span = code.querySelector('[data-value="' + key + '"]');
        if (span) span.textContent = text;
      }
    }
    tweak.querySelectorAll("input[type=range]").forEach(function (r) {
      function upd() {
        var v = parseFloat(r.value);
        if (r.id === "knob-speed") creature.speed = v;
        show(r.id, String(v));
      }
      r.addEventListener("input", upd);
      upd();
    });
    function paint(color) {
      data.paint.forEach(function (name) { creature.colors[name] = color; });
      tweak.querySelectorAll(".swatches button").forEach(function (b) { b.setAttribute("aria-pressed", b.getAttribute("data-color") === color ? "true" : "false"); });
      var picker = tweak.querySelector("#knob-shell");
      if (picker && picker.value !== color) picker.value = color;
      show("knob-shell", '"' + color + '"');
      if (reduce) creature.draw(0, true);
    }
    tweak.querySelectorAll(".swatches button").forEach(function (b) {
      b.style.background = b.getAttribute("data-color");
      b.addEventListener("click", function () { paint(b.getAttribute("data-color")); });
    });
    var picker = tweak.querySelector("#knob-shell");
    if (picker) picker.addEventListener("input", function () { paint(picker.value); });
    var buck = tweak.querySelector("[data-buck]");
    if (buck) buck.addEventListener("click", function () { creature.buck(parseFloat(document.getElementById("knob-buck").value)); });
    var last = performance.now();
    function frame(now) {
      var dt = Math.min(0.05, (now - last) / 1000);
      last = now;
      if (creature.hop > 0 || creature.hopV > 0) {
        creature.hopV -= 9.8 * dt;
        creature.hop = Math.max(0, creature.hop + creature.hopV * dt);
        if (creature.hop === 0) creature.hopV = 0;
      }
      creature.draw(now / 1000, reduce);
      requestAnimationFrame(frame);
    }
    creature.draw(0, true);
    requestAnimationFrame(frame);
  }
})();
