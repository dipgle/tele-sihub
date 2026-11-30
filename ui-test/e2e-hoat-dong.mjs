// K7.1–K7.3 — nghiệm thu màn «Hoạt động» bằng TRÌNH DUYỆT THẬT (Chromium + WebKit) trên `huba ui` THẬT, nhật ký + CSDL THẬT.
//
// Chạy:  cd ui-test && node e2e-hoat-dong.mjs [đường tới huba]      Mã: 0 đạt · 1 hỏng · 2 KHÔNG ĐO ĐƯỢC
//
// Phân loại (CLAUDE.md §12): H1–H9 bấm menu/ô lọc/nút thật trên dữ liệu thật. Số trên màn so với bộ đếm ĐỘC LẬP viết lại ở
// đây: đọc đúng khoảng byte của `logs/huba.log` mà máy chủ khai đã đọc rồi tự đếm, và hỏi thẳng `sqlite3` (chỉ đọc).
// Dữ liệu đổi theo nhịp 15 giây ⟹ đọc API trước VÀ sau khi đọc màn; màn phải khớp một trong hai (không nới sai số).
// G1–G4 là ĐỐI CHỨNG GIẢ qua `page.route` (XSS · nguồn không đọc được · máy chủ lỗi · rỗng) — không phải nghiệm thu dữ liệu.
// CHỈ ĐỌC: không ghi cấu hình, không ghi CSDL, không gõ vào phiên nào.
import { chromium, webkit } from 'playwright-core';
import { spawn, execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, openSync, readSync, closeSync, existsSync } from 'node:fs';
import { homedir } from 'node:os';
import { resolve, dirname, isAbsolute } from 'node:path';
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
const tuNha = (p) => (p.startsWith('~/') ? homedir() + p.slice(1) : p);
const theoCfg = (p) => { const q = tuNha(p); return isAbsolute(q) ? q : resolve(dirname(CFG), q); };
const DB = theoCfg(cauHinh.db || 'data/huba.sqlite');

// ── bộ đếm ĐỘC LẬP ──
/** Đếm lại đúng khoảng [co_tep - khung_bytes, co_tep) của tệp nhật ký (tệp chỉ nối thêm ⟹ khoảng ấy không đổi). */
function demLog(log) {
  const dau = log.co_tep - log.khung_bytes;
  const fd = openSync(log.tep, 'r');
  const buf = Buffer.alloc(log.khung_bytes);
  readSync(fd, buf, 0, log.khung_bytes, dau);
  let catDau = false;
  if (dau > 0) { const b = Buffer.alloc(1); readSync(fd, b, 0, 1, dau - 1); catDau = b[0] !== 10; }
  closeSync(fd);
  const manh = buf.toString('utf8').split('\n');
  manh.pop();
  if (catDau) manh.shift();
  const r = { dong: 0, hong: 0, warn: 0, error: 0, nhom: new Set(), via: 0 };
  for (const l of manh) {
    if (!l.trim()) continue;
    let o = null;
    try { o = JSON.parse(l); } catch { o = null; }
    if (!o || typeof o !== 'object' || Array.isArray(o) || typeof o.ts !== 'string' || typeof o.level !== 'string' || typeof o.msg !== 'string') { r.hong++; continue; }
    r.dong++;
    if (o.level === 'warn' || o.level === 'error') { r[o.level]++; r.nhom.add(o.level + '\u0000' + o.msg); }
    if ('via' in o) r.via++;
  }
  return r;
}
function sql(q) {
  return execFileSync('sqlite3', ['-readonly', DB, q], { encoding: 'utf8' }).trim();
}
const so = (s) => Number(String(s).replace(/[^\d]/g, ''));
const demHang = (d) =>
  (d.log && d.log.doc_duoc ? d.log.nhom.length + d.log.su_kien.length : 0) + (d.tin_den && d.tin_den.doc_duoc ? d.tin_den.hang.length : 0) +
  (d.runs && d.runs.doc_duoc ? d.runs.hang.length : 0) + (d.lenh && d.lenh.doc_duoc ? d.lenh.hang.length : 0);
