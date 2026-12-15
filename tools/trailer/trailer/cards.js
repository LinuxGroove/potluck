const { chromium } = require('/home/ken/potluck-trailer/web/node_modules/playwright-core');
const V = process.env.VERT === '1'; const W = V ? 1080 : 1920, HH = V ? 1920 : 1080; const PFX = V ? 'v-' : '';
const S = 'file:///home/ken/potluck-trailer/src/site/static';
const css = `
@font-face{font-family:Bungee;src:url(${S}/fonts/Bungee-Regular.woff2)}
@font-face{font-family:Barlow;font-weight:600;src:url(${S}/fonts/Barlow-SemiBold.woff2)}
html,body{margin:0;width:${W}px;height:${HH}px;overflow:hidden}
.rainbow{height:14px;background:linear-gradient(90deg,#ff4545 0 16.66%,#ff52b6 0 33.33%,#ff9a2a 0 50%,#ffd43b 0 66.66%,#82dd40 0 83.33%,#34c9ff 0)}
.bg{background:radial-gradient(ellipse at 50% 35%,#3a2670 0,#1b1538 55%,#140f2b 100%)}
.center{position:absolute;inset:0;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:34px}
.tag{font-family:Bungee;color:#f7f1ff;text-align:center;padding:0 60px;font-size:${V?46:54}px;letter-spacing:.04em;text-shadow:0 4px 0 #140f2b}
.sub{font-family:Barlow;font-weight:600;color:#ffc04d;font-size:40px;letter-spacing:.06em}
.cap{position:absolute;left:0;right:0;bottom:${V?300:110}px;text-align:center;font-family:Bungee;font-size:${V?58:78}px;padding:0 50px;color:#fff;letter-spacing:.03em;text-shadow:0 5px 0 #140f2b,0 0 28px rgba(20,15,43,.9),0 0 8px #140f2b}
.cap b{color:#ffc04d;font-weight:400}
`;
const page = (body, bg) => `<html><head><style>${css}</style></head><body class="${bg||''}">${body}</body></html>`;
(async()=>{
 const b = await chromium.launch({executablePath:'/usr/bin/google-chrome',args:['--no-sandbox','--allow-file-access-from-files']});
 const p = await b.newPage({viewport:{width:W,height:HH}});
 const fs=require('fs'); async function shot(name, html, opaque){ fs.writeFileSync(__dirname+'/'+PFX+name+'.html', html); await p.goto('file://'+__dirname+'/'+PFX+name+'.html'); await p.evaluate(()=>document.fonts.ready); await p.waitForTimeout(800); await p.screenshot({path:PFX+name+'.png', omitBackground:!opaque}); }
 await shot('title', page(`<div class="rainbow"></div><div class="center"><img src="${S}/logo-800.webp" style="width:${V?940:1100}px"><div class="tag">MAKE IT. SHARE IT. PLAY IT TOGETHER.</div></div><div class="rainbow" style="position:absolute;bottom:0;left:0;right:0"></div>`,'bg'), true);
 await shot('end', page(`<div class="rainbow"></div><div class="center"><img src="${S}/logo-800.webp" style="width:${V?820:900}px"><div class="tag" style="font-size:64px">PLAY POTLUCK</div><div class="sub">POTLUCK.LINUXGROOVE.COM</div></div><div class="rainbow" style="position:absolute;bottom:0;left:0;right:0"></div>`,'bg'), true);
 const caps = {fly:'<b>WINGS</b> OVER THE ISLAND', craft:'<b>CRAFT</b> IT ON THE GRID', style:'YOUR <b>STYLE</b>, YOUR WAY', explore:'EXPLORE AN <b>ENDLESS</b> WORLD', build:'<b>BUILD</b> ANYTHING', power:'POWER IT <b>UP</b>', deep:'DIG DEEP. FACE THE <b>KEEPERS</b>.', warden:'THE HOLLOW <b>WARDEN</b>', sovereign:'THE GLOAM <b>SOVEREIGN</b>', bellwright:'THE <b>BELLWRIGHT</b>', make:'<b>MAKE</b> YOUR OWN', code:'EVERY CREATURE IS <b>CODE</b> YOU CAN READ', share:'<b>SHARE</b> WITH FRIENDS', together:'PLAY <b>TOGETHER</b>', market:'FIND AND <b>REMIX</b> ANYTHING'};
 for (const [k,v] of Object.entries(caps)) await shot('cap-'+k, page('<div class="cap">'+v+'</div>'), false);
 await b.close();
})();
