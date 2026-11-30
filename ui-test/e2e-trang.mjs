// K6.5 — nút «Thêm tài khoản · đăng nhập…» bật trang `huba accounts` THẬT làm tiến trình con của `huba ui` THẬT; đo vòng đời.
// CHỈ ĐỌC cấu hình (chỉ mở trang, không bấm nút ghi nào trên trang ấy). Chromium.
//
// T1 bấm ⟹ có liên kết 127.0.0.1 kèm vé · T2 liên kết mở được trang thật, đủ số tài khoản của cấu hình · T3 bấm lại ⟹ trang
// CŨ bị dừng (cổng cũ từ chối kết nối) · T4 GIẾT `huba ui` ⟹ trang con tự thoát ≤ 3 giây (không mồ côi giữ cổng).
// Chạy: cd ui-test && node e2e-trang.mjs [đường tới huba]      Mã: 0 đạt · 1 hỏng · 2 KHÔNG ĐO ĐƯỢC
import { chromium } from 'playwright-core';
import { spawn } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { connect } from 'node:net';
import { resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const AQUI = dirname(fileURLToPath(import.meta.url));
const HUBA = resolve(process.argv[2] || resolve(AQUI, '../rust/target/debug/huba'));
const UI = resolve(AQUI, '../ui');
const CFG = process.env.HUB_CONFIG || `${homedir()}/huba/huba.config.json`;
let sai = 0, soCa = 0;
function ca(ten, ok, ct = '') { soCa++; if (!ok) sai++; console.log(`${ok ? 'ĐẠT ' : 'HỎNG'} ${ten}${ct ? ' — ' + ct : ''}`); }
const soCfg = (JSON.parse(readFileSync(CFG, 'utf8')).claude_accounts || []).length;
const congMo = (port) => new Promise((ok) => { const s = connect(port, '127.0.0.1'); s.on('connect', () => { s.destroy(); ok(true); }); s.on('error', () => ok(false)); });
const cong = (u) => Number(/:(\d+)\//.exec(u)?.[1] || 0);

const srv = spawn(HUBA, ['ui', '--no-open', '--dir', UI], { stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, HUB_CONFIG: CFG } });
let out = '';
srv.stdout.on('data', (d) => (out += d));
srv.stderr.on('data', (d) => (out += d));
let url = null;
for (let i = 0; i < 100 && !url; i++) { const m = /http:\/\/127\.0\.0\.1:\d+\/\?t=[0-9a-f]+/.exec(out); if (m) url = m[0]; else await new Promise((r) => setTimeout(r, 100)); }
if (!url) { console.log('KHÔNG ĐO ĐƯỢC: không thấy URL của huba ui'); process.exit(2); }

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
const page = await ctx.newPage();
await page.goto(url);
await page.getByRole('navigation').getByRole('link', { name: /Tài khoản & model/ }).click();
await page.locator('[data-testid=ac-row]').first().waitFor({ timeout: 30000 }).catch(() => {});

await page.locator('[data-testid=ac-mo-trang]').click();
await page.locator('[data-testid=ac-trang-link]').waitFor({ timeout: 20000 }).catch(() => {});
const u1 = (await page.locator('[data-testid=ac-trang-link]').getAttribute('href').catch(() => '')) || '';
ca('T1 bấm nút ⟹ có liên kết 127.0.0.1 kèm vé', /^http:\/\/127\.0\.0\.1:\d+\/\?t=\w+/.test(u1), u1.replace(/t=\w+/, 't=…'));

const [p2] = await Promise.all([ctx.waitForEvent('page', { timeout: 10000 }).catch(() => null), page.locator('[data-testid=ac-trang-link]').click()]);
let hang = -1, tieuDe = '';
if (p2) {
  await p2.waitForLoadState().catch(() => {});
  tieuDe = (await p2.locator('h1').first().textContent().catch(() => '')) || '';
  hang = await p2.locator('tbody tr').count().catch(() => -1);
}
ca('T2 liên kết mở trang `huba accounts` THẬT, đủ số tài khoản của cấu hình', tieuDe.includes('tài khoản') && hang === soCfg, `«${tieuDe.trim()}» · ${hang} hàng / cấu hình ${soCfg}`);

await page.locator('[data-testid=ac-mo-trang]').click();
await page.waitForFunction((cu) => { const a = document.querySelector('[data-testid=ac-trang-link]'); return a && a.getAttribute('href') !== cu; }, u1, { timeout: 20000 }).catch(() => {});
const u2 = (await page.locator('[data-testid=ac-trang-link]').getAttribute('href').catch(() => '')) || '';
await new Promise((r) => setTimeout(r, 500));
ca('T3 bấm lại ⟹ trang MỚI mở, trang CŨ bị dừng (cổng cũ từ chối)', u2 !== u1 && (await congMo(cong(u2))) && !(await congMo(cong(u1))), `cũ :${cong(u1)} · mới :${cong(u2)}`);

srv.kill('SIGKILL');
let conMo = true;
for (let i = 0; i < 15 && conMo; i++) { await new Promise((r) => setTimeout(r, 200)); conMo = await congMo(cong(u2)); }
ca('T4 GIẾT huba ui ⟹ trang con tự thoát ≤ 3 giây (không mồ côi giữ cổng)', !conMo, `cổng :${cong(u2)} ${conMo ? 'VẪN MỞ' : 'đã đóng'}`);
await browser.close();
console.log(`MAU_SO=${soCa} HONG=${sai}`);
process.exit(sai ? 1 : 0);
