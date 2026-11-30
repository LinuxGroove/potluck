// Copy buttons: anything with data-copy puts that text on the clipboard,
// with a fallback for pages that aren't a secure context.
function copyText(text) {
  if (navigator.clipboard && window.isSecureContext) {
    return navigator.clipboard.writeText(text).catch(function () { return legacyCopy(text); });
  }
  return legacyCopy(text);
}
function legacyCopy(text) {
  return new Promise(function (ok, no) {
    var t = document.createElement("textarea");
    t.value = text;
    t.setAttribute("readonly", "");
    t.style.cssText = "position:fixed;top:0;left:0;opacity:0";
    document.body.appendChild(t);
    t.focus();
    t.select();
    t.setSelectionRange(0, text.length);
    var done = false;
    try { done = document.execCommand("copy"); } catch (e) {}
    document.body.removeChild(t);
    done ? ok() : no();
  });
}
document.addEventListener("click", function (e) {
  var b = e.target.closest("[data-copy]");
  if (!b) return;
  e.preventDefault();
  copyText(b.getAttribute("data-copy")).then(function () {
    var say = b.querySelector(".sr");
    if (say) say.textContent = "Copied";
    var plain = !b.classList.contains("copybtn");
    var was = b.textContent;
    if (plain) b.textContent = "Copied"; else b.classList.add("done");
    clearTimeout(b._t);
    b._t = setTimeout(function () {
      if (plain) b.textContent = was; else b.classList.remove("done");
      if (say) say.textContent = "";
    }, 1400);
  }, function () {
    b.setAttribute("title", "Select the text and copy it");
  });
});

// The profile page's preview follows the choices as they're made.
document.addEventListener("change", function (e) {
  var form = e.target.closest("form.profile");
  var img = document.getElementById("face-preview");
  if (!form || !img) return;
  var v = function (n) { var r = form.querySelector('input[name="' + n + '"]:checked'); return r ? r.value : ""; };
  var look = "h=" + v("head") + ";e=" + v("eyes") + ";t=" + v("top") + ";c=" + v("top_color");
  img.src = img.src.split("?")[0] + "?look=" + encodeURIComponent(look);
});