const demLoi = (d) => d.log.nhom.filter((n) => n.level === 'error').length + d.log.su_kien.filter((s) => s.level === 'error').length + d.runs.hang.length;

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
const tong = async (page) => { const t = (await page.locator('[data-testid=hd-range]').textContent().catch(() => '')) || ''; const m = /\/\s*([\d.]+)\s*hoạt động/.exec(t); return m ? so(m[1]) : -1; };

async function chayEngine(ten, tc) {
  const url = await khoiDong();
  let browser;
  try { browser = await tc.launch(); } catch (e) { kdd(`[${ten}]`, String(e.message).split('\n')[0]); return; }
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
  const page = await ctx.newPage();
  const loi = theoDoi(page);
  const P = (s) => `[${ten}] ${s}`;
  // Mọi bản `/api/activity` mà CHÍNH MÀN đã nhận: màn phải khớp đúng một bản trong số này (bản đệm máy chủ đổi mỗi 15 giây,
  // nên so với một lần gọi API riêng của bài kiểm sẽ lệch nhịp — cảnh báo mới về theo từng vòng).
  const nhan = [];
  page.on('response', async (r) => {
    if (!r.url().endsWith('/api/activity')) return;
    try { const j = await r.json(); if (j && j.data) nhan.push(j.data); } catch { /* phản hồi không phải JSON: không tính */ }
  });
  await page.goto(url);
  await page.getByRole('navigation').getByRole('link', { name: /Hoạt động/ }).click();
  await page.locator('[data-testid=hd-row]').first().waitFor({ timeout: 30000 }).catch(() => {});

  const a = nhan[nhan.length - 1];
  if (!a || !a.log || !a.log.doc_duoc || !a.runs.doc_duoc || !a.tin_den.doc_duoc) { kdd(P('H*'), 'máy thật thiếu một nguồn (nhật ký / runs / tin_den) hoặc màn chưa nhận dữ liệu — không có gì để so'); await browser.close(); return; }
  const nav = (await page.getByRole('navigation').getByRole('link', { name: /Hoạt động/ }).textContent()) || '';
  const manTong = await tong(page);
  const man = {
    loi: so(await page.locator('[data-testid=hd-loi]').textContent()), cb: so(await page.locator('[data-testid=hd-canh-bao]').textContent()),
    tin: so(await page.locator('[data-testid=hd-tin]').textContent()), vong: (await page.locator('[data-testid=hd-vong]').textContent()) || '',
    dong: so(await page.locator('[data-testid=hd-dong]').textContent()), hong: so(await page.locator('[data-testid=hd-hong]').textContent()),
  };
  const khop = (f) => nhan.some(f);
  const dungThe = (d) => (d.log.muc.error || 0) === man.loi && (d.log.muc.warn || 0) === man.cb && d.log.dong === man.dong && d.log.hong === man.hong;
  // `b` = đúng bản mà màn đang hiện (khớp cả bốn con số); không có bản nào khớp ⟹ H2 đỏ và các ca sau dùng bản mới nhất.
  const b = nhan.filter(dungThe).pop() || nhan[nhan.length - 1];
  ca(P('H1 bấm menu ⟹ màn THẬT (không còn «Sắp có»), tổng hàng = cộng các nguồn của bản /api/activity màn đã nhận'), !nav.includes('Sắp có') && manTong > 0 && demHang(b) === manTong, `màn ${manTong} · API ${demHang(b)} · ${nhan.length} bản đã nhận`);
  ca(P('H2 thẻ Lỗi · Cảnh báo · dòng · dòng hỏng = bản /api/activity màn đã nhận'), khop(dungThe), `màn ${man.loi}/${man.cb}/${man.dong}/${man.hong} · API ${b.log.muc.error || 0}/${b.log.muc.warn || 0}/${b.log.dong}/${b.log.hong}`);

  // H2b–H2d: API so với bộ đếm ĐỘC LẬP trên đúng khoảng byte của tệp thật.
  const doc = demLog(b.log);
  ca(P('H2b nhật ký THẬT: dòng · hỏng · warn · error của API = bộ đếm độc lập trên cùng khoảng byte'),
    doc.dong === b.log.dong && doc.hong === b.log.hong && doc.warn === (b.log.muc.warn || 0) && doc.error === (b.log.muc.error || 0) && b.log.dong > 100,
    `API ${b.log.dong}/${b.log.hong}/${b.log.muc.warn || 0}/${b.log.muc.error || 0} · độc lập ${doc.dong}/${doc.hong}/${doc.warn}/${doc.error} · khung ${b.log.khung_bytes} B của ${b.log.co_tep} B`);
  ca(P('H2c số NHÓM cảnh báo/lỗi = số tên sự kiện khác nhau (độc lập); số dòng mang `via` khớp'), doc.nhom.size === b.log.nhom.length && doc.via === b.log.so_su_kien && b.log.nhom.reduce((s, n) => s + n.so_lan, 0) === doc.warn + doc.error,
    `nhóm API ${b.log.nhom.length} · độc lập ${doc.nhom.size} · via ${b.log.so_su_kien}/${doc.via}`);
  let dbTin = -1, dbHong = -1, dbTong = -1;
  try { dbTin = Number(sql('SELECT count(*) FROM tin_den')); dbHong = Number(sql('SELECT count(*) FROM runs WHERE ok = 0')); dbTong = Number(sql('SELECT count(*) FROM runs')); } catch (e) { kdd(P('H2d'), 'sqlite3 không đọc được ' + DB + ': ' + String(e.message).split('\n')[0]); }
  if (dbTin >= 0) {
    // `runs` thêm một dòng mỗi vòng (~10 s) ⟹ tổng chỉ được LỚN dần giữa lúc API đọc và lúc sqlite3 đọc; lượt hỏng và tin đến thì hiếm đổi.
    ca(P('H2d CSDL THẬT: tin Telegram · lượt hỏng = sqlite3 (chỉ đọc); tổng lượt không vượt sqlite3'), khop((d) => d.tin_den.tong === dbTin && d.runs.hong === dbHong && d.runs.tong <= dbTong && dbTong - d.runs.tong < 30) && man.tin === b.tin_den.tong,
      `API tin ${b.tin_den.tong} hỏng ${b.runs.hong} tổng ${b.runs.tong} · sqlite3 ${dbTin}/${dbHong}/${dbTong} · thẻ «${man.vong.trim()}»`);
  }

  // H3 STT liên tục qua trang.
  const stt1 = await page.locator('[data-testid=hd-row] td:first-child').allTextContents();
  let sttOk = stt1.length > 0 && stt1.every((v, i) => Number(v) === i + 1), ct3 = `trang 1: ${stt1.length} hàng`;
  if (manTong > stt1.length) {
    await page.locator('button[data-hd=next]').click();
    const stt2 = await page.locator('[data-testid=hd-row] td:first-child').allTextContents();
    sttOk = sttOk && Number(stt2[0]) === stt1.length + 1;
    ct3 += ` · trang 2 bắt đầu ${stt2[0]}`;
    await page.locator('button[data-hd=prev]').click();
  } else ct3 += ' (chỉ một trang — không đo được phần nối trang)';
  ca(P('H3 STT bắt đầu từ 1 và nối tiếp sang trang sau'), sttOk, ct3);

  // H4 lọc mức «Lỗi»: chấm CHỮ ở cột Mức, và tổng = đếm độc lập từ API.
  await page.selectOption('#hd-muc', 'loi');
  const tLoi = await tong(page);
  const mucChu = await page.locator('[data-testid=hd-row] td:nth-child(4)').allTextContents();
  if (mucChu.length > 0) ca(P('H4 lọc «Lỗi» ⟹ mọi hàng ghi «Lỗi», tổng = số lỗi của bản API màn đã nhận'), mucChu.every((t) => t.includes('Lỗi')) && khop((d) => demLoi(d) === tLoi), `${tLoi} hàng · API ${demLoi(nhan[nhan.length - 1])}`);
  else ca(P('H4 lọc «Lỗi» mà màn không còn hàng ⟹ đúng là API không có lỗi nào + «không có hoạt động khớp»'), khop((d) => demLoi(d) === 0) && (await page.locator('[data-testid=hd-no-match]').count()) === 1);
  await page.selectOption('#hd-muc', 'all');

  // H5 lọc nguồn «Telegram».
  await page.selectOption('#hd-nguon', 'telegram');
  const nguonChu = await page.locator('[data-testid=hd-row] td:nth-child(3)').allTextContents();
  const tTin = await tong(page);
  ca(P('H5 lọc nguồn «Telegram» ⟹ mọi hàng ghi «Telegram», tổng = số tin API đưa = min(200, sqlite3)'), nguonChu.length > 0 && nguonChu.every((t) => t.trim() === 'Telegram') && khop((d) => d.tin_den.hang.length === tTin) && (dbTin < 0 || tTin === Math.min(200, dbTin)), `${tTin} hàng · sqlite3 ${dbTin}`);
  await page.selectOption('#hd-nguon', 'all');

  // H6 tìm trên TOÀN tập.
  const c = nhan[nhan.length - 1];
  const tuKhoa = c.log.nhom.length ? c.log.nhom[c.log.nhom.length - 1].msg : 'cycle';
  await page.fill('#hd-q', tuKhoa);
  const khopChu = await page.locator('[data-testid=hd-row]').allTextContents();
  ca(P(`H6 tìm «${tuKhoa}» (nhóm CŨ nhất, có thể nằm ngoài trang 1) ⟹ còn hàng và hàng nào cũng chứa chữ ấy`), khopChu.length >= 1 && khopChu.every((t) => t.toLowerCase().includes(tuKhoa.toLowerCase())), `${khopChu.length} hàng`);
  await page.fill('#hd-q', 'zzz-khong-co-hoat-dong-nay');
  ca(P('H6b từ khoá vô nghĩa ⟹ «không có hoạt động khớp»'), (await page.locator('[data-testid=hd-no-match]').count()) === 1);
  await page.fill('#hd-q', '');

  // H7 mở bản ghi gốc của hàng đầu.
  await page.locator('[data-testid=hd-row] summary').first().click();
  const goc = (await page.locator('[data-testid=hd-row] details[open] pre').first().textContent().catch(() => '')) || '';
  let gocOk = false;
  try { gocOk = typeof JSON.parse(goc) === 'object'; } catch { gocOk = false; }
  ca(P('H7 mở «bản ghi gốc» ⟹ JSON đọc được của đúng hàng'), gocOk, goc.slice(0, 60).replace(/\s+/g, ' '));

  // H8 (K7.3) xuất chẩn đoán từ tập ĐANG lọc.
  await page.selectOption('#hd-muc', 'canh-bao');
  const nLoc = await tong(page);
  const [dl] = await Promise.all([page.waitForEvent('download', { timeout: 15000 }).catch(() => null), page.locator('[data-testid=hd-xuat]').click()]);
  if (!dl) ca(P('H8 «Xuất chẩn đoán» tải về một tệp'), false, 'không có sự kiện tải về');
  else {
    const txt = readFileSync(await dl.path(), 'utf8');
    let j = null;
    try { j = JSON.parse(txt); } catch { j = null; }
    ca(P('H8 «Xuất chẩn đoán»: tệp JSON có đúng số hàng ĐANG lọc, kèm bộ lọc và tóm tắt nguồn'), !!j && j.so_hang === nLoc && j.hang.length === nLoc && nLoc > 0 && j.bo_loc.muc === 'canh-bao' && j.hang.every((h) => h.muc === 'canh-bao') && j.nguon.log.doc_duoc === true && /^huba-chan-doan-\d{8}-\d{4}\.json$/.test(dl.suggestedFilename()),
      `${dl.suggestedFilename()} · ${j ? j.hang.length : '?'} hàng / màn ${nLoc}`);
    // Không GIÁ TRỊ bí mật nào của huba.env nằm trong tệp (chỉ in TÊN biến). Id buồng chat không phải bí mật (doctor vẫn in).
    const envP = resolve(dirname(CFG), 'huba.env');
    if (!existsSync(envP)) kdd(P('H8b'), 'không có ' + envP);
    else {
      const bm = readFileSync(envP, 'utf8').split('\n').map((l) => l.trim()).filter((l) => l && !l.startsWith('#') && l.includes('='))
        .map((l) => [l.split('=')[0].replace(/^export\s+/, '').trim(), l.slice(l.indexOf('=') + 1).trim().replace(/^["']|["']$/g, '')])
        .filter(([k, v]) => /TOKEN|KEY|SECRET|PASS/i.test(k) && v.length >= 8);
      const ro = bm.filter(([, v]) => txt.includes(v)).map(([k]) => k);
      if (!bm.length) kdd(P('H8b'), 'huba.env không có biến bí mật nào để dò');
      else ca(P('H8b tệp chẩn đoán không chứa giá trị bí mật nào của huba.env'), ro.length === 0 && txt.length > 200, `dò ${bm.length} biến (${bm.map(([k]) => k).join(', ')})${ro.length ? ' · RÒ: ' + ro.join(', ') : ''}`);
    }
  }
  await page.selectOption('#hd-muc', 'all');
  // H11 cột «Chi tiết» phải XUỐNG DÒNG trong khung, không bị cắt ở mép phải (ảnh 30/11: câu dài bị cắt cụt mà 42 ca vẫn đạt).
  const khung = await page.evaluate(() => { const w = document.querySelector('#hd-table .table-wrap'); return w ? [w.scrollWidth, w.clientWidth] : null; });
  ca(P('H11 ở 1440 px bảng vừa khung: cột Chi tiết xuống dòng, không bị cắt'), !!khung && khung[0] <= khung[1] + 1, khung ? `rộng thật ${khung[0]} · khung ${khung[1]}` : 'không thấy bảng');
  await page.screenshot({ path: `${SHOTS}/${ten}-k7-hoat-dong.png`, fullPage: true });
  ca(P('H9 0 lỗi console / trang trên dữ liệu thật'), loi.length === 0, loi.slice(0, 3).join(' | '));

  // H10 màn hẹp 390 px: trang không tràn ngang (bảng cuộn TRONG khung của nó).
  const hep = await ctx.newPage();
  await hep.setViewportSize({ width: 390, height: 844 });
  await hep.goto(url.split('?')[0] + '#activity');
  await hep.locator('[data-testid=hd-row]').first().waitFor({ timeout: 30000 }).catch(() => {});
  const tran = await hep.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  await hep.screenshot({ path: `${SHOTS}/${ten}-k7-hoat-dong-390.png`, fullPage: true });
  ca(P('H10 ở 390 px trang không tràn ngang'), tran <= 1 && (await hep.locator('[data-testid=hd-row]').count()) > 0, `tràn ${tran} px`);
  // H10b chữ trên nút không bị bẻ thành nhiều dòng (ảnh 30/11: «Xuất chẩn đoán (JSON)» thành 4 dòng, «‹ Trước» thành 2).
  const cao = await hep.evaluate(() => ['[data-testid=hd-xuat]', 'button[data-hd=prev]', '[data-testid=hd-page]'].map((s) => {
    const e = document.querySelector(s);
    if (!e || !e.getClientRects().length) return -1;
    const cs = getComputedStyle(e);
    const dong = parseFloat(cs.lineHeight) || parseFloat(cs.fontSize) * 1.5;
    const trong = e.getBoundingClientRect().height - parseFloat(cs.paddingTop) - parseFloat(cs.paddingBottom) - parseFloat(cs.borderTopWidth) - parseFloat(cs.borderBottomWidth);
    return Math.round((trong / dong) * 10) / 10;
  }));
  ca(P('H10b ở 390 px nút Xuất · ‹ Trước · «Trang n/m» mỗi cái MỘT dòng chữ'), cao.every((c) => c > 0 && c < 1.6), `số dòng ≈ ${cao.join(' · ')}`);
  await hep.close();

  // ── ĐỐI CHỨNG GIẢ ──
  const now = Date.now();
  const iso = (ms) => new Date(ms).toISOString();
  const vo = (data, extra = {}) => ({ loading: false, error: null, ok_at_ms: now, now_ms: now, data, ...extra });
  const rong = { doc_duoc: true, dong: 0, hong: 0, bo_dau: 0, bo_cuoi: 0, tu: null, den: null, muc: {}, nhom: [], su_kien: [], so_su_kien: 0, tep: '/x/huba.log', co_tep: 0, khung_bytes: 0 };
  const dbRong = { tin_den: { doc_duoc: true, tong: 0, theo_buoc: {}, hang: [] }, runs: { doc_duoc: true, tong: 0, hong: 0, do: 0, hang: [] }, lenh: { doc_duoc: true, hang: [] } };
  const gia = async (status, body) => {
    const p2 = await ctx.newPage();
    const l2 = theoDoi(p2);
    await p2.route('**/api/activity', (r) => r.fulfill({ status, contentType: 'application/json', body: typeof body === 'string' ? body : JSON.stringify(body) }));
    await p2.goto(url.split('?')[0] + '#activity');
    await p2.waitForTimeout(800);
    return [p2, l2];
  };
  const XSS = '<script>window.__xss=1</script><img src=x onerror="window.__xss=2">';
  let [p2] = await gia(200, vo({ ...dbRong, log: { ...rong, dong: 2, muc: { warn: 2 }, nhom: [{ level: 'warn', msg: XSS, so_lan: 2, dau: iso(now - 60e3), cuoi: iso(now), mau: { err: XSS } }] },
    tin_den: { doc_duoc: true, tong: 1, theo_buoc: { xong: 1 }, hang: [{ update_id: 1, nhan_luc: iso(now - 5e3), gui_luc: null, loai: 'chu', chu: XSS, buoc: 'xong', doi_luc: iso(now) }] } }));
  const chu = (await p2.locator('[data-testid=hd-table]').textContent()) || '';
  ca(P('G1 nội dung nhật ký/tin chứa <script>, <img onerror> ⟹ hiện thành CHỮ, không chạy'), chu.includes('<script>window.__xss=1</script>') && (await p2.evaluate(() => window.__xss)) === undefined && (await p2.locator('[data-testid=hd-table] img, [data-testid=hd-table] script').count()) === 0);
  await p2.close();

  [p2] = await gia(200, vo({ ...dbRong, log: { doc_duoc: false, ly_do: 'không đọc được nhật ký /x/huba.log: Permission denied' }, runs: { doc_duoc: false, ly_do: 'không đọc được bảng runs: hỏng thử' } }));
  const theLoi = ((await p2.locator('[data-testid=hd-loi]').textContent()) || '').trim();
  const theVong = ((await p2.locator('[data-testid=hd-vong]').textContent()) || '').trim();
  const tbHong = await p2.locator('[data-testid=hd-nguon-hong]').allTextContents();
  ca(P('G2 nhật ký + runs KHÔNG đọc được ⟹ thẻ ghi «chưa đo» (không phải 0) và nêu lý do từng nguồn'), theLoi === 'chưa đo' && theVong === 'chưa đo' && tbHong.length === 2 && tbHong.some((t) => t.includes('Permission denied')) && tbHong.some((t) => t.includes('hỏng thử')), `thẻ «${theLoi}» · «${theVong}» · ${tbHong.length} thông báo`);
  ca(P('G2b nguồn còn đọc được (tin Telegram rỗng) vẫn hiện số 0 THẬT'), ((await p2.locator('[data-testid=hd-tin]').textContent()) || '').trim() === '0');
  await p2.close();

  [p2] = await gia(500, 'x');
  ca(P('G3 máy chủ trả 500 ⟹ báo lỗi, không bịa hàng nào'), (await p2.locator('[data-testid=hd-notice]').count()) === 1 && (await p2.locator('[data-testid=hd-row]').count()) === 0);
  await p2.close();

  [p2] = await gia(200, vo({ ...dbRong, log: rong }));
  ca(P('G4 mọi nguồn đọc được và trống ⟹ «Chưa có hoạt động nào» (khác «không khớp»)'), (await p2.locator('[data-testid=hd-empty]').count()) === 1 && (await p2.locator('[data-testid=hd-no-match]').count()) === 0);
  await p2.close();

  [p2] = await gia(200, vo({ ...dbRong, log: { ...rong, dong: 1, muc: { warn: 1 }, nhom: [{ level: 'warn', msg: 'ban_cu', so_lan: 1, dau: iso(now), cuoi: iso(now), mau: {} }] } }, { error: 'đọc hỏng thử' }));
  const tbCu = ((await p2.locator('[data-testid=hd-notice]').textContent().catch(() => '')) || '');
  ca(P('G5 lần đọc gần nhất lỗi nhưng còn bản cũ ⟹ nói lỗi + «dữ liệu CŨ», vẫn hiện bản cũ'), tbCu.includes('đọc hỏng thử') && tbCu.includes('CŨ') && (await p2.locator('[data-testid=hd-row]').count()) === 1);
  await p2.close();

  await browser.close();
}

await chayEngine('chromium', chromium);
await chayEngine('webkit', webkit);
console.log(`MAU_SO=${soCa} HONG=${sai} KHONG_DO_DUOC=${khongDo}`);
process.exit(sai ? 1 : khongDo ? 2 : 0);
