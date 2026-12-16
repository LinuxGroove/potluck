// rec.js : records the public Potluck market in a real Chrome, as slow smooth clips (no sign-in, nothing private)
const { chromium } = require('playwright-core');
const fs = require('fs');
const out = process.env.HOME + '/potluck-trailer/clips';
const base = 'https://market.potluck.linuxgroove.com';
const wait = (p, ms) => p.waitForTimeout(ms);
async function glide(p, total, steps = 90, ms = 33) { for (let i = 0; i < steps; i++) { await p.mouse.wheel(0, total / steps); await wait(p, ms); } }
async function clip(name, fn) {
  const b = await chromium.launch({ executablePath: '/usr/bin/google-chrome', args: ['--no-sandbox', '--hide-scrollbars'] });
  const ctx = await b.newContext({ viewport: { width: 1920, height: 1080 }, recordVideo: { dir: out + '/_web', size: { width: 1920, height: 1080 } } });
  const p = await ctx.newPage();
  await p.goto(base + '/', { waitUntil: 'networkidle' });
  await wait(p, 800);
  await fn(p);
  const v = p.video();
  await ctx.close(); await b.close();
  const src = await v.path();
  fs.renameSync(src, out + '/_web/' + name + '.webm');
  console.log(name);
}
(async () => {
  fs.mkdirSync(out + '/_web', { recursive: true });
  await clip('26-web-market-browse', async p => {
    await wait(p, 1500); await glide(p, 700);
    for (const k of ['creatures', 'worlds', 'mods', 'Everything']) { await p.getByRole('link', { name: k, exact: true }).first().click().catch(() => {}); await wait(p, 1600); await glide(p, 300, 40); }
    await p.getByRole('link', { name: 'Most remixed' }).first().click().catch(() => {}); await wait(p, 1800);
    await p.getByRole('link', { name: 'New' }).first().click().catch(() => {}); await wait(p, 1800);
  });
  await clip('27-web-creation-code-and-remix', async p => {
    await p.goto(base + '/c/GENNT86M', { waitUntil: 'networkidle' }); await wait(p, 1800);
    await glide(p, 900, 120); await wait(p, 600);
    await p.evaluate(() => window.scrollTo({ top: 0, behavior: 'smooth' })); await wait(p, 1200);
    for (const t of ['Versions', 'Remixes', 'Suggested changes', 'Code']) { await p.getByText(t, { exact: false }).first().click().catch(() => {}); await wait(p, 1800); }
    for (const f of ['test.luau', 'potluck.toml', 'main.luau']) { await p.getByText(f, { exact: true }).first().click().catch(() => {}); await wait(p, 1500); }
  });
  await clip('28-web-world-page', async p => {
    await p.goto(base + '/c/4FJCG7YW', { waitUntil: 'networkidle' }); await wait(p, 1800);
    await glide(p, 1400, 140); await wait(p, 800);
  });
  await clip('29-web-pieces-boards-servers', async p => {
    for (const u of ['/pieces', '/boards', '/jams', '/servers']) { await p.goto(base + u, { waitUntil: 'networkidle' }); await wait(p, 2200); await glide(p, 300, 30); }
  });
})();
