// K6.4 — sửa model / effort từ màn «Tài khoản & model», trình duyệt THẬT (Chromium + WebKit), máy chủ `huba ui` THẬT, ghi
// THẬT vào BẢN SAO cấu hình mà `config_dir` của MỌI tài khoản đã trỏ sang thư mục tạm.
//
// Khai báo đi tắt (CLAUDE.md §12, ngoại lệ ④ thao tác quản trị): cửa ghi `accounts::luu_hang` ghi CẢ `huba.config.json` LẪN
// `<config_dir>/settings.json` của tài khoản — làm trên đồ thật thì đổi model của một tài khoản Claude đang chạy phiên thật.
// Bù: cùng mã, cùng cửa ghi, chỉ khác đường tệp; đo SHA-256 cấu hình THẬT + settings.json THẬT trước/sau.
//
// Chạy: cd ui-test && node e2e-model.mjs [đường tới huba]      Mã: 0 đạt · 1 hỏng · 2 KHÔNG ĐO ĐƯỢC
import { chromium, webkit } from 'playwright-core';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdtempSync, mkdirSync, readFileSync, writeFileSync, copyFileSync, existsSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { resolve, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const AQUI = dirname(fileURLToPath(import.meta.url));
const HUBA = resolve(process.argv[2] || resolve(AQUI, '../rust/target/debug/huba'));
const UI = resolve(AQUI, '../ui');
const THAT = process.env.HUB_CONFIG || `${homedir()}/huba/huba.config.json`;
const sha = (p) => (existsSync(p) ? createHash('sha256').update(readFileSync(p)).digest('hex') : 'KHONG-CO');
const exp = (p) => String(p || '').replace(/^~(?=\/|$)/, homedir()).replace(/^\$HOME(?=\/|$)/, homedir());

let sai = 0, khongDo = 0, soCa = 0;
function ca(ten, ok, ct = '') { soCa++; if (!ok) sai++; console.log(`${ok ? 'ĐẠT ' : 'HỎNG'} ${ten}${ct ? ' — ' + ct : ''}`); }
if (!existsSync(THAT)) { console.log('KHÔNG ĐO ĐƯỢC: không có cấu hình ' + THAT); process.exit(2); }
const goc = JSON.parse(readFileSync(THAT, 'utf8'));
const theo = [THAT, ...(goc.claude_accounts || []).filter((a) => a.config_dir).map((a) => join(exp(a.config_dir), 'settings.json'))];
const shaTruoc = Object.fromEntries(theo.map((p) => [p, sha(p)]));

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
function chiKhac(a, b, ten, truong) {
  const x = structuredClone(a), y = structuredClone(b);
  for (const o of [x, y]) for (const r of o.claude_accounts || []) if (r.name === ten) for (const t of truong) delete r[t];
  return chuan(x) === chuan(y);
}

async function chayEngine(ten, tc) {
  const dir = mkdtempSync(join(tmpdir(), 'huba-k64-'));
  const sao = join(dir, 'huba.config.json');
  const c = structuredClone(goc);
  for (const a of c.claude_accounts || []) { const d = join(dir, 'cfg-' + a.name); mkdirSync(d, { recursive: true }); a.config_dir = d; }
  writeFileSync(sao, JSON.stringify(c, null, 2));
  const env = join(dirname(THAT), 'huba.env');
  if (existsSync(env)) copyFileSync(env, join(dir, 'huba.env'));
  const truoc = docCfg(sao);
  const acc = (truoc.claude_accounts || []).find((a) => (a.cli || 'claude') === 'claude');
  if (!acc) { khongDo++; console.log(`KHÔNG ĐO ĐƯỢC [${ten}]: không có tài khoản Claude trong cấu hình`); return; }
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
  const hang = page.locator(`[data-testid=ac-row][data-name="${acc.name}"]`);
  await hang.waitFor({ timeout: 30000 }).catch(() => {});

  // M1 — mở biểu mẫu, gõ dở, chờ QUA một nhịp làm mới (15 s): chữ đang gõ còn nguyên.
  await hang.getByRole('button', { name: 'Sửa' }).click();
  await page.fill('#ac-model', 'claude-thu-k64');
  await page.selectOption('#ac-effort', 'xhigh');
  await page.waitForTimeout(16500);
  ca(P('M1 đang sửa qua một nhịp làm mới 15 s ⟹ chữ đang gõ còn nguyên'), (await page.locator('#ac-model').inputValue().catch(() => '')) === 'claude-thu-k64' && (await page.locator('#ac-effort').inputValue().catch(() => '')) === 'xhigh');

  // M2 — Lưu ⟹ tệp đổi đúng model + effort; settings.json (thư mục TẠM) có model mới; màn hiện model mới.
  await page.getByRole('button', { name: 'Lưu' }).click();
  await page.locator('[data-testid=ac-kq]').waitFor({ timeout: 15000 }).catch(() => {});
  await page.waitForFunction((n) => (document.querySelector(`[data-testid=ac-row][data-name="${n}"] [data-testid=ac-model]`)?.textContent || '').includes('claude-thu-k64'), acc.name, { timeout: 15000 }).catch(() => {});
  const sau = docCfg(sao);
  const r = (sau.claude_accounts || []).find((a) => a.name === acc.name);
  const khac = [];
  for (const k of new Set([...Object.keys(truoc), ...Object.keys(sau)])) if (k !== 'claude_accounts' && JSON.stringify(truoc[k]) !== JSON.stringify(sau[k])) khac.push(k);
  for (const a of sau.claude_accounts || []) { const b = (truoc.claude_accounts || []).find((x) => x.name === a.name) || {}; for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) if (JSON.stringify(a[k]) !== JSON.stringify(b[k])) khac.push(a.name + '.' + k); }
  ca(P(`M2 lưu «${acc.name}» ⟹ tệp: model + effort mới, mọi thứ khác GIỮ NGUYÊN`), r && r.model === 'claude-thu-k64' && r.effort === 'xhigh' && chiKhac(truoc, sau, acc.name, ['model', 'effort']), 'khác: ' + khac.join(', ').slice(0, 300));
  const st = join(dir, 'cfg-' + acc.name, 'settings.json');
  const stTxt = existsSync(st) ? readFileSync(st, 'utf8') : '';
  ca(P('M2b settings.json của tài khoản (thư mục tạm) mang model mới'), stTxt.includes('claude-thu-k64'), stTxt.slice(0, 80));
  const kq = (await page.locator('[data-testid=ac-kq]').textContent().catch(() => '')) || '';
  ca(P('M3 màn nói nguyên văn kết quả + hàng hiện model mới, biểu mẫu đóng'), kq.includes('claude-thu-k64') && (await page.locator('#ac-model').count()) === 0, kq.slice(0, 90));
  ca(P('M4 0 lỗi trang (trước ca cố ý lỗi)'), loi.length === 0, loi.slice(0, 2).join(' | '));

  // M5 — đầu vào sai ⟹ lời từ chối, biểu mẫu GIỮ chữ, tệp KHÔNG đổi.
  const truocSai = readFileSync(sao, 'utf8');
  await hang.getByRole('button', { name: 'Sửa' }).click();
  await page.fill('#ac-model', 'ten co khoang trang');
  await page.getByRole('button', { name: 'Lưu' }).click();
  await page.locator('[data-testid=ac-kq][data-ok="0"]').waitFor({ timeout: 15000 }).catch(() => {});
  const kq2 = (await page.locator('[data-testid=ac-kq]').textContent().catch(() => '')) || '';
  ca(P('M5 model có khoảng trắng ⟹ từ chối nguyên văn, giữ chữ trong ô, tệp không đổi'), kq2.includes('không hợp lệ') && (await page.locator('#ac-model').inputValue().catch(() => '')) === 'ten co khoang trang' && readFileSync(sao, 'utf8') === truocSai, kq2.slice(0, 90));

  // M6 — xoá trắng ⟹ về mặc định của CLI (trường biến mất / null).
  await page.fill('#ac-model', '');
  await page.selectOption('#ac-effort', '');
  await page.getByRole('button', { name: 'Lưu' }).click();
  await page.waitForFunction(() => !document.querySelector('#ac-model'), null, { timeout: 15000 }).catch(() => {});
  const r6 = (docCfg(sao).claude_accounts || []).find((a) => a.name === acc.name);
  ca(P('M6 ô trống + effort mặc định ⟹ model/effort về mặc định của CLI (không phải chuỗi rỗng)'), r6 && (r6.model == null) && (r6.effort == null), JSON.stringify({ model: r6 && r6.model, effort: r6 && r6.effort }));
  await page.screenshot({ path: resolve(AQUI, `../.tmp/ui-shots/${ten}-k6-model.png`), fullPage: true });
  await browser.close();
}

await chayEngine('chromium', chromium);
await chayEngine('webkit', webkit);
const doi = theo.filter((p) => sha(p) !== shaTruoc[p]);
ca('M7 cấu hình THẬT + settings.json THẬT của mọi tài khoản không bị đụng (SHA-256 trước = sau)', doi.length === 0, doi.join(', ') || `${theo.length} tệp`);
console.log(`MAU_SO=${soCa} HONG=${sai} KHONG_DO=${khongDo}`);
process.exit(soCa === 0 || khongDo >= 2 ? 2 : sai ? 1 : 0);
