// K7.11–K7.14 — nghiệm thu màn «Cài đặt» bằng TRÌNH DUYỆT THẬT (Chromium + WebKit) trên `huba ui` THẬT.
//
// Chạy:  cd ui-test && node e2e-cai-dat.mjs [đường tới huba]      Mã: 0 đạt · 1 hỏng · 2 KHÔNG ĐO ĐƯỢC
//
// NGOẠI LỆ CÓ KHAI BÁO (CLAUDE.md §12 ④ thao tác admin trên cấu hình): màn này GHI tệp cấu hình ⟹ chạy trên BẢN SAO
// `huba.config.json` trong thư mục tạm (cùng mã, cùng cửa ghi, chỉ khác đường tệp); bù bằng SHA-256 cấu hình THẬT trước = sau
// (ca Z1). Mọi thao tác là bấm/gõ thật trên màn; phép đo là BYTE của tệp bản sao đọc lại bằng Node, không tin câu «đã đặt».
// C7 dựng xung đột thật: giữa lúc đang sửa trên màn, bài kiểm ghi tệp bản sao từ bên ngoài (như một lệnh `/set` từ Telegram).
// G1–G2 là ĐỐI CHỨNG GIẢ qua `page.route` — không phải nghiệm thu dữ liệu.
// Dòng console «status of 409» của trình duyệt khi máy chủ từ chối là hành vi đúng (C6/C7 cố ý gây ra) ⟹ không tính là lỗi;
// mọi lỗi console khác vẫn tính.
import { chromium, webkit } from 'playwright-core';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { resolve, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const AQUI = dirname(fileURLToPath(import.meta.url));
const HUBA = resolve(process.argv[2] || resolve(AQUI, '../rust/target/debug/huba'));
const UI = resolve(AQUI, '../ui');
const SHOTS = resolve(AQUI, '../.tmp/ui-shots');
const THAT = process.env.HUB_CONFIG || `${homedir()}/huba/huba.config.json`;
mkdirSync(SHOTS, { recursive: true });

let sai = 0, khongDo = 0, soCa = 0;
function ca(ten, ok, ct = '') { soCa++; if (!ok) sai++; console.log(`${ok ? 'ĐẠT ' : 'HỎNG'} ${ten}${ct ? ' — ' + ct : ''}`); }
function kdd(ten, ct) { khongDo++; console.log(`KHÔNG ĐO ĐƯỢC ${ten} — ${ct}`); }
const sha = (p) => createHash('sha256').update(readFileSync(p)).digest('hex');

let goc;
try { goc = JSON.parse(readFileSync(THAT, 'utf8')); } catch (e) { console.log('KHÔNG ĐO ĐƯỢC: không đọc được cấu hình ' + THAT + ' — ' + e.message); process.exit(2); }
const shaThatTruoc = sha(THAT);

// Đi bộ ĐỘC LẬP qua tệp: mọi lá (object rỗng là một lá), bỏ claude_accounts.
function la(v, tienTo = '', out = []) {
  if (v && typeof v === 'object' && !Array.isArray(v) && Object.keys(v).length) {
    for (const [k, con] of Object.entries(v)) { if (!tienTo && k === 'claude_accounts') continue; la(con, tienTo ? `${tienTo}.${k}` : k, out); }
  } else out.push([tienTo, v]);
  return out;
}
// So theo NỘI DUNG, không theo thứ tự khoá: `config::save` ghi khoá theo thứ tự của struct (cùng bẫy e2e-model M2 đã gặp).
const chuan = (v) => JSON.stringify(v, (k, x) => (x && typeof x === 'object' && !Array.isArray(x) ? Object.fromEntries(Object.entries(x).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) : x));
const khacNhau = (a, b) => { const x = Object.fromEntries(la(a).concat(la({ ca: a.claude_accounts }))), y = Object.fromEntries(la(b).concat(la({ ca: b.claude_accounts }))); return [...new Set([...Object.keys(x), ...Object.keys(y)])].filter((k) => JSON.stringify(x[k]) !== JSON.stringify(y[k])); };
const lay = (o, key) => key.split('.').reduce((x, k) => (x == null ? undefined : x[k]), o);
/** Chữ màn PHẢI hiện cho một giá trị (viết lại độc lập với settings.js). */
function chuMong(v) {
  if (typeof v === 'boolean') return v ? 'bật' : 'tắt';
  if (Array.isArray(v)) return v.length ? v.join(', ') : '(rỗng)';
  if (v && typeof v === 'object') return '(chưa có mục con nào)';
  if (v === null) return '(chưa đặt)';
  return String(v) === '' ? '(rỗng)' : String(v);
}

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

async function chayEngine(ten, tc) {
  const P = (s) => `[${ten}] ${s}`;
  const dir = mkdtempSync(join(tmpdir(), 'huba-k714-'));
  const sao = join(dir, 'huba.config.json');
  const c = structuredClone(goc);
  for (const a of c.claude_accounts || []) { const d = join(dir, 'cfg-' + a.name); mkdirSync(d, { recursive: true }); a.config_dir = d; }
  writeFileSync(sao, JSON.stringify(c, null, 2));
  const doc = () => JSON.parse(readFileSync(sao, 'utf8'));
  const url = await khoiDong(sao);
  let browser;
  try { browser = await tc.launch(); } catch (e) { kdd(P(''), String(e.message).split('\n')[0]); return; }
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
  const page = await ctx.newPage();
  const loi = [];
  page.on('console', (m) => { if (m.type() === 'error' && !/status of 409/.test(m.text())) loi.push('console: ' + m.text()); });
  page.on('pageerror', (e) => loi.push('pageerror: ' + e.message));
  const chu = async (sel) => ((await page.locator(sel).first().textContent().catch(() => '')) || '').replace(/\s+/g, ' ').trim();
  const hang = (key) => `[data-testid=cd-row][data-key="${key}"]`;
  const tim = async (q) => { await page.locator('#cd-q').fill(q); };
  // Chịu được việc nút xác nhận KHÔNG có (giao diện hỏng): ca liền sau sẽ đỏ, bài không sập giữa chừng.
  // Mọi cú bấm/gõ của các ca dưới đây đều CHỊU ĐƯỢC việc phần tử vắng mặt (giao diện hỏng): ca đo liền sau sẽ đỏ, bài không sập.
  const bam = (sel) => page.locator(sel).first().click({ timeout: 5000 }).catch(() => {});
  const go = (sel, v) => page.locator(sel).first().fill(v, { timeout: 5000 }).catch(() => {});
  const dongY = () => page.locator('[data-testid=cd-dong-y]').click({ timeout: 5000 }).catch(() => {});

  await page.goto(url);
  await page.getByRole('navigation').getByRole('link', { name: /Cài đặt/ }).click();
  await page.locator('[data-testid=cd-row]').first().waitFor({ timeout: 30000 }).catch(() => {});
  const nav = (await page.getByRole('navigation').getByRole('link', { name: /Cài đặt/ }).textContent()) || '';
  const tep = doc();
  const dl = la(tep);

  // C1 — số trường.
  const api = await page.evaluate(() => fetch('/api/settings', { credentials: 'same-origin' }).then((r) => r.json()));
  const trongTep = (api.data.truong || []).filter((x) => x.trong_tep).length;
  ca(P('C1 bấm menu ⟹ màn THẬT; số trường có trong tệp = bộ đi bộ độc lập trên tệp bản sao; tổng trên màn = tổng của API'),
    !nav.includes('Sắp có') && trongTep === dl.length && dl.length > 0 && Number(await chu('[data-testid=cd-n]')) === api.data.truong.length && !api.data.truong.some((x) => x.key.startsWith('claude_accounts')),
    `độc lập ${dl.length} lá · API ${trongTep} trong tệp / ${api.data.truong.length} tổng`);

  // C2 — TỪNG trường: tìm đúng khoá, so chữ ô giá trị với tệp.
  const lech = [];
  for (const [key, v] of dl) {
    await tim(key);
    const o = await chu(`${hang(key)} [data-testid=cd-gia-tri]`);
    if (!o.includes(chuMong(v))) lech.push(`${key}: màn «${o}» ≠ tệp «${chuMong(v)}»`);
  }
  ca(P(`C2 cả ${dl.length} trường của tệp: ô giá trị trên màn = giá trị trong tệp (tìm từng khoá qua ô tìm kiếm)`), lech.length === 0, lech.slice(0, 3).join(' | '));

  // C3 — tìm + phân trang + STT liên tục.
  await tim('');
  const tong = api.data.truong.length;
  const range1 = await chu('[data-testid=cd-range]');
  let c3 = range1.includes(`/ ${tong} trường`);
  if (tong > 20) {
    await bam('button[data-cd=next]');
    c3 = c3 && (await chu('[data-testid=cd-row] td')) === '21' && (await chu('[data-testid=cd-page]')).startsWith('Trang 2/');
    await bam('button[data-cd=prev]');
  }
  await tim('auto_handover');
  const nLoc = await page.locator('[data-testid=cd-row]').count();
  const nMong = api.data.truong.filter((x) => x.key.includes('auto_handover') || JSON.stringify(x.value).toLowerCase().includes('auto_handover')).length;
  await tim('khong-co-truong-nao-nhu-the');
  const khongKhop = (await page.locator('[data-testid=cd-no-match]').count()) === 1;
  ca(P('C3 phân trang 20 + STT liên tục sang trang 2 (bắt đầu 21) · tìm «auto_handover» lọc trên TOÀN tập · tìm vô nghĩa ⟹ «không có trường khớp»'), c3 && nLoc === nMong && nLoc > 0 && khongKhop, `${range1} · lọc ${nLoc}/${nMong}`);

  // C4 — đường dẫn không ghi được: không có nút Sửa, có lý do.
  await tim('log_file');
  ca(P('C4 `log_file` (save_edited chép đè) KHÔNG có nút Sửa, nói lý do «suy ra lúc chạy»'), (await page.locator(`${hang('log_file')} [data-testid=cd-sua]`).count()) === 0 && (await chu(`${hang('log_file')} [data-testid=cd-khong-sua]`)).includes('suy ra lúc chạy'));

  // C5 — sửa SỐ, hai bước.
  const K = 'auto_handover.at_percent';
  const cu = lay(tep, K), moi = cu === 61 ? 62 : 61;
  await tim(K);
  await bam(`${hang(K)} [data-testid=cd-sua]`);
  const oDau = await page.locator('[data-testid=cd-o]').inputValue();
  await go('[data-testid=cd-o]', String(moi));
  await bam('[data-testid=cd-luu]');
  const xn = await chu('[data-testid=cd-xac-nhan]');
  await page.waitForTimeout(800); // đủ lâu để một lượt ghi LẬU (ghi ngay khi bấm «Lưu…») kịp tới tệp
  const chuaGhi = lay(doc(), K) === cu;
  await page.screenshot({ path: `${SHOTS}/${ten}-k7-cai-dat-xac-nhan.png`, fullPage: true });
  const revTruoc = await chu('[data-testid=cd-rev]');
  await dongY();
  await page.locator('[data-testid=cd-kq]').waitFor({ timeout: 15000 }).catch(() => {});
  const sau = doc();
  const a = structuredClone(tep), b = structuredClone(sau);
  a.auto_handover.at_percent = null; b.auto_handover.at_percent = null;
  ca(P('C5 sửa số: ô nhập mang giá trị cũ · «Lưu…» chỉ HỎI (tệp chưa đổi) nêu «từ cũ thành mới» · «Xác nhận» ⟹ tệp đổi ĐÚNG một trường, màn hiện giá trị mới + câu của máy chủ, vân tay tệp đổi'),
    oDau === String(cu) && xn.includes(String(cu)) && xn.includes(String(moi)) && chaGhi(chuaGhi) && lay(sau, K) === moi && chuan(a) === chuan(b) &&
    (await page.locator('[data-testid=cd-kq]').getAttribute('data-ok')) === '1' && (await chu('[data-testid=cd-kq]')).includes(K) &&
    (await chu(`${hang(K)} [data-testid=cd-gia-tri]`)).includes(String(moi)) && (await chu('[data-testid=cd-rev]')) !== revTruoc && (await chu('[data-testid=cd-rev]')) === sha(sao).slice(0, 12),
    `cũ ${cu} → mới ${moi} · tệp ${lay(sau, K)} · ô đầu «${oDau}» · hỏi «${xn.slice(0, 80)}» · chưa ghi ${chuaGhi} · khác ngoài trường sửa: [${khacNhau(a, b).join(', ')}] · ${await chu('[data-testid=cd-kq]')}`);

  // C6 — huỷ: không ghi gì.
  const byte6 = sha(sao);
  await bam(`${hang(K)} [data-testid=cd-sua]`);
  await go('[data-testid=cd-o]', '77');
  await bam('[data-testid=cd-huy]');
  ca(P('C6 gõ rồi «Huỷ» ⟹ tệp không đổi một byte, hàng hiện giá trị đang có'), sha(sao) === byte6 && (await chu(`${hang(K)} [data-testid=cd-gia-tri]`)).includes(String(moi)) && (await page.locator('[data-testid=cd-o]').count()) === 0);

  // C7 — sai kiểu: máy chủ từ chối, chữ đang gõ còn nguyên.
  await bam(`${hang(K)} [data-testid=cd-sua]`);
  await go('[data-testid=cd-o]', 'sáu mươi');
  await bam('[data-testid=cd-luu]');
  await dongY();
  await page.locator('[data-testid=cd-kq][data-ok="0"]').waitFor({ timeout: 15000 }).catch(() => {});
  const kq7 = await chu('[data-testid=cd-kq]');
  await page.screenshot({ path: `${SHOTS}/${ten}-k7-cai-dat-tu-choi.png`, fullPage: true });
  ca(P('C7 gõ chữ vào trường số ⟹ ✕ + lời từ chối NGUYÊN VĂN của máy chủ, tệp không đổi, ô nhập còn nguyên chữ đang gõ'), kq7.includes('không phải số') && sha(sao) === byte6 && (await page.locator('[data-testid=cd-o]').inputValue().catch(() => '')) === 'sáu mươi', kq7);
  await bam('[data-testid=cd-huy]');

  // C8 — XUNG ĐỘT THẬT: đang sửa thì tệp bị đổi từ bên ngoài.
  const K8 = 'poll_interval_sec';
  const cu8 = lay(doc(), K8), moi8 = cu8 + 3;
  await tim(K8);
  await bam(`${hang(K8)} [data-testid=cd-sua]`);
  await go('[data-testid=cd-o]', String(moi8));
  const ngoai = doc();
  ngoai.pin_following = !ngoai.pin_following; // như một lệnh `/set pin_following …` từ Telegram
  writeFileSync(sao, JSON.stringify(ngoai, null, 2));
  const byte8 = sha(sao);
  await page.waitForTimeout(16500); // để màn tự làm mới NGẦM một lượt: vân tay gửi đi vẫn phải là bản lúc bắt đầu sửa
  await bam('[data-testid=cd-luu]');
  await dongY();
  await page.locator('[data-testid=cd-kq][data-lech="1"]').waitFor({ timeout: 15000 }).catch(() => {});
  const lech8 = (await page.locator('[data-testid=cd-kq][data-lech="1"]').count()) === 1;
  const giu8 = await page.locator('[data-testid=cd-o]').inputValue().catch(() => '');
  await page.screenshot({ path: `${SHOTS}/${ten}-k7-cai-dat-xung-dot.png`, fullPage: true });
  ca(P('C8 tệp bị đổi từ ngoài trong lúc đang sửa (kể cả sau một lượt tự làm mới ngầm) ⟹ máy chủ TỪ CHỐI, tệp giữ nguyên bản của bên ngoài, màn báo «chưa lưu gì» và GIỮ chữ đang gõ'),
    lech8 && sha(sao) === byte8 && lay(doc(), K8) === cu8 && giu8 === String(moi8), `ô nhập «${giu8}» · tệp ${K8}=${lay(doc(), K8)}`);
  await bam('[data-testid=cd-luu]');
  await dongY();
  await page.locator('[data-testid=cd-kq][data-ok="1"]').waitFor({ timeout: 15000 }).catch(() => {});
  const sau8 = doc();
  ca(P('C8b sau khi màn đã nạp lại, lưu lần nữa ⟹ ghi được; tệp mang CẢ thay đổi của bên ngoài lẫn trường vừa sửa'), lay(sau8, K8) === moi8 && sau8.pin_following === ngoai.pin_following, `${K8}=${lay(sau8, K8)} · pin_following=${sau8.pin_following}`);

  // C9 — bật/tắt qua ô chọn.
  const K9 = 'auto_run.enabled';
  const cu9 = lay(doc(), K9);
  await tim(K9);
  await bam(`${hang(K9)} [data-testid=cd-sua]`);
  await page.locator('[data-testid=cd-o]').selectOption(String(!cu9), { timeout: 5000 }).catch(() => {});
  await bam('[data-testid=cd-luu]');
  await dongY();
  await page.locator('[data-testid=cd-kq][data-ok="1"]').waitFor({ timeout: 15000 }).catch(() => {});
  ca(P('C9 trường bật/tắt: chọn giá trị ngược ⟹ tệp mang đúng boolean ấy (không phải chuỗi), màn hiện đúng'), lay(doc(), K9) === !cu9 && (await chu(`${hang(K9)} [data-testid=cd-gia-tri]`)).includes(!cu9 ? 'bật' : 'tắt'), `tệp ${K9}=${JSON.stringify(lay(doc(), K9))}`);

  // C10 — «áp dụng khi nào» của từng hàng = bảng của API, có căn cứ.
  await tim('confirm.bot_token_env');
  const ad = await chu(`${hang('confirm.bot_token_env')} [data-testid=cd-ap-dung]`);
  const adNguon = await page.locator(`${hang('confirm.bot_token_env')} [data-testid=cd-ap-dung]`).getAttribute('title');
  await tim(K);
  ca(P('C10 «áp dụng»: token Telegram ⟹ «cần khởi động lại hubd» kèm căn cứ file:line; ngưỡng chuyển phiên ⟹ «ngay»'), ad.includes('cần khởi động lại hubd') && /\.rs:\d+/.test(adNguon || '') && (await chu(`${hang(K)} [data-testid=cd-ap-dung]`)).includes('ngay'), `${ad} · ${adNguon}`);

  await tim('');
  await page.screenshot({ path: `${SHOTS}/${ten}-k7-cai-dat.png`, fullPage: true });
  // Ảnh 30/11 lộ: câu lý do của db/log_file không xuống dòng, đẩy bảng rộng hơn khung ⟹ chữ bị cắt ở mép phải.
  const tranBang = await page.evaluate(() => { const w = document.querySelector('#cd-root .table-wrap'); return w ? w.scrollWidth - w.clientWidth : -1; });
  ca(P('C11b ở 1440 px bảng KHÔNG rộng hơn khung của nó (không chữ nào bị cắt ở mép phải)'), tranBang >= 0 && tranBang <= 1, `bảng rộng hơn khung ${tranBang} px`);
  const coChu = await page.evaluate(() => [...document.querySelectorAll('#cd-root p, #cd-root td, #cd-root small, #cd-root button, #cd-root .notice, #cd-root input')].map((e) => [parseFloat(getComputedStyle(e).fontSize), e.tagName + (e.className ? '.' + e.className : '') + ' «' + (e.textContent || '').trim().slice(0, 30) + '»']).sort((x, y) => x[0] - y[0])[0]);
  ca(P('C11 mọi dòng chữ của màn ≥ 11 px (dò theo THẺ; trừ tiêu đề cột 10 px — kiểu bảng dùng chung của mọi màn)'), coChu[0] >= 11, `cỡ nhỏ nhất ${coChu[0]} px ở ${coChu[1]}`);
  ca(P('C12 0 lỗi console / trang (trừ dòng 409 cố ý của C7/C8)'), loi.length === 0, loi.slice(0, 3).join(' | '));

  const hep = await ctx.newPage();
  await hep.setViewportSize({ width: 390, height: 844 });
  await hep.goto(url.split('?')[0] + '#settings');
  await hep.locator('[data-testid=cd-row]').first().waitFor({ timeout: 30000 }).catch(() => {});
  await hep.locator('[data-testid=cd-sua]').first().click().catch(() => {});
  const tran = await hep.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  await hep.screenshot({ path: `${SHOTS}/${ten}-k7-cai-dat-390.png`, fullPage: true });
  // Ảnh 30/11 lộ: trang không tràn nhưng BẢNG cuộn ngang trong khung, ô nhập + nút Lưu nằm ngoài mép ⟹ phải cuộn mới sửa được.
  const hop = async (sel) => (await hep.locator(sel).first().boundingBox().catch(() => null)) || { x: -1, width: 9999 };
  const o13 = await hop('[data-testid=cd-o]'), l13 = await hop('[data-testid=cd-luu]'), h13 = await hop('[data-testid=cd-huy]');
  // Chromium tự cuộn khung bảng theo ô đang có con trỏ nên hộp của ô nhập vẫn «trong màn» dù phần còn lại bị đẩy ra ngoài ⟹ đo thêm: khung bảng không được cuộn ngang.
  const cuon13 = await hep.evaluate(() => { const w = document.querySelector('#cd-root .table-wrap'); return w ? w.scrollWidth - w.clientWidth : 9999; });
  const trongMan = cuon13 <= 1 && [o13, l13, h13].every((b) => b.x >= 0 && b.x + b.width <= 390);
  ca(P('C13 ở 390 px (đang mở ô sửa) trang không tràn ngang, và ô nhập + nút Lưu + nút Huỷ nằm TRỌN trong màn (không phải cuộn ngang mới sửa được)'), tran <= 1 && (await hep.locator('[data-testid=cd-o]').count()) === 1 && trongMan, `tràn ${tran} px · bảng cuộn ngang ${cuon13} px · ô nhập x=${Math.round(o13.x)}+${Math.round(o13.width)} · Lưu x=${Math.round(l13.x)}+${Math.round(l13.width)}`);
  await hep.close();

  // ── ĐỐI CHỨNG GIẢ ──
  const XSS = '<img src=x onerror="window.__xss=1"><script>window.__xss=2</script>';
  const now = Date.now();
  const gia = async (body, status = 200) => {
    const p2 = await ctx.newPage();
    await p2.route('**/api/settings', (r) => r.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) }));
    await p2.goto(url.split('?')[0] + '#settings');
    await p2.locator('#cd-root').waitFor({ timeout: 10000 }).catch(() => {});
    await p2.waitForTimeout(600);
    return p2;
  };
  let p2 = await gia({ loading: false, error: null, ok_at_ms: now, now_ms: now, data: { revision: 'abc', version: 'x', tep: XSS, truong: [{ key: XSS, muc: '', value: XSS, kieu: 'chu', co_mac_dinh: true, mac_dinh: XSS + '2', khac_mac_dinh: true, trong_tep: true, sua_duoc: false, ly_do_khong_sua: XSS, ap_dung: 'chua_do', ap_dung_nguon: '' }] } });
  ca(P('G1 khoá / giá trị / mặc định / lý do / đường tệp chứa <script>, <img onerror> ⟹ hiện thành CHỮ, không chạy; «chưa đo» hiện đúng chữ'), (await p2.evaluate(() => window.__xss)) === undefined && (await p2.locator('#cd-root img, #cd-root script').count()) === 0 && ((await p2.locator('[data-testid=cd-gia-tri]').textContent()) || '').includes('<script>') && ((await p2.locator('[data-testid=cd-ap-dung]').textContent()) || '').includes('chưa đo'));
  await p2.close();
  p2 = await gia({ loading: false, error: 'tệp cấu hình không phải JSON hợp lệ: hỏng thử', ok_at_ms: null, now_ms: now, data: null });
  const g2 = ((await p2.locator('[data-testid=cd-notice]').textContent().catch(() => '')) || '');
  ca(P('G2 máy chủ không đọc được tệp ⟹ nói lỗi nguyên văn, KHÔNG hiện bảng rỗng như «không có trường nào»'), g2.includes('hỏng thử') && (await p2.locator('[data-testid=cd-row]').count()) === 0 && (await p2.locator('[data-testid=cd-loading]').count()) === 1, g2.slice(0, 100));
  await p2.close();
  await browser.close();
}
function chaGhi(x) { return x === true; }

await chayEngine('chromium', chromium);
await chayEngine('webkit', webkit);
ca('Z1 cấu hình THẬT không bị đụng (SHA-256 trước = sau)', sha(THAT) === shaThatTruoc, THAT);
console.log(`MAU_SO=${soCa} HONG=${sai} KHONG_DO_DUOC=${khongDo}`);
process.exit(sai ? 1 : khongDo ? 2 : 0);
