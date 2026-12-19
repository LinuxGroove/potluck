// The market's pages: search over what was copied, the copy buttons, and the
// two things that ask the live market (servers, and what was taken down).
// Nothing here is needed to read a page: if the market is down they do nothing.
(function () {
  'use strict';
  var root = document.querySelector('[data-market]');
  var live = root ? root.getAttribute('data-market') : '';

  // Copy the code
  document.addEventListener('click', function (e) {
    var b = e.target.closest('[data-copy]');
    if (!b) return;
    var text = b.getAttribute('data-copy');
    var done = function () { var was = b.textContent; b.textContent = 'Copied'; setTimeout(function () { b.textContent = was; }, 1500); };
    if (navigator.clipboard) navigator.clipboard.writeText(text).then(done, function () {});
  });

  // Search: a small file for each first two letters of a name or maker
  var form = document.querySelector('.market-search');
  if (form) {
    var input = form.querySelector('input');
    var found = form.querySelector('.market-found');
    var shards = {};
    var words = function (t) { return t.toLowerCase().split(/[^a-z0-9]+/).filter(Boolean); };
    var shard = function (key) {
      if (!shards[key]) {
        shards[key] = fetch(form.getAttribute('data-shards') + key + '.json').then(function (r) { return r.ok ? r.json() : []; }, function () { return []; });
      }
      return shards[key];
    };
    var timer;
    var search = function () {
      var w = words(input.value);
      if (!w.length || w[0].length < 2) { found.textContent = ''; return; }
      shard(w[0].slice(0, 2)).then(function (rows) {
        var hits = rows.filter(function (r) {
          var hay = (r[1] + ' ' + r[3]).toLowerCase();
          return w.every(function (x) { return hay.indexOf(x) >= 0; });
        }).slice(0, 24);
        found.textContent = '';
        if (!hits.length) { found.textContent = 'Nothing by that name here. The full market may have it.'; return; }
        var ul = document.createElement('ul');
        ul.className = 'rows';
        hits.forEach(function (r) {
          var li = document.createElement('li');
          var a = document.createElement('a');
          a.href = form.getAttribute('data-pages') + r[0] + '.html';
          a.textContent = r[1];
          var by = document.createElement('span');
          by.className = 'muted';
          by.textContent = ' by ' + r[3];
          li.appendChild(a);
          li.appendChild(by);
          ul.appendChild(li);
        });
        found.appendChild(ul);
      });
    };
    input.addEventListener('input', function () { clearTimeout(timer); timer = setTimeout(search, 150); });
    form.addEventListener('submit', function (e) { e.preventDefault(); search(); });
  }

  if (!live) return;

  // Hide what was taken down since this page was built
  fetch(live + '/api/public/removed').then(function (r) { return r.ok ? r.json() : null; }).then(function (d) {
    if (!d || !d.removed || !d.removed.length) return;
    var gone = {};
    d.removed.forEach(function (c) { gone[c] = true; });
    document.querySelectorAll('.mcard[data-code]').forEach(function (a) { if (gone[a.getAttribute('data-code')]) a.hidden = true; });
    var head = document.querySelector('.market-head[data-code]');
    if (head && gone[head.getAttribute('data-code')]) {
      var wrap = document.querySelector('.market .wrap');
      wrap.innerHTML = '<div class="note"><p><b>This creation was taken down.</b> It is no longer on the market.</p></div>';
    }
  }).catch(function () {});

  // Servers and who is playing, while the page is open
  var servers = document.querySelector('[data-servers]');
  if (servers) {
    var refresh = function () {
      fetch(live + '/api/public/servers').then(function (r) { return r.ok ? r.json() : null; }).then(function (d) {
        if (!d) return;
        (d.official || []).forEach(function (w) {
          var li = servers.querySelector('li[data-id="' + w.id + '"] .live');
          if (li) li.textContent = (w.players || 0) + ' playing, ' + (w.state || '');
        });
      }).catch(function () {});
    };
    refresh();
    setInterval(refresh, 60000);
  }
})();
