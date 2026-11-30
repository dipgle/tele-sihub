// K7.4–K7.5 — nghiệm thu màn «Dự án» bằng TRÌNH DUYỆT THẬT (Chromium + WebKit) trên `huba ui` THẬT, cây thư mục THẬT.
//
// Chạy:  cd ui-test && node e2e-du-an.mjs [đường tới huba]      Mã: 0 đạt · 1 hỏng · 2 KHÔNG ĐO ĐƯỢC
//
// Phân loại (CLAUDE.md §12): D1–D9 bấm menu/ô tìm/liên kết thật trên dữ liệu thật. Danh sách dự án so với bộ đếm ĐỘC LẬP viết
// lại ở đây (đọc `workspace_root` + `project_roots` từ huba.config.json rồi tự quét thư mục). Số phiên mỗi dự án so với đúng bản
// `/api/sessions` mà màn đã nhận, ghép lại ở đây theo BẬC ĐẦU của `folder` (cách tính khác hàm ghép của màn).
// 🔴 Đo 30/11: bản đầu của bài này ghép theo `cwd` — CÙNG giả định sai với màn — nên cả hai cùng ra «0 phiên ở mọi dự án» và
// khớp nhau (mọi phiên huba mở đều có cwd = gốc workspace). Vì thế có ca D4b: còn phiên mang tên dự án trong `folder` thì tổng
// số phiên gắn được KHÔNG được là 0.
// G1–G4 là ĐỐI CHỨNG GIẢ qua `page.route` (ranh giới tên · ngăn không đọc được · phiên chưa đọc) — không phải nghiệm thu dữ liệu.
// CHỈ ĐỌC.
import { chromium, webkit } from 'playwright-core';
import { spawn } from 'node:child_process';
import { mkdirSync, readFileSync, readdirSync, existsSync, statSync, realpathSync } from 'node:fs';
import { homedir } from 'node:os';
import { resolve, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const AQUI = dirname(fileURLToPath(import.meta.url));
const HUBA = resolve(process.argv[2] || resolve(AQUI, '../rust/target/debug/huba'));
const UI = resolve(AQUI, '../ui');
const SHOTS = resolve(AQUI, '../.tmp/ui-shots');
const CFG = process.env.HUB_CONFIG || `${homedir()}/huba/huba.config.json`;
mkdirSync(SHOTS, { recursive: true });

let sai = 0, khongDo = 0, soCa = 0;
function ca(ten, ok, ct = '') { soCa++; if (!ok) sai++; console.log(`${ok ? 'ĐẠT ' : 'HỎNG'} ${ten}${ct ? ' — ' + ct : ''}`); }
function kdd(ten, ct) { khongDo++; console.log(`KHÔNG ĐO ĐƯỢC ${ten} — ${ct}`); }

let cauHinh;
try { cauHinh = JSON.parse(readFileSync(CFG, 'utf8')); } catch (e) {
  console.log('KHÔNG ĐO ĐƯỢC: không đọc được cấu hình ' + CFG + ' — ' + e.message);
  process.exit(2);
}
if (!cauHinh.workspace_root) { console.log('KHÔNG ĐO ĐƯỢC: cấu hình không khai workspace_root (huba tự dò) — bộ đếm độc lập không có gốc để quét'); process.exit(2); }
const GOC = cauHinh.workspace_root.replace(/^~(?=\/)/, homedir());
const NGAN = cauHinh.project_roots || ['', 'AI'];

// ── bộ đếm ĐỘC LẬP: thư mục con trực tiếp của từng ngăn, không bắt đầu bằng dấu chấm, có một dấu hiệu dự án ──
const laThuMuc = (p) => { try { return statSync(p).isDirectory(); } catch { return false; } };
function quetDocLap() {
  const out = new Map();
  for (const n of NGAN) {
    const ngan = n.trim().replace(/^\/+|\/+$/g, '');
    const base = ngan ? join(GOC, ngan) : GOC;
    let ds;
    try { ds = readdirSync(base); } catch { continue; }
    for (const ten of ds) {
      if (ten.startsWith('.') || out.has(ten)) continue;
      const d = join(base, ten);
      if (!laThuMuc(d)) continue;
      if (['CLAUDE.md', '.git', 'Cargo.toml', 'package.json'].some((m) => existsSync(join(d, m))) || existsSync(join(d, 'logs', 'devlog.sqlite'))) {
        let that = d;
        try { that = realpathSync(d); } catch { /* giữ đường khai */ }
        out.set(ten, { dir: d, that, ngan, luat: existsSync(join(d, 'CLAUDE.md')) && statSync(join(d, 'CLAUDE.md')).isFile() });
      }
    }
  }
  return out;
}
/** Tên dự án mà một `folder` chỉ tới: bậc đầu, hoặc bậc thứ hai khi bậc đầu là một NGĂN đã khai (vd `AI/x/…` ⟹ `x`). */
const NGAN_TEN = new Set(NGAN.map((n) => n.trim().replace(/^\/+|\/+$/g, '')).filter(Boolean));
function tenTuFolder(folder, dl) {
  const b = String(folder || '').split('/').filter(Boolean);
  if (!b.length) return null;
  if (NGAN_TEN.has(b[0]) && b[1] && dl.has(b[1]) && dl.get(b[1]).ngan === b[0]) return b[1];
  return dl.has(b[0]) ? b[0] : null;
}
/** Ghép phiên ↔ dự án độc lập với màn: theo bậc đầu của `folder`. */
function demPhien(sessions, dl) {
  const dem = {}; let ngoai = 0;
  for (const s of sessions) { const t = tenTuFolder(s.folder, dl); if (t) dem[t] = (dem[t] || 0) + 1; else ngoai++; }
  return { dem, ngoai };
}
const so = (s) => Number(String(s).replace(/[^\d]/g, ''));

const dsSrv = [];
async function khoiDong() {
  const srv = spawn(HUBA, ['ui', '--no-open', '--dir', UI], { stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, HUB_CONFIG: CFG } });
  let out = '';
  srv.stdout.on('data', (d) => (out += d));
  srv.stderr.on('data', (d) => (out += d));
  dsSrv.push(srv);
  for (let i = 0; i < 100; i++) {
    const m = /http:\/\/127\.0\.0\.1:\d+\/\?t=[0-9a-f]+/.exec(out);
    if (m) return m[0];
    await new Promise((r) => setTimeout(r, 100));
  }
  console.log('KHÔNG ĐO ĐƯỢC: không thấy URL của `huba ui`\n' + out.slice(0, 400));
  process.exit(2);
}
process.on('exit', () => { for (const s of dsSrv) { try { s.kill(); } catch {} } });
function theoDoi(page) {
  const loi = [];
  page.on('console', (m) => { if (m.type() === 'error') loi.push('console: ' + m.text()); });
  page.on('pageerror', (e) => loi.push('pageerror: ' + e.message));
  return loi;
}
const tong = async (page, id = 'da-range', chu = 'dự án') => { const t = (await page.locator(`[data-testid=${id}]`).textContent().catch(() => '')) || ''; const m = new RegExp(`/\\s*([\\d.]+)\\s*${chu}`).exec(t); return m ? so(m[1]) : -1; };
/** Đi hết các trang, gom {tên: {phien, ngan, luat}} theo CHỮ trên màn. */
async function gomHang(page) {
  const out = {};
  for (let guard = 0; guard < 50; guard++) {
    const hang = await page.locator('[data-testid=da-row]').evaluateAll((rs) => rs.map((r) => [r.dataset.name, r.querySelector('[data-testid=da-phien]').textContent.trim(), r.querySelector('[data-testid=da-ngan]').textContent.trim(), r.querySelector('[data-testid=da-luat-o]').textContent.trim(), Number(r.querySelector('td').textContent)]));
    for (const [n, p, ng, l, stt] of hang) out[n] = { phien: p, ngan: ng, luat: l, stt };
    const next = page.locator('button[data-da=next]');
    if (!(await next.count()) || (await next.isDisabled())) break;
    await next.click();
  }
  while ((await page.locator('button[data-da=prev]').count()) && !(await page.locator('button[data-da=prev]').isDisabled())) await page.locator('button[data-da=prev]').click();
  return out;
}

