// K5 — nghiệm thu màn «Báo cáo token» bằng TRÌNH DUYỆT THẬT (Chromium + WebKit) trên `huba ui` THẬT với nhật ký THẬT.
//
// Chạy:  cd ui-test && node e2e-bao-cao.mjs [đường tới huba]      (mặc định ../rust/target/debug/huba)
// Mã thoát: 0 = mọi ca đạt · 1 = có ca hỏng · 2 = KHÔNG ĐO ĐƯỢC (không dựng được máy chủ / không mở được engine nào / không có usage)
//
// Phân loại (CLAUDE.md §12): ca R1–R8 đi qua máy chủ thật + dữ liệu thật, bấm menu/nút/ô lọc thật; số trên màn được so với
// phép cộng ĐỘC LẬP trong bài này trên chính khối số API trả (API đã được đối chiếu riêng với bộ đếm Python trên nhật ký gốc:
// `ui-test/doi-chieu-usage.py`). Ca «giả» R9–R11 CHẶN `/api/usage` bằng `page.route` để ép lỗi / rỗng / dữ liệu cũ — ĐỐI CHỨNG
// GIẢ LỖI, không phải nghiệm thu dữ liệu: chúng chỉ chứng minh màn không nói dối («0 token») khi không có số.
import { chromium, webkit } from 'playwright-core';
import { spawn } from 'node:child_process';
import { mkdirSync, readFileSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const AQUI = dirname(fileURLToPath(import.meta.url));
const HUBA = resolve(process.argv[2] || resolve(AQUI, '../rust/target/debug/huba'));
const UI = resolve(AQUI, '../ui');
const SHOTS = resolve(AQUI, '../.tmp/ui-shots');
mkdirSync(SHOTS, { recursive: true });

let sai = 0;
let khongDo = 0;
let soCa = 0;
function ca(ten, ok, chiTiet = '') {
  soCa++;
  if (!ok) sai++;
  console.log(`${ok ? 'ĐẠT ' : 'HỎNG'} ${ten}${chiTiet ? ' — ' + chiTiet : ''}`);
}

const dsSrv = [];
async function khoiDong() {
  const srv = spawn(HUBA, ['ui', '--no-open', '--dir', UI], { stdio: ['ignore', 'pipe', 'pipe'] });
  let out = '';
  srv.stdout.on('data', (d) => (out += d));
  srv.stderr.on('data', (d) => (out += d));
  dsSrv.push(srv);
  for (let i = 0; i < 100; i++) {
    const m = /http:\/\/127\.0\.0\.1:\d+\/\?t=[0-9a-f]+/.exec(out);
    if (m) return { url: m[0] };
    await new Promise((r) => setTimeout(r, 100));
  }
  console.log('KHÔNG ĐO ĐƯỢC: không thấy URL của `huba ui` sau 10 giây\n' + out.slice(0, 400));
  process.exit(2);
}
process.on('exit', () => { for (const s of dsSrv) { try { s.kill(); } catch {} } });

function theoDoi(page) {
  const loi = [];
  page.on('console', (m) => { if (m.type() === 'error') loi.push('console: ' + m.text()); });
  page.on('pageerror', (e) => loi.push('pageerror: ' + e.message));
  page.on('requestfailed', (r) => loi.push('requestfailed: ' + r.url() + ' ' + (r.failure()?.errorText || '')));
  return loi;
}

// Phép cộng ĐỘC LẬP (không dùng mã của reports.js): lọc khối theo ngày/model rồi cộng.
const isoDay = (d) => d.getFullYear() + '-' + String(d.getMonth() + 1).padStart(2, '0') + '-' + String(d.getDate()).padStart(2, '0');
function tongKhoi(d, { days = 30, model = null, cli = null, acc = null, da = null } = {}) {
  let from = '';
  if (days) { const x = new Date(); x.setDate(x.getDate() - (days - 1)); from = isoDay(x); }
  let tong = 0, n = 0, n_du = 0;
  for (const k of d.khoi) {
    if (from && (!k.ngay || k.ngay < from)) continue;
    if (model && k.model !== model) continue;
    if (cli && k.cli !== cli) continue;
    if (acc && (k.tai_khoan || '(chưa quy thuộc)') !== acc) continue;
    if (da !== null && (k.du_an || '(ngoài)') !== da) continue;
    tong += k.input + k.cache_read + k.cache_write + k.output;
    n += k.n; n_du += k.n_du;
  }
  return { tong, n, n_du };
}
const soTrongTitle = async (loc) => Number(((await loc.getAttribute('title')) || '').replace(/[^0-9]/g, '') || NaN);

async function chayEngine(ten, tc) {
  const { url } = await khoiDong();
  let browser;
  try {
    browser = await tc.launch();
  } catch (e) {
    khongDo++;
    console.log(`KHÔNG ĐO ĐƯỢC [${ten}]: không mở được engine — ${String(e.message).split('\n')[0].slice(0, 160)}`);
    return;
  }
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 1000 }, acceptDownloads: true });
  const page = await ctx.newPage();
  const loi = theoDoi(page);
  const P = (s) => `[${ten}] ${s}`;

  await page.goto(url);
  await page.getByRole('navigation').getByRole('link', { name: /Báo cáo token/ }).click();
  await page.locator('[data-testid=rp-k-tong], [data-testid=rp-empty]').first().waitFor({ timeout: 90000 }).catch(() => {});
  const api = await page.evaluate(async () => (await (await fetch('/api/usage')).json()).data);
  if (!api || !Array.isArray(api.khoi) || api.khoi.length === 0) {
    khongDo++;
    console.log(P('KHÔNG ĐO ĐƯỢC: /api/usage chưa có khối số nào (máy không có nhật ký Claude?)'));
    await browser.close();
    return;
  }
  const navTxt = (await page.getByRole('navigation').getByRole('link', { name: /Báo cáo token/ }).textContent()) || '';
  ca(P('R1 bấm menu «Báo cáo token» ⟹ màn THẬT (không còn nhãn «Sắp có»), có thẻ tổng'),
    !navTxt.includes('Sắp có') && (await page.locator('[data-testid=rp-k-tong]').count()) === 1 && (await page.locator('[data-testid=coming]').count()) === 0);

  // R2 — mặc định 30 ngày: số trên thẻ = phép cộng độc lập.
  const k30 = tongKhoi(api, { days: 30 });
  const man30 = await soTrongTitle(page.locator('[data-testid=rp-k-tong]'));
  ca(P('R2 «30 ngày»: Tổng token trên màn = cộng độc lập các khối trong 30 ngày'), man30 === k30.tong && k30.tong > 0, `màn ${man30} · cộng ${k30.tong}`);

  // R3 — Toàn bộ: = cộng mọi khối, và số lượt đủ = nguon.so_luot_du.
  await page.selectOption('#rp-range', 'all');
  const kAll = tongKhoi(api, { days: 0 });
  const manAll = await soTrongTitle(page.locator('[data-testid=rp-k-tong]'));
  ca(P('R3 «Toàn bộ»: Tổng = cộng mọi khối · số lượt đủ = nguồn'), manAll === kAll.tong && kAll.n_du === api.nguon.so_luot_du, `màn ${manAll} · cộng ${kAll.tong} · lượt đủ ${kAll.n_du}/${api.nguon.so_luot_du}`);

  // R4 — lọc model (chọn model ÍT token nhất để chắc chắn khác tổng).
  const models = [...new Set(api.khoi.map((k) => k.model))];
  const mNho = models.map((m) => [m, tongKhoi(api, { days: 0, model: m })]).filter((x) => x[1].n_du > 0).map((x) => [x[0], x[1].tong]).sort((a, b) => a[1] - b[1])[0];
  await page.selectOption('#rp-model', mNho[0]);
  const manM = await soTrongTitle(page.locator('[data-testid=rp-k-tong]'));
  ca(P(`R4 lọc model «${mNho[0]}» ⟹ Tổng = cộng riêng model ấy`), manM === mNho[1] && (models.length < 2 || manM !== manAll), `màn ${manM} · cộng ${mNho[1]}`);
  await page.selectOption('#rp-model', 'all');

  // R4b — lọc CLI và tài khoản (K5.6: opencode quy thuộc theo kho của từng acc).
  const clis = [...new Set(api.khoi.map((k) => k.cli))];
  if (clis.includes('opencode')) {
    await page.selectOption('#rp-cli', 'opencode');
    const manOc = await soTrongTitle(page.locator('[data-testid=rp-k-tong]'));
    const kOc = tongKhoi(api, { days: 0, cli: 'opencode' }).tong;
    ca(P('R4b lọc CLI «opencode» ⟹ Tổng = cộng riêng opencode'), manOc === kOc && kOc > 0, `màn ${manOc} · cộng ${kOc}`);
    const accs = [...new Set(api.khoi.filter((k) => k.cli === 'opencode').map((k) => k.tai_khoan))].sort();
    await page.selectOption('#rp-cli', 'all');
    const coSo = accs.find((a) => tongKhoi(api, { days: 0, acc: a }).n_du > 0);
    if (coSo) {
      await page.selectOption('#rp-acc', coSo);
      const manAcc = await soTrongTitle(page.locator('[data-testid=rp-k-tong]'));
      const kAcc = tongKhoi(api, { days: 0, acc: coSo }).tong;
      ca(P(`R4c lọc tài khoản «${coSo}» ⟹ Tổng = cộng riêng tài khoản ấy`), manAcc === kAcc && kAcc > 0, `màn ${manAcc} · cộng ${kAcc}`);
    }
    // Tài khoản có lượt mà KHÔNG lượt nào đủ số (đo thật 30/11: acc10, 2 lượt đều lỗi) ⟹ «chưa đo», không «≥ 0».
    const khongSo = accs.find((a) => { const x = tongKhoi(api, { days: 0, acc: a }); return x.n > 0 && x.n_du === 0; });
    if (khongSo) {
      await page.selectOption('#rp-acc', khongSo);
      const kp = (await page.locator('#rp-kpis').textContent()) || '';
      ca(P(`R4d tài khoản «${khongSo}» có lượt nhưng không lượt nào đủ số ⟹ «chưa đo», không «≥ 0»`), kp.includes('chưa đo') && !kp.includes('≥'), kp.slice(0, 90));
    }
    await page.selectOption('#rp-acc', 'all');
  } else {
    khongDo++;
    console.log(P('KHÔNG ĐO ĐƯỢC R4b/R4c: /api/usage không có khối opencode nào'));
  }

  // R4e — lọc DỰ ÁN. 🔴 Đo 30/11: bộ lọc này CHƯA TỪNG có ca đo, và trên dữ liệu thật nó dồn gần hết token về «(ngoài)» vì
  // dự án từng được quy theo cwd ĐẦU của phiên (huba mở mọi phiên từ gốc workspace). Nay mỗi khối mang `du_an` theo cwd từng lượt.
  const dsDa = [...new Set(api.khoi.map((k) => k.du_an === undefined ? '<thiếu>' : (k.du_an || '(ngoài)')))].sort();
  const optDa = (await page.locator('#rp-project option').evaluateAll((os) => os.map((o) => o.value))).filter((v) => v !== 'all').sort();
  ca(P('R4e ô «Dự án» liệt kê đúng tập du_an của các khối (mỗi khối đều mang du_an)'), !dsDa.includes('<thiếu>') && JSON.stringify(optDa) === JSON.stringify(dsDa) && dsDa.length > 0, `${optDa.length} mục · API ${dsDa.length}`);
  const thatDa = dsDa.filter((x) => x !== '(ngoài)' && x !== '<thiếu>').map((x) => [x, tongKhoi(api, { days: 0, da: x }).tong]).sort((a, b) => b[1] - a[1]);
  if (!thatDa.length || thatDa[0][1] === 0) { khongDo++; console.log(P('KHÔNG ĐO ĐƯỢC R4f: không khối nào thuộc một dự án thật')); }
  else {
    await page.selectOption('#rp-project', thatDa[0][0]);
    const manDa = await soTrongTitle(page.locator('[data-testid=rp-k-tong]'));
    ca(P(`R4f lọc dự án «${thatDa[0][0]}» ⟹ Tổng = cộng riêng các khối của dự án ấy`), manDa === thatDa[0][1] && manDa !== manAll, `màn ${manDa} · cộng ${thatDa[0][1]} · toàn bộ ${manAll}`);
    await page.selectOption('#rp-project', '(ngoài)').catch(() => {});
    const manNg = await soTrongTitle(page.locator('[data-testid=rp-k-tong]'));
    const kNg = tongKhoi(api, { days: 0, da: '(ngoài)' }).tong;
    // Không đặt ngưỡng «bao nhiêu % là ổn»: chỉ khẳng định màn = phép cộng, và IN tỉ lệ để người đọc log thấy.
    if (dsDa.includes('(ngoài)')) ca(P('R4g lọc «(ngoài)» ⟹ Tổng = cộng các khối không thuộc dự án nào'), manNg === kNg, `màn ${manNg} · cộng ${kNg} · = ${(kNg / kAll.tong * 100).toFixed(1)} % toàn bộ`);
    await page.selectOption('#rp-project', 'all');
  }

  // R5 — bốn biểu đồ vẽ thật (SVG có hình), không phải khung trống.
  const hinh = await page.evaluate(() => ['rp-c-ngay', 'rp-c-model', 'rp-c-input', 'rp-c-cache']
    .map((id) => document.querySelectorAll('#' + id + ' svg path').length));
  ca(P('R5 bốn biểu đồ đều có hình (SVG path > 0)'), hinh.every((n) => n > 0), hinh.join(','));
  const footNgay = (await page.locator('#rp-c-ngay-foot').textContent()) || '';
  ca(P('R5b chân biểu đồ ngày nói độ phủ «x/y ngày có usage»'), /\d+\/\d+ ngày có usage/.test(footNgay), footNgay.slice(0, 80));
  await page.screenshot({ path: `${SHOTS}/${ten}-k5-tong-quan.png`, fullPage: true });

  // R6 — tab Theo phiên: STT liên tục qua trang, tìm trên TOÀN tập.
  await page.getByRole('tab', { name: 'Theo phiên' }).click();
  const stt1 = await page.locator('[data-testid=rp-row] td:first-child').allTextContents();
  const soPhien = new Set(api.khoi.map((k) => k.phien)).size;
  ca(P('R6 bảng phiên: STT từ 1 liên tục'), stt1.length > 0 && stt1.every((v, i) => Number(v) === i + 1), `${stt1.length} hàng · ${soPhien} phiên`);
  if (soPhien > 15) {
    await page.locator('button[data-rp=next]').click();
    const stt2 = await page.locator('[data-testid=rp-row] td:first-child').allTextContents();
    ca(P('R6b trang 2 bắt đầu từ 16'), Number(stt2[0]) === 16, stt2.slice(0, 3).join(','));
    await page.locator('button[data-rp=prev]').click();
  }
  const phienCuoi = [...new Set(api.khoi.map((k) => k.phien))].pop();
  await page.fill('#rp-q', phienCuoi.slice(0, 8));
  const khop = await page.locator('[data-testid=rp-row]').count();
  ca(P('R6c tìm theo mã phiên (kể cả phiên KHÔNG ở trang 1) ⟹ đúng 1 hàng'), khop === 1, `${khop} hàng cho ${phienCuoi.slice(0, 8)}`);
  await page.fill('#rp-q', 'zzz-khong-co-phien-nao');
  ca(P('R6d từ khoá vô nghĩa ⟹ «không có phiên khớp»'), (await page.locator('[data-testid=rp-no-match]').count()) === 1);
  await page.fill('#rp-q', '');
  await page.screenshot({ path: `${SHOTS}/${ten}-k5-theo-phien.png`, fullPage: true });

  // R7 — CSV: tải thật, tổng cột «tong» = thẻ Tổng (phạm vi đang chọn: Toàn bộ).
  const [dl] = await Promise.all([page.waitForEvent('download', { timeout: 10000 }).catch(() => null), page.click('[data-testid=rp-csv]')]);
  if (dl) {
    const p = await dl.path();
    const dong = readFileSync(p, 'utf8').replace(/^﻿/, '').trim().split(/\r\n/);
    const head = dong[0].split(',');
    const iT = head.indexOf('tong');
    const tongCsv = dong.slice(1).reduce((a, l) => a + Number(l.split('","')[iT]?.replace(/"/g, '') || 0), 0);
    ca(P('R7 CSV tải được: số dòng = số phiên, tổng cột «tong» = thẻ Tổng'), dong.length - 1 === soPhien && tongCsv === manAll, `${dong.length - 1} dòng · ${tongCsv} vs ${manAll}`);
  } else ca(P('R7 CSV tải được'), false, 'không có sự kiện tải xuống');

  // R8 — tab Nguồn dữ liệu: nói đúng số dòng trùng đã bỏ + tài khoản «chưa quy thuộc».
  await page.getByRole('tab', { name: 'Nguồn dữ liệu' }).click();
  const ng = (await page.locator('[data-testid=rp-nguon]').textContent()) || '';
  const fmtVi = (n) => new Intl.NumberFormat('vi-VN').format(n);
  ca(P('R8 Nguồn: số dòng trùng đã bỏ + số lượt khớp API, nói rõ tài khoản chưa quy thuộc'),
    ng.includes(fmtVi(api.nguon.dong_trung)) && ng.includes(fmtVi(api.nguon.so_luot)) && ng.includes('chưa quy thuộc'), ng.slice(0, 120));
  const qt = api.nguon.quy_thuoc_claude;
  ca(P('R8c Nguồn: tỷ lệ quy thuộc tài khoản Claude «gán/tổng» khớp API'), !!qt && ng.includes(`${fmtVi(qt.da_gan)}/${fmtVi(qt.so_phien)} phiên gán được`), qt ? `${qt.da_gan}/${qt.so_phien}` : 'thiếu');
  ca(P('R8b Nguồn: mỗi kho opencode một dòng, nêu chênh lượt/bộ đếm phiên'), (api.nguon.opencode || []).length > 0 &&
    api.nguon.opencode.every((o) => ng.includes('opencode · ' + o.tai_khoan) && ng.includes(fmtVi(o.input_phien))), (api.nguon.opencode || []).map((o) => o.tai_khoan).join(','));
  await page.screenshot({ path: `${SHOTS}/${ten}-k5-nguon.png`, fullPage: true });
  ca(P('R10 0 lỗi console / trang / yêu cầu trên dữ liệu thật'), loi.length === 0, loi.slice(0, 3).join(' | '));

  // ── ĐỐI CHỨNG GIẢ (page.route) — trang MỚI cùng cookie ──
  const gia = async (body) => {
    const p2 = await ctx.newPage();
    const l2 = theoDoi(p2);
    await p2.route('**/api/usage', (r) => r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(body) }));
    await p2.goto(url.split('?')[0] + '#reports');
    await p2.locator('#rp-kpis .report-kpi').first().waitFor({ timeout: 10000 }).catch(() => {});
    await p2.waitForTimeout(300);
    return { p2, l2 };
  };
  const now = Date.now();
  // R9 — máy chủ đọc lỗi, chưa từng có số ⟹ báo lỗi, KHÔNG hiện 0.
  let { p2 } = await gia({ loading: false, error: 'không đọc được thư mục nhật ký /x', ok_at_ms: null, now_ms: now, data: null });
  let kp = (await p2.locator('#rp-kpis').textContent()) || '';
  ca(P('R9 lỗi đọc, chưa có số ⟹ báo lỗi + «chưa có số liệu», KHÔNG có số 0'),
    ((await p2.locator('[data-testid=rp-notice]').textContent()) || '').includes('không đọc được thư mục nhật ký') && !/\b0\b/.test(kp), kp.slice(0, 80));
  await p2.close();
  // R9b — có số nhưng phạm vi lọc rỗng ⟹ «chưa đo», không «0».
  ({ p2 } = await gia({ loading: false, error: null, ok_at_ms: now, now_ms: now, data: { ...api, khoi: api.khoi.map((k) => ({ ...k, ngay: '2001-01-01' })) } }));
  kp = (await p2.locator('#rp-kpis').textContent()) || '';
  ca(P('R9b phạm vi 30 ngày không có usage ⟹ «chưa đo», không hiện 0'), (await p2.locator('[data-testid=rp-empty]').count()) === 1 && kp.includes('chưa đo') && !/\b0\b/.test(kp.replace('không phải 0', '')), kp.slice(0, 80));
  await p2.close();
  // R11 — lần đọc gần nhất lỗi nhưng còn số cũ ⟹ GIỮ số + nói «dữ liệu CŨ».
  ({ p2 } = await gia({ loading: false, error: 'đọc hỏng giữa chừng', ok_at_ms: now - 600000, now_ms: now, data: api }));
  const nt = (await p2.locator('[data-testid=rp-notice]').textContent()) || '';
  ca(P('R11 lỗi + còn số cũ ⟹ giữ số, nói «dữ liệu CŨ»'), nt.includes('dữ liệu CŨ') && (await p2.locator('[data-testid=rp-k-tong]').count()) === 1, nt.slice(0, 90));
  // R12 — bản ghi thiếu số ⟹ thẻ có dấu «≥» và nói phần thiếu.
  await p2.close();
  const khoiThieu = api.khoi.map((k, i) => (i === api.khoi.length - 1 ? { ...k, n: k.n + 2 } : k));
  ({ p2 } = await gia({ loading: false, error: null, ok_at_ms: now, now_ms: now, data: { ...api, khoi: khoiThieu } }));
  await p2.selectOption('#rp-range', 'all');
  const tk = (await p2.locator('#rp-kpis').textContent()) || '';
  ca(P('R12 có lượt thiếu số ⟹ thẻ ghi «≥» + «lượt thiếu, không cộng»'), tk.includes('≥') && tk.includes('lượt thiếu, không cộng'), tk.slice(0, 120));
  await p2.close();

  // R13 — màn hẹp (điện thoại): không tràn ngang.
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByRole('tab', { name: 'Tổng quan' }).click();
  await page.waitForTimeout(400);
  const tran = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  ca(P('R13 màn 390 px: không tràn ngang'), tran <= 1, `tràn ${tran}px`);
  await page.screenshot({ path: `${SHOTS}/${ten}-k5-hep.png`, fullPage: true });
  await browser.close();
}

await chayEngine('chromium', chromium);
await chayEngine('webkit', webkit);
console.log(`MAU_SO=${soCa} HONG=${sai} KHONG_DO=${khongDo}`);
process.exit(soCa === 0 || khongDo >= 2 ? 2 : sai ? 1 : 0);
