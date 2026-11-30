// Nghiệm thu TỔNG bằng mắt: `huba ui` THẬT + cấu hình THẬT + dữ liệu THẬT, Chromium, đi qua MỌI màn bằng menu (không goto
// từng URL), hai cỡ (1440 · 390), chụp ảnh từng màn, gom lỗi console/trang/yêu cầu. CHỈ ĐỌC — không bấm nút ghi nào.
//
// Chạy: cd ui-test && node nghiem-thu-tong.mjs [đường tới huba]   Mã: 0 không lỗi · 1 có lỗi · 2 không đo được
import { chromium } from 'playwright-core';
import { spawn } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const AQUI = dirname(fileURLToPath(import.meta.url));
const HUBA = resolve(process.argv[2] || resolve(AQUI, '../rust/target/debug/huba'));
const UI = resolve(AQUI, '../ui');
const SHOTS = resolve(AQUI, '../.tmp/nghiem-thu');
mkdirSync(SHOTS, { recursive: true });

const srv = spawn(HUBA, ['ui', '--no-open', '--dir', UI], { stdio: ['ignore', 'pipe', 'pipe'] });
process.on('exit', () => { try { srv.kill(); } catch {} });
let out = '';
srv.stdout.on('data', (d) => (out += d));
srv.stderr.on('data', (d) => (out += d));
let url = null;
for (let i = 0; i < 100 && !url; i++) { const m = /http:\/\/127\.0\.0\.1:\d+\/\?t=[0-9a-f]+/.exec(out); if (m) url = m[0]; else await new Promise((r) => setTimeout(r, 100)); }
if (!url) { console.log('KHÔNG ĐO ĐƯỢC: không thấy URL\n' + out.slice(0, 300)); process.exit(2); }

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
const page = await ctx.newPage();
const loi = [];
page.on('console', (m) => { if (m.type() === 'error') loi.push(`[${page.url().split('#')[1] || ''}] console: ${m.text()}`); });
page.on('pageerror', (e) => loi.push(`pageerror: ${e.message}`));
page.on('requestfailed', (r) => loi.push(`requestfailed: ${r.url()} ${r.failure()?.errorText || ''}`));
page.on('response', (r) => { if (r.status() >= 400) loi.push(`HTTP ${r.status()} ${r.url()}`); });

await page.goto(url);
const nav = (ten) => page.getByRole('navigation').getByRole('link', { name: ten });
// state 'attached': sự kiện đầu của Chat có thể nằm trong ô bước đang THU GỌN (ẩn) — chờ «hiện» thì báo THIẾU oan (đo 30/11).
const cho = async (sel, ms = 60000) => page.locator(sel).first().waitFor({ timeout: ms, state: 'attached' }).then(() => true).catch(() => false);
const ket = [];
async function man(ten, sel, chup) {
  const ok = await cho(sel);
  await page.waitForTimeout(800);
  await page.screenshot({ path: `${SHOTS}/${chup}.png`, fullPage: true });
  ket.push(`${ok ? 'CÓ' : 'THIẾU'} ${ten} (${sel})`);
}

for (const [w, h, cu] of [[1440, 1000, 'rong'], [390, 844, 'hep']]) {
  await page.setViewportSize({ width: w, height: h });
  await nav(/^Phiên$/).click();
  await man(`Phiên ${cu}`, '[data-testid=row]', `1-phien-${cu}`);
  const ten = await page.locator('[data-testid=open-chat]').first().textContent().catch(() => '');
  await page.locator('[data-testid=open-chat]').first().click().catch(() => {});
  await man(`Chat «${(ten || '').trim().slice(0, 30)}» ${cu}`, '[data-testid=ev], [data-testid=chat-empty]', `2-chat-${cu}`);
  await nav(/Báo cáo token/).click();
  await man(`Báo cáo token ${cu}`, '[data-testid=rp-k-tong]', `3-bao-cao-${cu}`);
  await page.getByRole('tab', { name: 'Theo phiên' }).click();
  await man(`Báo cáo · Theo phiên ${cu}`, '[data-testid=rp-row]', `4-bao-cao-phien-${cu}`);
  await page.getByRole('tab', { name: 'Nguồn dữ liệu' }).click();
  await man(`Báo cáo · Nguồn ${cu}`, '[data-testid=rp-nguon] dl', `5-bao-cao-nguon-${cu}`);
  await page.getByRole('tab', { name: 'Tổng quan' }).click();
  await nav(/Tài khoản & model/).click();
  await man(`Tài khoản & model ${cu}`, '[data-testid=ac-row]', `6-tai-khoan-${cu}`);
  // 30/11: ba màn dưới đây đã THẬT từ K7.2 · K7.5 · K7.9, mà bài này vẫn đòi «Hoạt động (sắp có)» ⟹ đỏ từ 03ec48e, không ai chạy lại.
  await nav(/Hoạt động/).click();
  await man(`Hoạt động ${cu}`, '[data-testid=hd-row]', `7-hoat-dong-${cu}`);
  await nav(/Dự án/).click();
  await man(`Dự án ${cu}`, '[data-testid=da-row]', `8-du-an-${cu}`);
  await nav(/Kết nối/).click();
  await man(`Kết nối ${cu}`, '[data-testid=kn-hubd-tt]', `9-ket-noi-${cu}`);
  await nav(/Cài đặt/).click();
  await man(`Cài đặt (sắp có) ${cu}`, '[data-testid=coming]', `10-sap-co-${cu}`);
  const tran = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  ket.push(`tràn ngang ở ${cu}: ${tran}px`);
}
for (const k of ket) console.log(k);
console.log(`LOI=${loi.length}`);
for (const l of loi.slice(0, 20)) console.log('  ' + l);
console.log('ANH=' + SHOTS);
await browser.close();
process.exit(loi.length || ket.some((k) => k.startsWith('THIẾU')) ? 1 : 0);
