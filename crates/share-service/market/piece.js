// A piece of the look maker, turned in 3D with CSS: every face of every box
// is a canvas of its own pixels, laid out as the game draws it.
(function () {
  var stage = document.getElementById("pieceview");
  var data = document.getElementById("piecedata");
  if (!stage || !data) return;
  var piece;
  try { piece = JSON.parse(data.textContent); } catch (e) { return; }
  var S = 14; // css px to a sixteenth of a block
  var LETTERS = "0123456789abcdefghijklmnopqrstuv";
  var ANCHOR = { hair: 24.98, hat: 24.98, glasses: 24.98, back: 14.96, neck: 20.4, torso: 14.96, arms: 15.52, legs: 4.8, feet: 1.44 }[piece.slot] || 0;
  var palette = piece.palette.map(function (h) { return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16)]; });
  var scene = document.createElement("div");
  scene.className = "pscene";
  stage.appendChild(scene);
  var lo = [1e9, 1e9, 1e9], hi = [-1e9, -1e9, -1e9];

  // each face: its corner at the picture's top left, the way across, the
  // way up the picture, and the light on it
  function faces(min, size) {
    var x = min[0], y = min[1] + ANCHOR, z = min[2], w = size[0], h = size[1], d = size[2];
    return [
      { n: [1, 0, 0], tl: [x + w, y + h, z + d], r: [0, 0, -1], u: [0, 1, 0], W: d, H: h, k: 0.92 },
      { n: [-1, 0, 0], tl: [x, y + h, z], r: [0, 0, 1], u: [0, 1, 0], W: d, H: h, k: 0.92 },
      { n: [0, 0, 1], tl: [x, y + h, z + d], r: [1, 0, 0], u: [0, 1, 0], W: w, H: h, k: 0.92 },
      { n: [0, 0, -1], tl: [x + w, y + h, z], r: [-1, 0, 0], u: [0, 1, 0], W: w, H: h, k: 0.92 },
      { n: [0, 1, 0], tl: [x, y + h, z], r: [1, 0, 0], u: [0, 0, -1], W: w, H: d, k: 1 },
      { n: [0, -1, 0], tl: [x, y, z + d], r: [1, 0, 0], u: [0, 0, 1], W: w, H: d, k: 0.8 }
    ];
  }
  // the world's x east, y up, z south; the screen's x right, y down, z toward us
  function P(v) { return [v[0], -v[1], -v[2]]; }

  function addFace(f, rows) {
    var h = rows.length, w = rows[0].length;
    var c = document.createElement("canvas");
    c.width = w; c.height = h;
    var g = c.getContext("2d"), img = g.createImageData(w, h);
    for (var j = 0; j < h; j++) for (var i = 0; i < w; i++) {
      var n = LETTERS.indexOf(rows[j][i]), o = (j * w + i) * 4;
      if (n < 0 || !palette[n]) continue;
      img.data[o] = palette[n][0] * f.k; img.data[o + 1] = palette[n][1] * f.k; img.data[o + 2] = palette[n][2] * f.k; img.data[o + 3] = 255;
    }
    g.putImageData(img, 0, 0);
    var a = P(f.r), b = P(f.u.map(function (v) { return -v; })), t = P(f.tl);
    var cx = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    c.style.width = f.W * S + "px"; c.style.height = f.H * S + "px";
    c.style.transform = "matrix3d(" + [a[0], a[1], a[2], 0, b[0], b[1], b[2], 0, cx[0], cx[1], cx[2], 0, t[0] * S, t[1] * S, t[2] * S, 1].join(",") + ")";
    c.pn = P(f.n);
    scene.appendChild(c);
  }
  var shown = [];

  piece.boxes.forEach(function (box) {
    for (var q = 0; q < 3; q++) { lo[q] = Math.min(lo[q], box.min[q]); hi[q] = Math.max(hi[q], box.min[q] + box.size[q]); }
    var fs = faces(box.min, box.size);
    box.faces.forEach(function (face, i) { if (face.base && face.base.length) addFace(fs[i], face.base); });
    var hasOver = box.faces.some(function (f) { return f.over && f.over.length; });
    if (hasOver) {
      var om = box.min.map(function (m) { return m - 1; }), os = box.size.map(function (s) { return s + 2; });
      var ofs = faces(om, os);
      box.faces.forEach(function (face, i) { if (face.over && face.over.length) addFace(ofs[i], face.over); });
    }
  });

  var mid = [(lo[0] + hi[0]) / 2, (lo[1] + hi[1]) / 2 + ANCHOR, (lo[2] + hi[2]) / 2];
  var m = P(mid);
  var holder = document.createElement("div");
  holder.className = "pholder";
  holder.style.transform = "translate3d(" + (-m[0] * S) + "px," + (-m[1] * S) + "px," + (-m[2] * S) + "px)";
  while (scene.firstChild) holder.appendChild(scene.firstChild);
  scene.appendChild(holder);

  var yaw = 25, pitch = -15, spin = !matchMedia("(prefers-reduced-motion: reduce)").matches, drag = null;
  function draw() {
    scene.style.transform = "rotateX(" + pitch + "deg) rotateY(" + yaw + "deg)";
    // only the faces turned toward us are drawn
    var ry = yaw * Math.PI / 180, rp = pitch * Math.PI / 180;
    holder.querySelectorAll("canvas").forEach(function (c) {
      var n = c.pn, z1 = -n[0] * Math.sin(ry) + n[2] * Math.cos(ry);
      c.style.display = n[1] * Math.sin(rp) + z1 * Math.cos(rp) > 0 ? "" : "none";
    });
  }
  function turn(to) { yaw = to; spin = false; draw(); }
  draw();
  setInterval(function () { if (spin && !drag) { yaw += 0.6; draw(); } }, 30);
  stage.addEventListener("pointerdown", function (e) { drag = [e.clientX, e.clientY, yaw, pitch]; spin = false; stage.setPointerCapture(e.pointerId); });
  stage.addEventListener("pointermove", function (e) {
    if (!drag) return;
    yaw = drag[2] + (e.clientX - drag[0]) * 0.6;
    pitch = Math.max(-80, Math.min(80, drag[3] - (e.clientY - drag[1]) * 0.6));
    draw();
  });
  stage.addEventListener("pointerup", function () { drag = null; });
  stage.addEventListener("keydown", function (e) {
    if (e.key === "ArrowLeft") turn(yaw - 15); else if (e.key === "ArrowRight") turn(yaw + 15);
    else if (e.key === "ArrowUp") { pitch = Math.min(80, pitch + 10); spin = false; draw(); }
    else if (e.key === "ArrowDown") { pitch = Math.max(-80, pitch - 10); spin = false; draw(); }
    else return;
    e.preventDefault();
  });
  [["pv-front", 0], ["pv-side", 90], ["pv-back", 180]].forEach(function (b) {
    var el = document.getElementById(b[0]);
    if (el) el.addEventListener("click", function () { pitch = -10; turn(b[1]); });
  });
})();
