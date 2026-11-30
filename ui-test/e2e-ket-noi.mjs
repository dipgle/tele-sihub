// K7.7–K7.9 — nghiệm thu màn «Kết nối» bằng TRÌNH DUYỆT THẬT (Chromium + WebKit) trên `huba ui` THẬT của máy này.
//
// Chạy:  cd ui-test && node e2e-ket-noi.mjs [đường tới huba]      Mã: 0 đạt · 1 hỏng · 2 KHÔNG ĐO ĐƯỢC
//
// Phân loại (CLAUDE.md §12): N1–N7 bấm menu/nút thật, so CHỮ trên màn với phép đo ĐỘC LẬP viết lại ở đây: tệp khoá pid +
// `/proc/<pid>/comm` · `/proc/<pid>/environ` · `sqlite3` chỉ đọc · tệp huba.env (chỉ xét có/thiếu, không in giá trị).
// N6 bấm «Kiểm kết nối Telegram» ⟹ huba gọi `getMe` THẬT ra mạng bằng token của chủ máy. NGOẠI LỆ CÓ KHAI BÁO (CLAUDE.md §12 ③,
// bên thứ ba): mặc định KHÔNG chạy — phiên tự động bị cấm mạng có chủ đích, không tự gọi ra ngoài bằng khoá của chủ máy. Bài
// in dòng «BỎ QUA CÓ KHAI BÁO» (không tính đạt, không tính hỏng); phần giao diện của nút được phủ bằng G4/G5 (giả) và phần máy
// chủ bằng `tests/ui_connections`. Nghiệm thu thật = chủ máy bấm nút, hoặc chạy với E2E_CO_MANG=1.
// G1–G7 là ĐỐI CHỨNG GIẢ qua `page.route` — không phải nghiệm thu dữ liệu. CHỈ ĐỌC: không ghi cấu hình/CSDL, không gửi tin.
// S1–S8 (K7.9 «tắt-bật theo dữ liệu»): `huba ui` THẬT chạy trên một BẢN SAO thư mục nhà (cấu hình sao, không huba.env, không
// CSDL); bài kiểm đổi tệp khoá `data/hubd.lock` của bản sao (pid sống không phải hubd → pid hubd thật → pid đã chết → xoá khoá →
// khoá rác) và đợi MÀN đổi chữ theo — máy chủ thật đọc, không `page.route`. Thư mục nhà thật không bị ghi một byte nào.
// Bộ đo độc lập đọc `/proc` ⟹ chỉ đo được trên Linux; hệ khác khai KHÔNG ĐO ĐƯỢC cho N1/N4.
import { chromium, webkit } from 'playwright-core';
import { spawn, spawnSync, execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync, unlinkSync, existsSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { resolve, dirname, isAbsolute, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const AQUI = dirname(fileURLToPath(import.meta.url));
const HUBA = resolve(process.argv[2] || resolve(AQUI, '../rust/target/debug/huba'));
const UI = resolve(AQUI, '../ui');
const SHOTS = resolve(AQUI, '../.tmp/ui-shots');
const CFG = process.env.HUB_CONFIG || `${homedir()}/huba/huba.config.json`;
const NHA = dirname(CFG);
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
const theoCfg = (p) => { const q = tuNha(p); return isAbsolute(q) ? q : resolve(NHA, q); };
const DB = theoCfg(cauHinh.db || 'data/huba.sqlite');

// ── phép đo ĐỘC LẬP ──
function doHubd() {
  const lock = resolve(NHA, 'data/hubd.lock');
  if (!existsSync(lock)) return { tt: 'khong_chay' };
  const pid = Number(readFileSync(lock, 'utf8').trim());
  if (!Number.isInteger(pid)) return { tt: 'chua_do' };
  if (!existsSync('/proc')) return null;
  if (!existsSync(`/proc/${pid}/comm`)) return { tt: 'khong_chay', pid };
  const ten = readFileSync(`/proc/${pid}/comm`, 'utf8').trim();
  return { tt: /^(hubd|hubad|.*-hubd)$/.test(ten) ? 'dang_chay' : 'khong_chay', pid, ten };
}
function envTep() {
  const out = {};
  for (const f of ['.env', 'huba.env']) { // huba.env đọc sau ⟹ thắng khi trùng khoá
    const p = resolve(NHA, f);
    if (!existsSync(p)) continue;
    for (const l of readFileSync(p, 'utf8').split('\n')) {
      const t = l.trim();
      if (!t || t.startsWith('#') || !t.includes('=')) continue;
      out[t.split('=')[0].replace(/^export\s+/, '').trim()] = t.slice(t.indexOf('=') + 1).trim().replace(/^["']|["']$/g, '');
    }
  }
  return out;
}
const ENV = envTep();
const coBien = (ten) => !!((process.env[ten] || ENV[ten] || '').trim());
const sql = (q) => execFileSync('sqlite3', ['-readonly', DB, q], { encoding: 'utf8' }).trim();
const so = (s) => Number(String(s).replace(/[^\d]/g, ''));

const dsSrv = [];
async function khoiDong(cfgFile = CFG, boBien = []) {
  const env = { ...process.env, HUB_CONFIG: cfgFile };
  for (const b of boBien) delete env[b];
  const srv = spawn(HUBA, ['ui', '--no-open', '--dir', UI], { stdio: ['ignore', 'pipe', 'pipe'], env });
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
const chu = async (page, id) => ((await page.locator(`[data-testid=${id}]`).textContent().catch(() => '')) || '').replace(/\s+/g, ' ').trim();

async function chayEngine(ten, tc) {
  const url = await khoiDong();
  let browser;
  try { browser = await tc.launch(); } catch (e) { kdd(`[${ten}]`, String(e.message).split('\n')[0]); return; }
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
  const page = await ctx.newPage();
  const loi = theoDoi(page);
  const P = (s) => `[${ten}] ${s}`;
  const nhan = [];
  page.on('response', async (r) => {
    if (!r.url().endsWith('/api/connections')) return;
    try { const t = await r.text(); const j = JSON.parse(t); if (j && j.data) nhan.push({ d: j.data, tho: t }); } catch { /* không phải JSON */ }
  });
  await page.goto(url);
  await page.getByRole('navigation').getByRole('link', { name: /Kết nối/ }).click();
  await page.locator('[data-testid=kn-hubd]').waitFor({ timeout: 30000 }).catch(() => {});
  const nav = (await page.getByRole('navigation').getByRole('link', { name: /Kết nối/ }).textContent()) || '';
  if (!nhan.length) { ca(P('N1 bấm menu ⟹ màn THẬT có dữ liệu'), false, 'màn không nhận được bản /api/connections nào'); await browser.close(); return; }
  const a = nhan[nhan.length - 1].d;

  // N1 hubd.
  const dl = doHubd();
  const ttChu = await chu(page, 'kn-hubd-tt');
  if (!dl) kdd(P('N1'), 'hệ này không có /proc — không có phép đo độc lập về pid');
  else {
    const mong = { dang_chay: 'Đang chạy', khong_chay: 'Không chạy', chua_do: 'Chưa đo được' }[dl.tt];
    ca(P('N1 bấm menu ⟹ màn THẬT; trạng thái hubd trên màn = đo độc lập (tệp khoá + /proc/<pid>/comm)'), !nav.includes('Sắp có') && ttChu.includes(mong) && (dl.tt !== 'dang_chay' || ttChu.includes('pid ' + dl.pid)) && a.hubd.trang_thai === dl.tt,
      `màn «${ttChu}» · độc lập ${dl.tt}${dl.pid ? ' pid ' + dl.pid : ''}${dl.ten ? ' (' + dl.ten + ')' : ''}`);
  }

  // N2 Telegram: tên biến + có/thiếu.
  const tk = await chu(page, 'kn-tg-token'), ch = await chu(page, 'kn-tg-chat');
  const tenTk = (cauHinh.confirm && cauHinh.confirm.bot_token_env) || a.telegram.token.bien;
  const tenCh = (cauHinh.confirm && cauHinh.confirm.chat_id_env) || a.telegram.chat.bien;
  ca(P('N2 Telegram: TÊN biến token/chat đúng cấu hình; «có/thiếu» = đo độc lập (môi trường + huba.env)'),
    tk.includes(tenTk) && ch.includes(tenCh) && tk.includes(coBien(tenTk) ? 'có' : 'thiếu') && ch.includes(coBien(tenCh) ? 'có' : 'thiếu') && a.telegram.token.co === coBien(tenTk) && a.telegram.chat.co === coBien(tenCh),
    `token ${tenTk}: ${coBien(tenTk) ? 'có' : 'thiếu'} · chat ${tenCh}: ${coBien(tenCh) ? 'có' : 'thiếu'}`);

  // N3 chiều nhận: sqlite3 (chỉ đọc).
  let dbN = null;
  try { const [n, ck, gn] = sql("SELECT count(*), coalesce(sum(buoc IN ('nhan','chay')),0), coalesce(max(nhan_luc),'') FROM tin_den").split('|'); dbN = { n: Number(n), ck: Number(ck), gn }; } catch (e) { kdd(P('N3'), 'sqlite3 không đọc được ' + DB + ': ' + String(e.message).split('\n')[0]); }
  if (dbN) {
    const nh = await chu(page, 'kn-tg-nhan');
    const khop = nhan.some((x) => x.d.telegram.nhan.doc_duoc && x.d.telegram.nhan.tong === dbN.n && x.d.telegram.nhan.chua_khep === dbN.ck && (x.d.telegram.nhan.gan_nhat || '') === dbN.gn);
    ca(P('N3 chiều nhận: số tin · tin chưa chạy xong · mốc gần nhất = sqlite3 (chỉ đọc), và màn hiện đúng số ấy'), khop && (dbN.n === 0 ? nh.includes('chưa nhận tin nào') : so(await chu(page, 'kn-tg-nhan-tong')) === dbN.n && so(await chu(page, 'kn-tg-nhan-cho')) === dbN.ck), `màn «${nh.slice(0, 90)}» · sqlite3 ${dbN.n}/${dbN.ck}/${dbN.gn}`);
  }

  // N4 MCP: môi trường của hubd đang chạy.
  if (!dl || dl.tt !== 'dang_chay') kdd(P('N4'), 'hubd không chạy (hoặc không có /proc) — không có môi trường để đo độc lập');
  else {
    // Môi trường lúc khởi động của hubd thắng; vắng ở đó thì tới huba.env/.env (hubd nạp bằng set_var nên KHÔNG hiện trong environ).
    let duong = '', nguon = 'moi_truong';
    try {
      const muc = readFileSync(`/proc/${dl.pid}/environ`, 'utf8').split('\0').find((x) => x.startsWith('HUBA_MCP_PROJECT_AGENT='));
      if (muc !== undefined) duong = muc.split('=').slice(1).join('=');
      else { duong = ENV.HUBA_MCP_PROJECT_AGENT || ''; nguon = 'tep_env'; }
    } catch (e) { duong = null; }
    if (duong === null) kdd(P('N4'), 'không đọc được /proc/' + dl.pid + '/environ');
    else {
      const mong = !duong ? 'Chưa khai' : existsSync(duong) ? 'Có' : 'Thiếu tệp';
      const mc = await chu(page, 'kn-mcp-tt');
      const ng = await chu(page, 'kn-mcp-bien');
      ca(P('N4 MCP project-agent: trạng thái + đường binary + nguồn = đo độc lập (environ của hubd đang chạy, rồi huba.env)'), mc.includes(mong) && (!duong || ((await chu(page, 'kn-mcp-duong')) === duong && ng.includes(nguon === 'tep_env' ? 'huba.env' : 'môi trường của hubd'))), `màn «${mc}» · độc lập ${mong} ${duong} (${nguon})`);
    }
  }

  // N5 không GIÁ TRỊ bí mật nào trong JSON máy chủ trả hay trong trang.
  const bm = Object.entries(ENV).filter(([k, v]) => /TOKEN|KEY|SECRET|PASS/i.test(k) && v.length >= 8);
  if (!bm.length) kdd(P('N5'), 'huba.env không có biến bí mật nào để dò');
  else {
    const html = await page.content();
    const ro = bm.filter(([, v]) => nhan.some((x) => x.tho.includes(v)) || html.includes(v)).map(([k]) => k);
    ca(P('N5 /api/connections và trang KHÔNG chứa giá trị bí mật nào của huba.env'), ro.length === 0 && nhan[0].tho.includes('"bien"'), `dò ${bm.length} biến (${bm.map(([k]) => k).join(', ')})${ro.length ? ' · RÒ: ' + ro.join(', ') : ''}`);
  }

  // N6 (K7.8) bấm «Kiểm kết nối Telegram» — getMe THẬT.
  if (process.env.E2E_CO_MANG !== '1') console.log(P('BỎ QUA CÓ KHAI BÁO N6 — bấm «Kiểm kết nối Telegram» gọi getMe thật ra mạng: CHƯA nghiệm thu ở lượt này (đặt E2E_CO_MANG=1 hoặc chủ máy bấm)'));
  else {
    await page.locator('[data-testid=kn-kiem]').click();
    await page.locator('[data-testid=kn-kiem-kq]').waitFor({ timeout: 40000 }).catch(() => {});
    const kq = await chu(page, 'kn-kiem-kq');
    const ok = await page.locator('[data-testid=kn-kiem-kq]').getAttribute('data-ok').catch(() => null);
    // Kết cục đúng phụ thuộc cấu hình thật: đủ token + mạng ⟹ ✓ kèm tên bot; thiếu token ⟹ ✕ nêu TÊN biến thiếu.
    const duToken = coBien(tenTk) && coBien(tenCh) && a.telegram.bat;
    if (duToken && ok !== '1' && /getMe hỏng|HTTP client/.test(kq)) kdd(P('N6'), 'không ra được mạng tới Telegram: ' + kq.slice(0, 120));
    else ca(P('N6 «Kiểm kết nối Telegram» ⟹ câu trả lời THẬT của getMe (đủ token ⟹ ✓ + tên bot; thiếu ⟹ ✕ nêu biến thiếu), nút bật lại'),
      !!kq && (duToken ? ok === '1' && kq.includes('✓') : ok === '0' && kq.includes('✕')) && !(await page.locator('[data-testid=kn-kiem]').isDisabled()) && !bm.some(([, v]) => kq.includes(v)), kq.slice(0, 140));
  }

  await page.screenshot({ path: `${SHOTS}/${ten}-k7-ket-noi.png`, fullPage: true });
  ca(P('N7 0 lỗi console / trang trên dữ liệu thật'), loi.length === 0, loi.slice(0, 3).join(' | '));
  const hep = await ctx.newPage();
  await hep.setViewportSize({ width: 390, height: 844 });
  await hep.goto(url.split('?')[0] + '#connections');
  await hep.locator('[data-testid=kn-hubd]').waitFor({ timeout: 30000 }).catch(() => {});
  const tran = await hep.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  await hep.screenshot({ path: `${SHOTS}/${ten}-k7-ket-noi-390.png`, fullPage: true });
  ca(P('N8 ở 390 px trang không tràn ngang'), tran <= 1 && (await hep.locator('[data-testid=kn-hubd]').count()) === 1, `tràn ${tran} px`);
  await hep.close();

  // ── ĐỐI CHỨNG GIẢ ──
  const now = Date.now();
  const iso = (ms) => new Date(ms).toISOString();
  const vo = (data, extra = {}) => ({ loading: false, error: null, ok_at_ms: now, now_ms: now, data, ...extra });
  const tot = { hubd: { trang_thai: 'dang_chay', pid: 4242, ten: 'hubd' }, telegram: { bat: true, token: { bien: 'HUB_TELEGRAM_BOT_TOKEN', co: true }, chat: { bien: 'HUB_TELEGRAM_CHAT_ID', co: true }, nhan: { doc_duoc: true, gan_nhat: iso(now - 120e3), tong: 12, chua_khep: 1 }, gui: { doc_duoc: true, gan_nhat: iso(now - 60e3) } }, mcp: { trang_thai: 'co', bien: 'HUBA_MCP_PROJECT_AGENT', duong: '/x/project-agent' }, khoa: '/x/data/hubd.lock' };
  const gia = async (data, kiem) => {
    const p2 = await ctx.newPage();
    await p2.route('**/api/connections', (r) => r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(vo(data)) }));
    if (kiem) await p2.route('**/api/connections/telegram/check', (r) => r.fulfill({ status: kiem.status, contentType: 'application/json', body: JSON.stringify(kiem.body) }));
    await p2.goto(url.split('?')[0] + '#connections');
    await p2.locator('[data-testid=kn-hubd]').waitFor({ timeout: 10000 }).catch(() => {});
    return p2;
  };
  let p2 = await gia({ ...tot, hubd: { trang_thai: 'khong_chay', pid: 77, ly_do: 'khoá trỏ pid 77, nhưng pid ấy nay là «bash» — pid đã được dùng lại, hubd không còn' } });
  ca(P('G1 hubd KHÔNG chạy ⟹ ghi «Không chạy» + nguyên văn lý do, và thẻ Telegram cảnh báo không ai đọc tin'), (await chu(p2, 'kn-hubd-tt')).includes('Không chạy') && (await chu(p2, 'kn-hubd-ly-do')).includes('pid đã được dùng lại') && (await p2.locator('[data-testid=kn-tg-khong-hubd]').count()) === 1);
  const coChu = await p2.evaluate(() => [...document.querySelectorAll('#kn-root p, #kn-root dt, #kn-root dd, #kn-root small, #kn-root button, #kn-root .notice')].map((e) => parseFloat(getComputedStyle(e).fontSize)).sort((x, y) => x - y)[0]);
  ca(P('G1b mọi dòng chữ của màn (kể cả câu cảnh báo, chú thích) ≥ 11 px — cảnh báo không được in cỡ chú thích biểu đồ'), coChu >= 11, `cỡ nhỏ nhất ${coChu} px`);
  await p2.screenshot({ path: `${SHOTS}/${ten}-k7-ket-noi-g1-khong-chay.png`, fullPage: true });
  await p2.close();

  p2 = await gia({ ...tot, hubd: { trang_thai: 'chua_do', ly_do: 'không đọc được tệp khoá: Permission denied' }, mcp: { trang_thai: 'chua_do', bien: 'HUBA_MCP_PROJECT_AGENT', ly_do: 'hubd không chạy nên không có môi trường nào để đọc' } });
  const g2 = await chu(p2, 'kn-hubd-tt');
  ca(P('G2 hubd CHƯA ĐO ĐƯỢC ⟹ ghi «Chưa đo được» (không phải «Không chạy», không phải «Đang chạy»); MCP cũng «Chưa đo được»'), g2.includes('Chưa đo được') && !g2.includes('Không chạy') && !g2.includes('Đang chạy') && (await chu(p2, 'kn-mcp-tt')).includes('Chưa đo được'), g2);
  await p2.close();

  p2 = await gia({ ...tot, telegram: { ...tot.telegram, token: { bien: 'HUB_TELEGRAM_BOT_TOKEN', co: false }, nhan: { doc_duoc: false, ly_do: 'không đọc được bảng tin_den: hỏng thử' }, gui: { doc_duoc: true, gan_nhat: null } } });
  const g3n = await chu(p2, 'kn-tg-nhan');
  ca(P('G3 thiếu token ⟹ «thiếu» + TÊN biến; chiều nhận không đọc được ⟹ «Chưa đo được» + lý do (không phải «chưa nhận tin nào»); chưa gửi lần nào ⟹ nói đúng thế'),
    (await chu(p2, 'kn-tg-token')).includes('thiếu') && (await chu(p2, 'kn-tg-token')).includes('HUB_TELEGRAM_BOT_TOKEN') && g3n.includes('Chưa đo được') && g3n.includes('hỏng thử') && !g3n.includes('chưa nhận tin nào') && (await chu(p2, 'kn-tg-gui')).includes('chưa ghi nhận lần gửi nào'), g3n);
  await p2.screenshot({ path: `${SHOTS}/${ten}-k7-ket-noi-g3-thieu.png`, fullPage: true });
  await p2.close();

  p2 = await gia(tot, { status: 200, body: { data: { ok: false, detail: 'token không dùng được: Unauthorized' } } });
  await p2.locator('[data-testid=kn-kiem]').click();
  await p2.locator('[data-testid=kn-kiem-kq]').waitFor({ timeout: 10000 }).catch(() => {});
  ca(P('G4 Telegram từ chối token ⟹ ✕ + nguyên văn câu của huba'), (await p2.locator('[data-testid=kn-kiem-kq]').getAttribute('data-ok').catch(() => null)) === '0' && (await chu(p2, 'kn-kiem-kq')).includes('token không dùng được: Unauthorized'));
  await p2.screenshot({ path: `${SHOTS}/${ten}-k7-ket-noi-g4-tu-choi.png`, fullPage: true });
  await p2.close();

  p2 = await gia(tot, { status: 503, body: { error: 'chưa cấu hình cửa kiểm Telegram' } });
  await p2.locator('[data-testid=kn-kiem]').click();
  await p2.locator('[data-testid=kn-kiem-kq]').waitFor({ timeout: 10000 }).catch(() => {});
  ca(P('G5 cửa kiểm lỗi (503) ⟹ ✕ + lời máy chủ, KHÔNG báo «nối được»'), (await p2.locator('[data-testid=kn-kiem-kq]').getAttribute('data-ok').catch(() => null)) === '0' && (await chu(p2, 'kn-kiem-kq')).includes('chưa cấu hình cửa kiểm Telegram'));
  await p2.close();

  const XSS = '<img src=x onerror="window.__xss=1"><script>window.__xss=2</script>';
  p2 = await gia({ ...tot, hubd: { trang_thai: 'khong_chay', ly_do: XSS }, mcp: { trang_thai: 'thieu_tep', bien: 'HUBA_MCP_PROJECT_AGENT', duong: XSS } });
  ca(P('G6 lý do / đường dẫn chứa <script>, <img onerror> ⟹ hiện thành CHỮ, không chạy'), (await chu(p2, 'kn-hubd-ly-do')).includes('<script>') && (await p2.evaluate(() => window.__xss)) === undefined && (await p2.locator('#kn-body img, #kn-body script').count()) === 0 && (await chu(p2, 'kn-mcp-tt')).includes('Thiếu tệp'));
  await p2.close();

  p2 = await gia({ ...tot, mcp: { ...tot.mcp, nguon: 'tep_env' } });
  const g7 = await chu(p2, 'kn-mcp-bien');
  ca(P('G7 biến MCP lấy từ huba.env ⟹ nói đúng nguồn là TỆP + phải khởi động lại hubd (không nói «môi trường của hubd đang chạy»)'), g7.includes('huba.env') && g7.includes('khởi động lại') && !g7.includes('môi trường của hubd đang chạy'), g7);
  await p2.close();

  await browser.close();
}

// ── S: tắt-bật THẬT trên bản sao thư mục nhà (máy chủ thật đọc tệp khoá thật của bản sao) ──
async function chayBanSao() {
  const P = (s) => `[bản sao] ${s}`;
  const dir = mkdtempSync(join(tmpdir(), 'huba-k77-'));
  const c = structuredClone(cauHinh);
  // Tài khoản trỏ sang thư mục tạm: màn này không đụng tới chúng, nhưng `huba ui` còn các luồng làm mới khác.
  for (const a of c.claude_accounts || []) { const d = join(dir, 'cfg-' + a.name); mkdirSync(d, { recursive: true }); a.config_dir = d; }
  const sao = join(dir, 'huba.config.json');
  writeFileSync(sao, JSON.stringify(c, null, 2));
  mkdirSync(join(dir, 'data'), { recursive: true });
  const lock = join(dir, 'data', 'hubd.lock');
  const tenTk = (c.confirm && c.confirm.bot_token_env) || 'HUB_TELEGRAM_BOT_TOKEN';
  const tenCh = (c.confirm && c.confirm.chat_id_env) || 'HUB_TELEGRAM_CHAT_ID';
  const dbSao = (() => { const q = tuNha(c.db || 'data/huba.sqlite'); return isAbsolute(q) ? q : resolve(dir, q); })();
  writeFileSync(lock, String(process.pid) + '\n'); // pid SỐNG nhưng là node, không phải hubd
  const url = await khoiDong(sao, [tenTk, tenCh]);
  let browser;
  try { browser = await chromium.launch(); } catch (e) { kdd(P('S'), String(e.message).split('\n')[0]); return; }
  const page = await (await browser.newContext({ viewport: { width: 1440, height: 1000 } })).newPage();
  const loi = theoDoi(page);
  await page.goto(url);
  await page.getByRole('navigation').getByRole('link', { name: /Kết nối/ }).click();
  await page.locator('[data-testid=kn-hubd]').waitFor({ timeout: 30000 }).catch(() => {});
  // Máy chủ đọc lại 15 s + màn hỏi lại 15 s ⟹ một lần đổi tệp tới được màn trong ≤ 30 s; đợi 45 s.
  const doi = (id, re) => page.waitForFunction(([i, r]) => new RegExp(r).test((document.querySelector(`[data-testid=${i}]`) || {}).textContent || ''), [id, re.source], { timeout: 45000 }).then(() => true, () => false);

  const s1 = await doi('kn-hubd-ly-do', /dùng lại/);
  ca(P('S1 khoá trỏ pid SỐNG của chương trình khác (node) ⟹ «Không chạy» + «pid đã được dùng lại», thẻ Telegram cảnh báo không ai đọc tin'), s1 && (await chu(page, 'kn-hubd-tt')).includes('Không chạy') && (await page.locator('[data-testid=kn-tg-khong-hubd]').count()) === 1, await chu(page, 'kn-hubd-ly-do'));
  const tk = await chu(page, 'kn-tg-token'), ch = await chu(page, 'kn-tg-chat');
  ca(P('S2 bản sao không có huba.env + bỏ biến khỏi môi trường ⟹ token và chat «thiếu» kèm TÊN biến (trạng thái thật, không giả)'), tk.includes('thiếu') && tk.includes(tenTk) && ch.includes('thiếu') && ch.includes(tenCh), `${tk.slice(0, 60)} | ${ch.slice(0, 60)}`);
  // Thư mục nhà TRẮNG = «hubd chưa từng chạy». ĐO 30/11: lệnh `huba` nào cũng `Db::open` (main.rs) ⟹ `huba ui` tự tạo tệp CSDL
  // với runs/cursors/spend, còn sổ `tin_den` chỉ hubd tạo. Đo độc lập bằng sqlite3 xem bản sao đang ở hình dạng nào.
  let bang = null;
  try { bang = existsSync(dbSao) ? execFileSync('sqlite3', ['-readonly', dbSao, "SELECT group_concat(name) FROM sqlite_master WHERE type='table'"], { encoding: 'utf8' }).trim().split(',') : []; } catch (e) { kdd(P('S3'), 'sqlite3 không đọc được bản sao CSDL: ' + String(e.message).split('\n')[0]); }
  if (bang && bang.includes('tin_den')) kdd(P('S3'), 'bản sao đã có sổ tin_den — không dựng được trạng thái «hubd chưa từng chạy»');
  else if (bang) {
    const nh = await chu(page, 'kn-tg-nhan'), gu = await chu(page, 'kn-tg-gui');
    ca(P('S3 thư mục nhà trắng (hubd chưa từng chạy, chưa có sổ tin_den) ⟹ chiều nhận «Chưa đo được» + «hubd chưa từng chạy» bằng LỜI (không «no such table», không «chưa nhận tin nào»); chiều gửi theo đúng bảng cursors có hay chưa; MCP «Chưa đo được» vì hubd không chạy'),
      nh.includes('Chưa đo được') && nh.includes('hubd chưa từng chạy') && !nh.includes('no such table') && !nh.includes('chưa nhận tin nào') && gu.includes(bang.includes('cursors') ? 'chưa ghi nhận lần gửi nào' : 'Chưa đo được') && (await chu(page, 'kn-mcp-tt')).includes('Chưa đo được'),
      `nhận «${nh.slice(0, 90)}» · gửi «${gu.slice(0, 40)}» · bảng của bản sao: ${bang.join(',') || '(chưa có tệp)'}`);
  }
  await page.screenshot({ path: `${SHOTS}/ban-sao-k7-ket-noi-s1.png`, fullPage: true });

  const that = doHubd();
  if (!that || that.tt !== 'dang_chay') kdd(P('S4'), 'hubd thật không chạy (hoặc không có /proc) — không có pid hubd sống để trỏ khoá vào');
  else {
    writeFileSync(lock, String(that.pid));
    const s4 = await doi('kn-hubd-tt', /Đang chạy/);
    const tt = await chu(page, 'kn-hubd-tt');
    ca(P('S4 đổi khoá sang pid hubd THẬT ⟹ màn tự chuyển «Đang chạy» + đúng pid, hết cảnh báo, MCP rời «Chưa đo được»'), s4 && tt.includes('pid ' + that.pid) && (await page.locator('[data-testid=kn-tg-khong-hubd]').count()) === 0 && !(await chu(page, 'kn-mcp-tt')).includes('Chưa đo được'), tt);
  }
  const chet = spawnSync('true').pid; // đã chạy xong và đã được thu ⟹ pid không còn
  writeFileSync(lock, String(chet));
  const s5 = await doi('kn-hubd-ly-do', /không còn/);
  ca(P('S5 đổi khoá sang pid ĐÃ CHẾT ⟹ màn tự chuyển «Không chạy» + lý do nêu đúng pid ấy'), s5 && (await chu(page, 'kn-hubd-tt')).includes('Không chạy') && (await chu(page, 'kn-hubd-ly-do')).includes(String(chet)), await chu(page, 'kn-hubd-ly-do'));
  writeFileSync(lock, 'không phải số');
  const s6 = await doi('kn-hubd-tt', /Chưa đo được/);
  ca(P('S6 khoá chứa rác ⟹ «Chưa đo được» (không đoán sống hay chết)'), s6 && !(await chu(page, 'kn-hubd-tt')).includes('Không chạy'), await chu(page, 'kn-hubd-ly-do'));
  unlinkSync(lock);
  const s7 = await doi('kn-hubd-ly-do', /không có tệp khoá/);
  ca(P('S7 xoá tệp khoá ⟹ «Không chạy» + «không có tệp khoá»'), s7 && (await chu(page, 'kn-hubd-tt')).includes('Không chạy'), await chu(page, 'kn-hubd-ly-do'));
  ca(P('S8 0 lỗi console / trang qua cả chuỗi tắt-bật'), loi.length === 0, loi.slice(0, 3).join(' | '));
  await browser.close();
}

await chayEngine('chromium', chromium);
await chayEngine('webkit', webkit);
await chayBanSao();
console.log(`MAU_SO=${soCa} HONG=${sai} KHONG_DO_DUOC=${khongDo}`);
process.exit(sai ? 1 : khongDo ? 2 : 0);
