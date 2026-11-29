// K6.2 — nghiệm thu màn «Tài khoản & model» bằng TRÌNH DUYỆT THẬT (Chromium + WebKit) trên `huba ui` THẬT, cấu hình THẬT.
//
// Chạy:  cd ui-test && node e2e-tai-khoan.mjs [đường tới huba]      Mã: 0 đạt · 1 hỏng · 2 KHÔNG ĐO ĐƯỢC
//
// Phân loại (CLAUDE.md §12): A1–A5 bấm menu/ô tìm thật trên dữ liệu thật; số trên màn so với lần đọc ĐỘC LẬP `huba.config.json`
// (đường HUB_CONFIG hoặc ~/huba/huba.config.json) và với `/api/sessions`. A6–A8 là ĐỐI CHỨNG GIẢ qua `page.route`
// (ép hạn mức cũ / không đo được / lỗi máy chủ) — không phải nghiệm thu dữ liệu.
import { chromium, webkit } from 'playwright-core';
import { spawn } from 'node:child_process';
import { mkdirSync, readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const AQUI = dirname(fileURLToPath(import.meta.url));
const HUBA = resolve(process.argv[2] || resolve(AQUI, '../rust/target/debug/huba'));
const UI = resolve(AQUI, '../ui');
const SHOTS = resolve(AQUI, '../.tmp/ui-shots');
const CFG = process.env.HUB_CONFIG || `${homedir()}/huba/huba.config.json`;
mkdirSync(SHOTS, { recursive: true });

let sai = 0, khongDo = 0, soCa = 0;
function ca(ten, ok, ct = '') { soCa++; if (!ok) sai++; console.log(`${ok ? 'ĐẠT ' : 'HỎNG'} ${ten}${ct ? ' — ' + ct : ''}`); }

let cauHinh;
try { cauHinh = JSON.parse(readFileSync(CFG, 'utf8')); } catch (e) {
  console.log('KHÔNG ĐO ĐƯỢC: không đọc được cấu hình ' + CFG + ' — ' + e.message);
  process.exit(2);
}
const dsCfg = cauHinh.claude_accounts || [];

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

async function chayEngine(ten, tc) {
  const url = await khoiDong();
  let browser;
  try { browser = await tc.launch(); } catch (e) { khongDo++; console.log(`KHÔNG ĐO ĐƯỢC [${ten}]: ${String(e.message).split('\n')[0]}`); return; }
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
  const page = await ctx.newPage();
  const loi = theoDoi(page);
  const P = (s) => `[${ten}] ${s}`;
  await page.goto(url);
  await page.getByRole('navigation').getByRole('link', { name: /Tài khoản & model/ }).click();
  await page.locator('[data-testid=ac-row]').first().waitFor({ timeout: 30000 }).catch(() => {});

  const hang = await page.locator('[data-testid=ac-row]').count();
  const nav = (await page.getByRole('navigation').getByRole('link', { name: /Tài khoản & model/ }).textContent()) || '';
  ca(P('A1 bấm menu ⟹ màn THẬT; số hàng = số tài khoản trong huba.config.json (đọc độc lập)'), !nav.includes('Sắp có') && hang === dsCfg.length && hang > 0, `màn ${hang} · cấu hình ${dsCfg.length}`);
  const khoaMan = await page.locator('[data-testid=ac-khoa]').count();
  const khoaCfg = dsCfg.filter((a) => a.locked).length;
  ca(P('A2 số tài khoản «🔒 khoá» = cấu hình'), khoaMan === khoaCfg, `màn ${khoaMan} · cấu hình ${khoaCfg}`);
  const ten1 = await page.locator('[data-testid=ac-row]').evaluateAll((rs) => rs.map((r) => r.dataset.name));
  ca(P('A2b tên từng hàng khớp cấu hình (cùng tập)'), JSON.stringify([...ten1].sort()) === JSON.stringify(dsCfg.map((a) => a.name).sort()));
  const stt = await page.locator('[data-testid=ac-row] td:first-child').allTextContents();
  ca(P('A3 STT liên tục từ 1'), stt.every((v, i) => Number(v) === i + 1), stt.join(','));

  // A4 phiên đang chạy theo tài khoản = đếm từ /api/sessions. CHỜ danh sách phiên có thật (lần đầu ~5 s) rồi nạp lại màn —
  // so «0 = 0» khi máy chủ chưa đọc xong là phép đo MÙ (đo 30/11: WebKit từng đạt với danh sách rỗng).
  let ses = null;
  for (let i = 0; i < 60 && !ses; i++) {
    ses = await page.evaluate(async () => (await (await fetch('/api/sessions')).json()).data?.sessions || null);
    if (!ses) await page.waitForTimeout(1000);
  }
  if (!ses) { khongDo++; console.log(P('KHÔNG ĐO ĐƯỢC A4: /api/sessions chưa có dữ liệu sau 60 giây')); ses = []; }
  await page.reload();
  await page.locator('[data-testid=ac-phien]:not([data-chua])').first().waitFor({ timeout: 30000 }).catch(() => {});
  const dem = {};
  for (const s of ses) if (s.account) dem[s.account] = (dem[s.account] || 0) + 1;
  const manPhien = await page.locator('[data-testid=ac-row]').evaluateAll((rs) => Object.fromEntries(rs.map((r) => [r.dataset.name, Number(r.querySelector('[data-testid=ac-phien]').textContent)])));
  const lech = Object.entries(manPhien).filter(([k, v]) => Math.abs(v - (dem[k] || 0)) > 1);
  const chuaDoc = await page.locator('[data-testid=ac-phien][data-chua]').count();
  ca(P('A4 «Phiên đang chạy» mỗi tài khoản = đếm từ /api/sessions (±1: phiên mở/đóng giữa hai lần đọc)'), lech.length === 0 && chuaDoc === 0 && ses.length > 0, (lech.length ? JSON.stringify(lech) : JSON.stringify(dem)) + ` · ${ses.length} phiên`);

  // A5 tìm.
  const mot = dsCfg.find((a) => a.cli === 'opencode') || dsCfg[0];
  await page.fill('#ac-q', mot.name === 'acc1' ? 'acc1' : mot.name);
  const khop = await page.locator('[data-testid=ac-row]').evaluateAll((rs) => rs.map((r) => r.dataset.name));
  ca(P(`A5 tìm «${mot.name}» ⟹ chỉ còn hàng chứa chữ ấy`), khop.length >= 1 && khop.every((n) => n.includes(mot.name)) && khop.includes(mot.name), khop.join(','));
  await page.fill('#ac-q', 'zzz-khong-co');
  ca(P('A5b từ khoá vô nghĩa ⟹ «không có tài khoản khớp»'), (await page.locator('[data-testid=ac-no-match]').count()) === 1);
  await page.fill('#ac-q', '');
  await page.screenshot({ path: `${SHOTS}/${ten}-k6-tai-khoan.png`, fullPage: true });
  ca(P('A9 0 lỗi console / trang trên dữ liệu thật'), loi.length === 0, loi.slice(0, 3).join(' | '));

  // ── ĐỐI CHỨNG GIẢ ──
  const api = await page.evaluate(async () => (await (await fetch('/api/accounts')).json()).data);
  const now = Date.now();
  const iso = (ms) => new Date(ms).toISOString();
  const acc = (name, quota) => ({ ...api.accounts[0], name, cli: 'claude', locked: false, quota });
  const gia = async (body) => {
    const p2 = await ctx.newPage();
    await p2.route('**/api/accounts', (r) => r.fulfill({ status: body === 500 ? 500 : 200, contentType: 'application/json', body: body === 500 ? 'x' : JSON.stringify(body) }));
    await p2.goto(url.split('?')[0] + '#accounts');
    await p2.waitForTimeout(800);
    return p2;
  };
  let p2 = await gia({ loading: false, error: null, ok_at_ms: now, now_ms: now, data: { accounts: [
    acc('moi', { week_pct: 40, week_resets_at: iso(now + 3 * 86400e3), hour5_pct: 5, hour5_resets_at: iso(now + 3600e3), fetched_at_ms: now - 60e3 }),
    acc('cu', { week_pct: 40, week_resets_at: iso(now + 3600e3), hour5_pct: 5, hour5_resets_at: iso(now + 600e3), fetched_at_ms: now - 2 * 86400e3 }),
    acc('khong-moc', { week_pct: 72, week_resets_at: iso(now + 86400e3), hour5_pct: 0, hour5_resets_at: null, fetched_at_ms: now - 16 * 3600e3 }),
    acc('chua', { week_pct: null, week_resets_at: null, hour5_pct: null, hour5_resets_at: null, fetched_at_ms: null, why_unknown: 'chưa có sổ' }),
  ] } });
  const o = async (n, sel) => p2.locator(`[data-testid=ac-row][data-name="${n}"] ${sel}`).count();
  ca(P('A6 hạn mức đọc 1 phút trước, còn 3 ngày mới đặt lại ⟹ KHÔNG gắn «cũ»'), (await o('moi', '[data-q=cu]')) === 0 && ((await p2.locator('[data-testid=ac-row][data-name="moi"]').textContent()) || '').includes('40 %'));
  ca(P('A6b đọc 2 ngày trước mà 1 giờ nữa đã đặt lại ⟹ gắn «cũ» (số chết)'), (await o('cu', '[data-q=cu]')) >= 1);
  ca(P('A6c 5 giờ KHÔNG có mốc đặt lại, đọc 16 giờ trước ⟹ gắn «cũ» (quá một cửa sổ)'), (await o('khong-moc', '[data-q=cu]')) >= 1);
  ca(P('A6d cột Token 7 ngày không bị cắt: bảng vừa khung ở 1440 px'), await p2.evaluate(() => { const w = document.querySelector('.table-wrap'); return w && w.scrollWidth <= w.clientWidth + 1; }));
  const tChua = (await p2.locator('[data-testid=ac-row][data-name="chua"]').textContent()) || '';
  ca(P('A7 không có số ⟹ «chưa đo được», KHÔNG «0 %»'), (await o('chua', '[data-q=khong-do]')) >= 1 && !tChua.includes('0 %'), tChua.slice(0, 80));
  // A7b danh sách phiên CHƯA đọc được ⟹ ô «Phiên đang chạy» nói «chưa đọc», không phải 0.
  await p2.close();
  p2 = await ctx.newPage();
  await p2.route('**/api/sessions', (r) => r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ loading: true, error: null, ok_at_ms: null, now_ms: now, data: null }) }));
  await p2.goto(url.split('?')[0] + '#accounts');
  await p2.locator('[data-testid=ac-row]').first().waitFor({ timeout: 30000 }).catch(() => {});
  // Chấm CHỮ người dùng thấy, không chấm thuộc tính data-* (thuộc tính có thể đúng trong khi chữ đã thành «0» — đo 30/11).
  const oPhien = (await p2.locator('[data-testid=ac-phien]').allTextContents()).map((t) => t.trim());
  const chua = oPhien.filter((t) => t === 'chưa đọc').length;
  ca(P('A7b danh sách phiên chưa đọc xong ⟹ «chưa đọc», KHÔNG đếm thành 0'), oPhien.length > 0 && chua === oPhien.length, oPhien.slice(0, 4).join('|'));
  await p2.close();
  p2 = await gia(500);
  const tLoi = (await p2.locator('#ac-root').textContent()) || '';
  ca(P('A8 máy chủ lỗi ⟹ báo lỗi, KHÔNG hiện «0 tài khoản»'), (await p2.locator('[data-testid=ac-notice]').count()) === 1 && (await p2.locator('[data-testid=ac-row]').count()) === 0 && !/\b0 \/ 0\b/.test(tLoi), tLoi.slice(0, 80));
  await p2.close();

  await page.setViewportSize({ width: 390, height: 844 });
  await page.waitForTimeout(300);
  const tran = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  ca(P('A10 màn 390 px: trang không tràn ngang (bảng cuộn trong khung)'), tran <= 1, `tràn ${tran}px`);
  await browser.close();
}

await chayEngine('chromium', chromium);
await chayEngine('webkit', webkit);
console.log(`MAU_SO=${soCa} HONG=${sai} KHONG_DO=${khongDo}`);
process.exit(soCa === 0 || khongDo >= 2 ? 2 : sai ? 1 : 0);
