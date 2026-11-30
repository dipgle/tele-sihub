// K6.3 — khoá / mở khoá tài khoản từ màn «Tài khoản & model», trình duyệt THẬT (Chromium + WebKit), máy chủ `huba ui` THẬT,
// ghi THẬT vào một BẢN SAO của cấu hình (HUB_CONFIG trỏ sang thư mục tạm).
//
// Khai báo đi tắt (CLAUDE.md §12, ngoại lệ ④ thao tác quản trị): KHÔNG ghi vào cấu hình đang chạy của hubd — khoá nhầm tài khoản
// đang dùng làm hubd thôi mở phiên trên nó. Bù: cùng mã, cùng cửa ghi `accounts::set_locked`, chỉ khác đường tệp; và đo SHA-256
// của cấu hình THẬT trước/sau để chứng minh không đụng tới.
//
// Chạy: cd ui-test && node e2e-khoa.mjs [đường tới huba]      Mã: 0 đạt · 1 hỏng · 2 KHÔNG ĐO ĐƯỢC
import { chromium, webkit } from 'playwright-core';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdtempSync, readFileSync, writeFileSync, copyFileSync, existsSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { resolve, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const AQUI = dirname(fileURLToPath(import.meta.url));
const HUBA = resolve(process.argv[2] || resolve(AQUI, '../rust/target/debug/huba'));
const UI = resolve(AQUI, '../ui');
const THAT = process.env.HUB_CONFIG || `${homedir()}/huba/huba.config.json`;
const sha = (p) => createHash('sha256').update(readFileSync(p)).digest('hex');

let sai = 0, khongDo = 0, soCa = 0;
function ca(ten, ok, ct = '') { soCa++; if (!ok) sai++; console.log(`${ok ? 'ĐẠT ' : 'HỎNG'} ${ten}${ct ? ' — ' + ct : ''}`); }
if (!existsSync(THAT)) { console.log('KHÔNG ĐO ĐƯỢC: không có cấu hình ' + THAT); process.exit(2); }
const shaThatTruoc = sha(THAT);

const dsSrv = [];
async function khoiDong(cfgFile) {
  const srv = spawn(HUBA, ['ui', '--no-open', '--dir', UI], { stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, HUB_CONFIG: cfgFile } });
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

// So theo NỘI DUNG, không theo thứ tự khoá: `config::save` ghi khoá theo thứ tự của struct (đo 30/11: e2e-model M2 từng đỏ
// OAN — phần khác chỉ đúng model + effort, nhưng chuỗi JSON khác thứ tự).
const chuan = (v) => JSON.stringify(v, (k, x) => (x && typeof x === 'object' && !Array.isArray(x) ? Object.fromEntries(Object.entries(x).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) : x));
const docCfg = (p) => JSON.parse(readFileSync(p, 'utf8'));
/** Hai cấu hình giống hệt nhau trừ đúng trường `locked` của tài khoản `ten`. */
function chiKhacKhoa(a, b, ten) {
  const x = structuredClone(a), y = structuredClone(b);
  for (const o of [x, y]) for (const r of o.claude_accounts || []) if (r.name === ten) delete r.locked;
  return chuan(x) === chuan(y);
}

async function chayEngine(ten, tc) {
  const dir = mkdtempSync(join(tmpdir(), 'huba-k63-'));
  const sao = join(dir, 'huba.config.json');
  copyFileSync(THAT, sao);
  const env = join(dirname(THAT), 'huba.env');
  if (existsSync(env)) copyFileSync(env, join(dir, 'huba.env'));
  const goc = docCfg(sao);
  const mo = (goc.claude_accounts || []).find((a) => !a.locked);
  if (!mo) { khongDo++; console.log(`KHÔNG ĐO ĐƯỢC [${ten}]: cấu hình không có tài khoản nào đang mở để thử khoá`); return; }
  const url = await khoiDong(sao);
  let browser;
  try { browser = await tc.launch(); } catch (e) { khongDo++; console.log(`KHÔNG ĐO ĐƯỢC [${ten}]: ${String(e.message).split('\n')[0]}`); return; }
  const page = await (await browser.newContext({ viewport: { width: 1440, height: 1000 } })).newPage();
  const loi = [];
  page.on('console', (m) => { if (m.type() === 'error') loi.push(m.text()); });
  page.on('pageerror', (e) => loi.push(e.message));
  const P = (s) => `[${ten}] ${s}`;
  await page.goto(url);
  await page.getByRole('navigation').getByRole('link', { name: /Tài khoản & model/ }).click();
  const hang = page.locator(`[data-testid=ac-row][data-name="${mo.name}"]`);
  await hang.waitFor({ timeout: 30000 }).catch(() => {});

  // B1 — bấm «Khoá» nhưng HUỶ ở hộp xác nhận ⟹ không ghi gì.
  page.once('dialog', (d) => d.dismiss());
  await hang.getByRole('button', { name: 'Khoá' }).click();
  await page.waitForTimeout(800);
  ca(P(`B1 huỷ ở hộp xác nhận ⟹ tệp KHÔNG đổi`), JSON.stringify(docCfg(sao)) === JSON.stringify(goc));

  // B2 — đồng ý ⟹ tệp đổi ĐÚNG một trường, màn hiện ổ khoá ngay.
  let hoi = '';
  page.once('dialog', (d) => { hoi = d.message(); d.accept(); });
  await hang.getByRole('button', { name: 'Khoá' }).click();
  await page.locator('[data-testid=ac-kq]').waitFor({ timeout: 15000 }).catch(() => {});
  await hang.locator('[data-testid=ac-khoa]').waitFor({ timeout: 15000 }).catch(() => {});
  const sau = docCfg(sao);
  const r1 = (sau.claude_accounts || []).find((a) => a.name === mo.name);
  ca(P(`B2 đồng ý khoá «${mo.name}» ⟹ tệp: locked=true, mọi thứ khác GIỮ NGUYÊN`), r1 && r1.locked === true && chiKhacKhoa(goc, sau, mo.name), hoi.slice(0, 60));
  const kq = (await page.locator('[data-testid=ac-kq]').textContent()) || '';
  ca(P('B3 màn nói NGUYÊN VĂN lời cửa ghi + hiện «🔒 khoá» trên hàng'), kq.includes(mo.name) && kq.includes('KHOÁ') && (await hang.locator('[data-testid=ac-khoa]').count()) === 1, kq.slice(0, 80));

  // B4 — mở khoá ⟹ tệp trở lại như ban đầu (so theo nội dung).
  page.once('dialog', (d) => d.accept());
  await hang.getByRole('button', { name: 'Mở khoá' }).click();
  await page.waitForFunction((n) => !document.querySelector(`[data-testid=ac-row][data-name="${n}"] [data-testid=ac-khoa]`), mo.name, { timeout: 15000 }).catch(() => {});
  const lai = docCfg(sao);
  ca(P('B4 mở khoá ⟹ cấu hình trở lại y như ban đầu'), JSON.stringify(lai) === JSON.stringify(goc) || chiKhacKhoa(goc, lai, mo.name) && ((lai.claude_accounts.find((a) => a.name === mo.name) || {}).locked ?? false) === false);

  // B6 chấm TRƯỚC B5: B5 cố ý gọi một yêu cầu 409 và trình duyệt ghi mọi phản hồi 4xx thành lỗi console.
  ca(P('B6 0 lỗi trang'), loi.length === 0, loi.slice(0, 2).join(' | '));
  // B5 — cửa ghi từ chối (tên không có trong cấu hình) ⟹ lời từ chối, KHÔNG báo thành công.
  const tc409 = await page.evaluate(async () => {
    const r = await fetch('/api/accounts/khong-co-acc-nay/lock', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{"locked":true}' });
    return { st: r.status, j: await r.json().catch(() => ({})) };
  });
  ca(P('B5 tài khoản không có ⟹ 409 + lời «không có tài khoản»'), tc409.st === 409 && String(tc409.j.error || '').includes('không có tài khoản'), JSON.stringify(tc409).slice(0, 100));
  await browser.close();
}

await chayEngine('chromium', chromium);
await chayEngine('webkit', webkit);
ca('B7 cấu hình THẬT của hubd không bị đụng (SHA-256 trước = sau)', sha(THAT) === shaThatTruoc);
console.log(`MAU_SO=${soCa} HONG=${sai} KHONG_DO=${khongDo}`);
process.exit(soCa === 0 || khongDo >= 2 ? 2 : sai ? 1 : 0);