async function chayEngine(ten, tc) {
  const url = await khoiDong();
  let browser;
  try { browser = await tc.launch(); } catch (e) { kdd(`[${ten}]`, String(e.message).split('\n')[0]); return; }
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
  const page = await ctx.newPage();
  const loi = theoDoi(page);
  const P = (s) => `[${ten}] ${s}`;
  const nhanSes = [];
  page.on('response', async (r) => {
    if (!r.url().endsWith('/api/sessions')) return;
    try { const j = await r.json(); if (j && j.data && Array.isArray(j.data.sessions)) nhanSes.push(j.data.sessions); } catch { /* không phải JSON */ }
  });
  await page.goto(url);
  await page.getByRole('navigation').getByRole('link', { name: /Dự án/ }).click();
  await page.locator('[data-testid=da-row]').first().waitFor({ timeout: 30000 }).catch(() => {});

  const dl = quetDocLap();
  const nav = (await page.getByRole('navigation').getByRole('link', { name: /Dự án/ }).textContent()) || '';
  const manTong = await tong(page);
  let man = await gomHang(page);
  const tenMan = Object.keys(man).sort(), tenDl = [...dl.keys()].sort();
  ca(P('D1 bấm menu ⟹ màn THẬT; tập tên dự án = bộ quét độc lập trên cây thư mục thật'), !nav.includes('Sắp có') && manTong === dl.size && dl.size > 0 && JSON.stringify(tenMan) === JSON.stringify(tenDl),
    `màn ${manTong} · độc lập ${dl.size}${JSON.stringify(tenMan) === JSON.stringify(tenDl) ? '' : ' · lệch: ' + tenMan.filter((x) => !dl.has(x)).concat(tenDl.filter((x) => !(x in man)).map((x) => '-' + x)).slice(0, 6).join(',')}`);
  const luatMan = Object.values(man).filter((h) => h.luat.includes('✓')).length;
  const luatDl = [...dl.values()].filter((p) => p.luat).length;
  ca(P('D2 thẻ + cột «Luật»: số dự án có CLAUDE.md = đếm độc lập; ngăn từng dự án khớp'), so(await page.locator('[data-testid=da-luat]').textContent()) === luatDl && luatMan === luatDl && Object.entries(man).every(([n, h]) => dl.has(n) && h.ngan === (dl.get(n).ngan || '(gốc)')), `màn ${luatMan} · độc lập ${luatDl}`);
  const stt = Object.values(man).map((h) => h.stt).sort((a, b) => a - b);
  ca(P('D3 STT liên tục từ 1 qua mọi trang'), stt.length === dl.size && stt.every((v, i) => v === i + 1), `${stt.length} hàng · ${stt.length > 20 ? 'nhiều trang' : 'một trang (không đo được phần nối trang)'}`);

  // D4 số phiên: chờ màn nhận danh sách phiên THẬT rồi nạp lại màn Dự án.
  for (let i = 0; i < 60 && !nhanSes.length; i++) await page.waitForTimeout(1000);
  if (!nhanSes.length) { kdd(P('D4–D5'), '/api/sessions chưa có dữ liệu sau 60 giây'); }
  else {
    await page.reload();
    await page.locator('[data-testid=da-phien]:not([data-chua])').first().waitFor({ timeout: 30000 }).catch(() => {});
    man = await gomHang(page);
    const ngoaiMan = so(await page.locator('[data-testid=da-ngoai]').textContent().catch(() => '-1'));
    const soMan = Object.fromEntries(Object.entries(man).map(([n, h]) => [n, so(h.phien)]));
    const dung = nhanSes.map((ss) => demPhien(ss, dl)).find((k) => k.ngoai === ngoaiMan && tenDl.every((n) => (k.dem[n] || 0) === soMan[n]));
    const moi = demPhien(nhanSes[nhanSes.length - 1], dl);
    ca(P('D4 «Phiên đang chạy» từng dự án + số phiên chưa gắn = ghép độc lập theo `folder` trên bản /api/sessions màn đã nhận'), !!dung && Object.values(man).every((h) => h.phien !== 'chưa đọc') && nhanSes[nhanSes.length - 1].length > 0,
      `màn ${JSON.stringify(Object.fromEntries(Object.entries(soMan).filter(([, v]) => v)))} ngoài ${ngoaiMan} · độc lập ${JSON.stringify(moi.dem)} ngoài ${moi.ngoai} · ${nhanSes[nhanSes.length - 1].length} phiên`);

    // D4b chống phép đo mù «cả hai cùng 0»: API có phiên mang tên dự án trong `folder` ⟹ màn phải gắn được đúng ngần ấy phiên.
    const coTen = nhanSes[nhanSes.length - 1].filter((x) => tenTuFolder(x.folder, dl)).length;
    const ganMan = Object.values(soMan).reduce((a, b) => a + b, 0);
    if (coTen === 0) kdd(P('D4b'), 'không phiên nào mang tên dự án trong `folder` — không phân biệt được «gắn đúng» với «không gắn gì»');
    else ca(P('D4b phiên mang tên dự án trong `folder` ĐỀU được gắn (tổng gắn > 0, không dồn hết vào «chưa gắn»)'), nhanSes.some((ss) => ss.filter((x) => tenTuFolder(x.folder, dl)).length === ganMan) && ganMan > 0, `gắn ${ganMan} · API có ${coTen} phiên mang tên dự án · chưa gắn ${ngoaiMan}`);

    // D5 bấm «n phiên ›» ⟹ màn Phiên chỉ còn đúng phiên của dự án ấy.
    const coPhien = Object.entries(soMan).filter(([, v]) => v > 0).sort((a, b) => b[1] - a[1])[0];
    if (!coPhien) kdd(P('D5'), 'không dự án nào đang có phiên');
    else {
      const [tenDa, n] = coPhien;
      await page.fill('#da-q', tenDa);
      await page.locator(`[data-testid=da-row][data-name="${tenDa}"] [data-testid=da-xem-phien]`).click();
      await page.locator('[data-testid=loc-du-an]').waitFor({ timeout: 10000 }).catch(() => {});
      const nLoc = await tong(page, 'range', 'phiên');
      const idMan = [];
      for (let guard = 0; guard < 30; guard++) {
        idMan.push(...(await page.locator('[data-testid=row]').evaluateAll((rs) => rs.map((r) => r.dataset.id))));
        const next = page.locator('button[data-act=next]');
        if (!(await next.count()) || (await next.isDisabled())) break;
        await next.click();
      }
      const khopBan = nhanSes.some((ss) => { const mong = ss.filter((x) => tenTuFolder(x.folder, dl) === tenDa).map((x) => x.session_id).sort(); return JSON.stringify(mong) === JSON.stringify([...idMan].sort()); });
      ca(P(`D5 bấm «${n} phiên ›» của ${tenDa} ⟹ màn Phiên có nhãn lọc và đúng tập phiên huba khai đang làm dự án ấy`), (await page.locator('[data-testid=loc-du-an]').count()) === 1 && khopBan && idMan.length === nLoc && idMan.length === n, `màn ${idMan.length} phiên (ghi ${nLoc}) · dự án ghi ${n}`);
      await page.locator('[data-testid=bo-loc-du-an]').click();
      await page.waitForTimeout(300);
      const nHet = await tong(page, 'range', 'phiên');
      ca(P('D5b «✕ bỏ lọc» ⟹ hết nhãn lọc, về lại toàn bộ phiên'), (await page.locator('[data-testid=loc-du-an]').count()) === 0 && nhanSes.some((ss) => ss.length === nHet) && nHet >= idMan.length, `${nHet} phiên`);
      await page.getByRole('navigation').getByRole('link', { name: /Dự án/ }).click();
      await page.fill('#da-q', '');
    }
  }

  // D10 «Token 7 ngày»: tập dự án CÓ số = tập dự án có khối usage 7 ngày mang đúng đường của nó (cộng độc lập từ /api/usage).
  const use = await page.evaluate(async () => (await (await fetch('/api/usage', { cache: 'no-store' })).json()).data);
  if (!use || !Array.isArray(use.khoi) || !use.khoi.length) kdd(P('D10'), '/api/usage chưa có khối nào');
  else {
    await page.reload();
    await page.locator('[data-testid=da-row]').first().waitFor({ timeout: 30000 }).catch(() => {});
    const x7 = new Date(); x7.setDate(x7.getDate() - 6);
    const tu = x7.getFullYear() + '-' + String(x7.getMonth() + 1).padStart(2, '0') + '-' + String(x7.getDate()).padStart(2, '0');
    const coTok = new Set();
    for (const k of use.khoi) if (k.ngay >= tu && k.input + k.cache_read + k.cache_write + k.output > 0) for (const [n, p] of dl) if (k.du_an === (p.ngan ? p.ngan + '/' : '') + n) coTok.add(n);
    const manTok = new Set();
    for (let guard = 0; guard < 50; guard++) {
      for (const [n, t] of await page.locator('[data-testid=da-row]').evaluateAll((rs) => rs.map((r) => [r.dataset.name, r.querySelector('[data-testid=da-tok]').textContent.trim()]))) if (t !== 'chưa có' && t !== 'chưa đo') manTok.add(n);
      const next = page.locator('button[data-da=next]');
      if (!(await next.count()) || (await next.isDisabled())) break;
      await next.click();
    }
    while ((await page.locator('button[data-da=prev]').count()) && !(await page.locator('button[data-da=prev]').isDisabled())) await page.locator('button[data-da=prev]').click();
    const lech = [...coTok].filter((x) => !manTok.has(x)).map((x) => '-' + x).concat([...manTok].filter((x) => !coTok.has(x)).map((x) => '+' + x));
    ca(P('D10 «Token 7 ngày»: dự án có số trên màn = dự án có khối usage 7 ngày mang đúng đường của nó; có dự án đang chạy phiên thì ít nhất một cái có số'),
      lech.length === 0 && coTok.size > 0 && (!Object.values(man).some((h) => so(h.phien) > 0) || Object.entries(man).some(([n, h]) => so(h.phien) > 0 && manTok.has(n))), `${manTok.size} dự án có số: ${[...manTok].sort().join(', ')}${lech.length ? ' · lệch ' + lech.join(',') : ''}`);
  }

  // D6 tìm.
  const mot = tenDl[Math.floor(tenDl.length / 2)];
  await page.fill('#da-q', mot);
  const khop = await page.locator('[data-testid=da-row]').evaluateAll((rs) => rs.map((r) => r.textContent.toLowerCase()));
  ca(P(`D6 tìm «${mot}» ⟹ còn hàng và hàng nào cũng chứa chữ ấy`), khop.length >= 1 && khop.every((t) => t.includes(mot.toLowerCase())), `${khop.length} hàng`);
  await page.fill('#da-q', 'zzz-khong-co-du-an-nay');
  ca(P('D6b từ khoá vô nghĩa ⟹ «không có dự án khớp»'), (await page.locator('[data-testid=da-no-match]').count()) === 1);
  await page.fill('#da-q', '');

  const khung = await page.evaluate(() => { const w = document.querySelector('#da-table .table-wrap'); return w ? [w.scrollWidth, w.clientWidth] : null; });
  ca(P('D7 ở 1440 px bảng vừa khung (không cột nào bị cắt)'), !!khung && khung[0] <= khung[1] + 1, khung ? `rộng thật ${khung[0]} · khung ${khung[1]}` : 'không thấy bảng');
  await page.screenshot({ path: `${SHOTS}/${ten}-k7-du-an.png`, fullPage: true });
  ca(P('D8 0 lỗi console / trang trên dữ liệu thật'), loi.length === 0, loi.slice(0, 3).join(' | '));

  const hep = await ctx.newPage();
  await hep.setViewportSize({ width: 390, height: 844 });
  await hep.goto(url.split('?')[0] + '#projects');
  await hep.locator('[data-testid=da-row]').first().waitFor({ timeout: 30000 }).catch(() => {});
  const tran = await hep.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  await hep.screenshot({ path: `${SHOTS}/${ten}-k7-du-an-390.png`, fullPage: true });
  ca(P('D9 ở 390 px trang không tràn ngang'), tran <= 1 && (await hep.locator('[data-testid=da-row]').count()) > 0, `tràn ${tran} px`);
  await hep.close();

  // ── ĐỐI CHỨNG GIẢ ──
  const now = Date.now();
  const vo = (data, extra = {}) => ({ loading: false, error: null, ok_at_ms: now, now_ms: now, data, ...extra });
  const da = (name, dir, them = {}) => ({ name, dir, dir_that: dir, goc: '', claude_md: true, git: true, ...them });
  const gia = async (prj, ses) => {
    const p2 = await ctx.newPage();
    await p2.route('**/api/projects', (r) => r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(prj) }));
    if (ses) await p2.route('**/api/sessions', (r) => r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(ses) }));
    await p2.goto(url.split('?')[0] + '#projects');
    await p2.waitForTimeout(900);
    return p2;
  };
  const gocOk = [{ ten: '', dir: '/w', doc_duoc: true }];
  // Đúng HÌNH DẠNG thật: mọi phiên có cwd = gốc workspace; dự án nằm ở `folder`.
  const ph = (id, folder) => ({ session_id: id, cwd: '/w', folder });
  let p2 = await gia(vo({ workspace_root: '/w', goc: [...gocOk, { ten: 'AI', dir: '/w/AI', doc_duoc: true }], projects: [da('gamma', '/w/AI/gamma', { goc: 'AI' }), da('huba', '/w/huba'), da('huba-x', '/w/huba-x')] }),
    vo({ sessions: [ph('a', 'huba'), ph('b', 'huba-x'), ph('c', 'AI/gamma/sub'), ph('d', 'gamma'), ph('e', ''), ph('f', 'hub'), ph('g', 'huba/.tmp/wt-k5'), ph('h', 'huba-zz')] }));
  const o = async (n) => ((await p2.locator(`[data-testid=da-row][data-name="${n}"] [data-testid=da-phien]`).textContent()) || '').trim();
  ca(P('G1 cwd MỌI phiên = gốc workspace (hình dạng thật) ⟹ vẫn gắn đúng theo `folder`; `huba` không ăn `huba-x`/`hub`/`huba-zz` (thư mục không phải dự án); `AI/gamma/…` và `gamma` cùng về gamma; folder rỗng là «chưa gắn»'),
    so(await o('huba')) === 2 && so(await o('huba-x')) === 1 && so(await o('gamma')) === 2 && so(await p2.locator('[data-testid=da-ngoai]').textContent()) === 3,
    `huba ${await o('huba')} · huba-x ${await o('huba-x')} · gamma ${await o('gamma')} · chưa gắn ${await p2.locator('[data-testid=da-ngoai]').textContent()}`);
  await p2.close();

  const hong = { ten: 'AI', dir: '/w/AI', doc_duoc: false, ly_do: 'không đọc được thư mục /w/AI: Permission denied' };
  p2 = await gia(vo({ workspace_root: '/w', goc: [{ ...gocOk[0] }, hong], projects: [da('huba', '/w/huba')] }), vo({ sessions: [] }));
  const tbG = await p2.locator('[data-testid=da-goc-hong]').allTextContents();
  ca(P('G2 MỘT ngăn không đọc được ⟹ nêu ngăn + lý do, dự án của ngăn khác vẫn hiện'), tbG.length === 1 && tbG[0].includes('AI') && tbG[0].includes('Permission denied') && (await p2.locator('[data-testid=da-row]').count()) === 1);
  await p2.close();

  p2 = await gia(vo({ workspace_root: '/w', goc: [{ ten: '', dir: '/w', doc_duoc: false, ly_do: 'không đọc được thư mục /w: No such file or directory' }, hong], projects: [] }), vo({ sessions: [] }));
  const theN = ((await p2.locator('[data-testid=da-n]').textContent()) || '').trim();
  ca(P('G3 MỌI ngăn không đọc được ⟹ «chưa đọc được» (không phải «0 dự án», không phải «chưa có dự án»)'), theN === 'chưa đọc được' && (await p2.locator('[data-testid=da-chua-doc]').count()) === 1 && (await p2.locator('[data-testid=da-empty]').count()) === 0, `thẻ «${theN}»`);
  await p2.close();

  p2 = await gia(vo({ workspace_root: '/w', goc: gocOk, projects: [] }), vo({ sessions: [] }));
  ca(P('G3b ngăn đọc được và không có dự án ⟹ «Chưa có dự án nào» + thẻ 0 THẬT'), (await p2.locator('[data-testid=da-empty]').count()) === 1 && ((await p2.locator('[data-testid=da-n]').textContent()) || '').trim() === '0');
  await p2.close();

  p2 = await gia(vo({ workspace_root: '/w', goc: gocOk, projects: [da('huba', '/w/huba')] }), { loading: true, error: null, ok_at_ms: null, now_ms: now, data: null });
  // Chấm CHỮ người dùng thấy, không chấm thuộc tính data-*.
  const oChua = (await p2.locator('[data-testid=da-phien]').allTextContents()).map((t) => t.trim());
  ca(P('G4 danh sách phiên chưa đọc xong ⟹ ô phiên ghi «chưa đọc», KHÔNG đếm thành 0'), oChua.length === 1 && oChua[0] === 'chưa đọc' && ((await p2.locator('[data-testid=da-co-phien]').textContent()) || '').trim() === 'chưa đọc', oChua.join('|'));
  await p2.close();

  await browser.close();
}

await chayEngine('chromium', chromium);
await chayEngine('webkit', webkit);
console.log(`MAU_SO=${soCa} HONG=${sai} KHONG_DO_DUOC=${khongDo}`);
process.exit(sai ? 1 : khongDo ? 2 : 0);
