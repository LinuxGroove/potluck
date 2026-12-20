// The mini games page's schedule: what's open and what opens next, read from
// the market when the page loads. Nothing else on the page needs it.
(function () {
  'use strict';
  var box = document.querySelector('[data-schedule]');
  if (!box) return;
  var when = function (t) {
    return new Date(t * 1000).toLocaleString(undefined, { weekday: 'short', month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' });
  };
  var fill = function (ul, rows) {
    ul.textContent = '';
    if (!rows.length) { var e = document.createElement('li'); e.className = 'muted'; e.textContent = 'Nothing planned yet.'; ul.appendChild(e); return; }
    rows.forEach(function (r) {
      var li = document.createElement('li');
      var b = document.createElement('b'); b.textContent = r.name; li.appendChild(b);
      if (r.note) { var n = document.createElement('span'); n.className = 'muted'; n.textContent = ' ' + r.note; li.appendChild(n); }
      ul.appendChild(li);
    });
  };
  fetch(box.getAttribute('data-schedule')).then(function (r) { return r.ok ? r.json() : null; }).then(function (d) {
    if (!d) return;
    fill(box.querySelector('.sched-live'), d.live.map(function (g) { return { name: g.name, note: g.until ? 'until ' + when(g.until) : '' }; }));
    fill(box.querySelector('.sched-next'), d.upcoming.map(function (u) {
      return { name: u.mystery ? '???' : u.name, note: 'opens ' + when(u.starts) + (u.mystery && u.hint ? ' · ' + u.hint : '') + (!u.mystery && u.title ? ' · ' + u.title : '') };
    }));
  }).catch(function () {});
})();
