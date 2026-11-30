'use strict';
// Màn «Báo cáo token» (K5) — dữ liệu THẬT từ `/api/usage` (huba đọc nhật ký Claude, khử trùng mỗi lượt gọi model một lần).
// Phạm vi chủ máy chốt 15/11 (docs/thiet-ke-desktop.md §9): CHỈ đếm token, không tiền, không gọi dịch vụ nào.
// Luật hiển thị: thiếu số ⟹ «chưa đo», KHÔNG hiện 0; ngày không có usage ⟹ khoảng trống trên biểu đồ, không cột 0;
// mọi chuỗi động qua esc(). Khung trang dựng MỘT lần (biểu đồ sống trong đó); làm mới chỉ thay số + bảng.

(function () {
  const $ = (s, r = document) => r.querySelector(s);
  const esc = (v) =>
    String(v ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const NF = new Intl.NumberFormat('vi-VN');
  const N1 = new Intl.NumberFormat('vi-VN', { maximumFractionDigits: 1 });
  const fmt = (n) => (n == null ? '—' : NF.format(n));
  // Rút gọn bằng CHỮ (tỷ/triệu/nghìn): ký hiệu «T» của Intl vi-VN dễ đọc nhầm thành nghìn tỷ. Số đầy đủ nằm ở `title`.
  const fmtc = (n) => {
    if (n == null) return '—';
    const a = Math.abs(n);
    if (a >= 1e9) return N1.format(n / 1e9) + ' tỷ';
    if (a >= 1e6) return N1.format(n / 1e6) + ' triệu';
    if (a >= 1e3) return N1.format(n / 1e3) + ' nghìn';
    return NF.format(n);
  };
  const pct = (a, b) => (b > 0 ? (100 * a / b).toFixed(1).replace('.', ',') + ' %' : '—');
  const PAGE = 15;
  const CHUA_QT = '(chưa quy thuộc)';
  const POLL_MS = 30000;
  const STALE_MS = 180000; // máy chủ làm mới mỗi 60 s ⟹ quá 3 phút không có bản mới = dữ liệu cũ
  const R = { resp: null, netError: null, fetchedAt: 0, range: '30', project: 'all', model: 'all', cli: 'all', acc: 'all', q: '', page: 1, tab: 'tong-quan', charts: {} };

  function data() { return R.resp && R.resp.data ? R.resp.data : null; }

  async function load() {
    try {
      const r = await fetch('/api/usage', { credentials: 'same-origin', cache: 'no-store' });
      if (r.status === 401) R.netError = 'Phiên đăng nhập hết hạn — chạy lại `huba ui` để lấy liên kết mới';
      else if (!r.ok) R.netError = 'Máy chủ huba trả mã ' + r.status;
      else { R.resp = await r.json(); R.netError = null; R.fetchedAt = Date.now(); }
    } catch (e) {
      R.netError = 'Mất kết nối tới huba (' + e.message + ')';
    }
    if ($('#rp-root')) update();
  }

  // ── lọc + cộng ───────────────────────────────────────────────────────────────────────────────────────────────────
  const isoDay = (d) => d.getFullYear() + '-' + String(d.getMonth() + 1).padStart(2, '0') + '-' + String(d.getDate()).padStart(2, '0');
  function fromDay() {
    if (R.range === 'all') return '';
    const d = new Date();
    d.setDate(d.getDate() - (Number(R.range) - 1));
    return isoDay(d);
  }
  function blocks(d) {
    const from = fromDay();
    return d.khoi.filter((k) => {
      if (from && (!k.ngay || k.ngay < from)) return false;
      if (R.model !== 'all' && k.model !== R.model) return false;
      if (R.cli !== 'all' && k.cli !== R.cli) return false;
      if (R.acc !== 'all' && (k.tai_khoan || CHUA_QT) !== R.acc) return false;
      // Dự án quy theo TỪNG khối (cwd của lượt), không theo phiên: một phiên mở từ gốc workspace rồi `cd` vào dự án vẫn tính đúng.
      if (R.project !== 'all' && (k.du_an || '') !== (R.project === '(ngoài)' ? '' : R.project)) return false;
      return true;
    });
  }
  function sum(ks) {
    const t = { n: 0, n_du: 0, n_sub: 0, input: 0, cache_read: 0, cache_write: 0, output: 0, reasoning: 0 };
    for (const k of ks) for (const f in t) t[f] += k[f] || 0;
    t.inTong = t.input + t.cache_read + t.cache_write;
    t.tong = t.inTong + t.output;
    return t;
  }
  function groupBy(ks, key) {
    const m = new Map();
    for (const k of ks) { const g = key(k); if (!m.has(g)) m.set(g, []); m.get(g).push(k); }
    return [...m].map(([g, v]) => [g, sum(v)]);
  }
  function dayAxis(ks) {
    const days = ks.map((k) => k.ngay).filter(Boolean).sort();
    if (!days.length) return [];
    const start = R.range === 'all' ? days[0] : fromDay();
    const out = [];
    const d = new Date(start + 'T00:00:00');
    const end = isoDay(new Date());
    for (let i = 0; i < 3660; i++) { const s = isoDay(d); out.push(s); if (s >= end) break; d.setDate(d.getDate() + 1); }
    return out;
  }

  // ── khung trang (dựng một lần) ───────────────────────────────────────────────────────────────────────────────────
  function shell() {
    const sel = (id, label, opts, cur) => `<label class="report-filter" for="${id}"><span>${label}</span><select id="${id}">` +
      opts.map(([v, t]) => `<option value="${esc(v)}"${cur === v ? ' selected' : ''}>${esc(t)}</option>`).join('') + '</select></label>';
    const chart = (id, title, sub) => `<div class="card report-chart-card"><div class="card-top"><div><h2>${title}</h2><p>${sub}</p></div></div>` +
      `<div class="report-chart" id="${id}" data-testid="${id}"></div><div class="chart-foot" id="${id}-foot"></div></div>`;
    return `<div class="page report-page" id="rp-root"><div class="page-top"><div><div class="eyebrow">Báo cáo token</div><h1>Token đã dùng</h1>` +
      `<p>Đếm từ nhật ký phiên Claude và kho opencode trên máy này — mỗi lượt gọi model tính MỘT lần. Không có tiền, không gọi dịch vụ nào.</p></div>` +
      `<div class="actions"><button type="button" class="link-button" data-rp="csv" data-testid="rp-csv">Xuất CSV</button></div></div>` +
      `<div id="rp-notice"></div>` +
      `<div class="report-filters">${sel('rp-range', 'Khoảng thời gian', [['7', '7 ngày'], ['30', '30 ngày'], ['90', '90 ngày'], ['all', 'Toàn bộ']], R.range)}` +
      `${sel('rp-project', 'Dự án', [['all', 'Mọi dự án']], 'all')}${sel('rp-model', 'Model', [['all', 'Mọi model']], 'all')}` +
      `${sel('rp-cli', 'CLI', [['all', 'Mọi CLI']], 'all')}${sel('rp-acc', 'Tài khoản', [['all', 'Mọi tài khoản']], 'all')}</div>` +
      `<div class="report-tabs" role="tablist">${[['tong-quan', 'Tổng quan'], ['theo-phien', 'Theo phiên'], ['nguon', 'Nguồn dữ liệu']]
        .map(([k, t]) => `<button type="button" role="tab" data-rp-tab="${k}" class="${R.tab === k ? 'active' : ''}" aria-selected="${R.tab === k}">${t}</button>`).join('')}</div>` +
      `<section data-rp-panel="tong-quan"><div class="report-kpis" id="rp-kpis" data-testid="rp-kpis"></div>` +
      `<div class="report-chart-grid">${chart('rp-c-ngay', 'Token theo ngày', 'Chồng: đọc cache · ghi cache · input chưa cache · output')}` +
      `${chart('rp-c-model', 'Theo model', 'Tổng token (input tổng + output)')}` +
      `${chart('rp-c-input', 'Thành phần input', 'Input chưa cache · đọc cache · ghi cache')}` +
      `${chart('rp-c-cache', 'Tỷ lệ đọc cache theo ngày', 'Đọc cache / input tổng — không suy ra tiền')}</div></section>` +
      `<section data-rp-panel="theo-phien" hidden><div class="card report-table"><div class="toolbar"><label class="sr-only" for="rp-q">Tìm phiên</label>` +
      `<input id="rp-q" type="search" placeholder="Tìm theo mã phiên, dự án, thư mục…" autocomplete="off" value="${esc(R.q)}"></div>` +
      `<div id="rp-table" data-testid="rp-table"></div></div></section>` +
      `<section data-rp-panel="nguon" hidden><div class="card" id="rp-nguon" data-testid="rp-nguon"></div></section></div>`;
  }

  function showTab() {
    document.querySelectorAll('[data-rp-panel]').forEach((s) => { s.hidden = s.dataset.rpPanel !== R.tab; });
    document.querySelectorAll('[data-rp-tab]').forEach((b) => { const on = b.dataset.rpTab === R.tab; b.classList.toggle('active', on); b.setAttribute('aria-selected', String(on)); });
    if (R.tab === 'tong-quan') Object.values(R.charts).forEach((c) => c.resize());
  }

  function fillSelect(id, values, cur, allLabel) {
    const el = document.getElementById(id);
    if (!el || document.activeElement === el) return;
    const want = [['all', allLabel], ...values.map((v) => [v, v])];
    const sig = want.map((w) => w[0]).join('\u0001');
    if (el.dataset.sig !== sig) {
      el.innerHTML = want.map(([v, t]) => `<option value="${esc(v)}">${esc(t)}</option>`).join('');
      el.dataset.sig = sig;
    }
    el.value = want.some((w) => w[0] === cur) ? cur : 'all';
  }

  // ── cập nhật số + biểu đồ + bảng ─────────────────────────────────────────────────────────────────────────────────
  function noticeHtml(d) {
    const age = R.resp && R.resp.ok_at_ms != null ? R.resp.now_ms - R.resp.ok_at_ms + (Date.now() - R.fetchedAt) : null;
    const at = R.resp && R.resp.ok_at_ms ? new Date(R.resp.ok_at_ms).toLocaleTimeString('vi-VN') : '';
    if (R.netError) return `<div class="notice error" role="alert" data-testid="rp-notice">⚠ ${esc(R.netError)}${d ? ' — đang hiện dữ liệu CŨ.' : ''}</div>`;
    if (R.resp && R.resp.error) return `<div class="notice error" role="alert" data-testid="rp-notice">⚠ Lần đọc gần nhất lỗi: ${esc(R.resp.error)}.${d ? ` Đang hiện dữ liệu CŨ (đọc tốt lúc ${esc(at)}).` : ''}</div>`;
    if (age != null && age > STALE_MS) return `<div class="notice" role="status" data-testid="rp-notice">Dữ liệu cũ: lần đọc tốt cuối cách đây ${Math.round(age / 1000)} giây.</div>`;
    if (!window.echarts) return '<div class="notice error" role="alert" data-testid="rp-notice">⚠ Không nạp được thư viện biểu đồ (vendor/echarts.min.js) — số liệu vẫn đúng, chỉ thiếu biểu đồ.</div>';
    return '';
  }

  function chartOf(id) {
    if (!window.echarts) return null;
    const el = document.getElementById(id);
    if (!el) return null;
    if (R.charts[id] && R.charts[id].getDom() !== el) { R.charts[id].dispose(); delete R.charts[id]; }
    if (!R.charts[id]) R.charts[id] = window.echarts.init(el, null, { renderer: 'svg' });
    return R.charts[id];
  }
  const COLORS = ['#2f7d5b', '#8fc3a9', '#d9a441', '#4d6b8a', '#b45f5f', '#7b6fb0', '#5aa0a8'];
  const axisFmt = { formatter: (v) => fmtc(v) };
  const tip = { trigger: 'axis', valueFormatter: (v) => (v == null ? 'chưa có usage' : fmt(v)) };

  function drawCharts(ks) {
    const hep = window.innerWidth < 700;
    R.hep = hep;
    const days = dayAxis(ks);
    const byDay = new Map(groupBy(ks, (k) => k.ngay));
    const at = (d, f) => (byDay.has(d) ? byDay.get(d)[f] : null); // ngày trống ⟹ null (khoảng trống), không 0
    const empty = ks.length === 0;
    const foot = (id, s) => { const e = document.getElementById(id + '-foot'); if (e) e.textContent = s; };
    let c = chartOf('rp-c-ngay');
    if (c) c.setOption({
      // Chú thích ở TRÊN + trục tự ẩn nhãn chồng: ở 390 px chú thích dưới từng đè lên nhãn ngày (nghiệm thu bằng mắt 30/11).
      color: COLORS, tooltip: tip, legend: { top: 0 }, grid: { left: 56, right: 12, top: hep ? 56 : 36, bottom: 28 },
      xAxis: { type: 'category', data: days, axisLabel: { hideOverlap: true } }, yAxis: { type: 'value', axisLabel: axisFmt },
      series: [['Đọc cache', 'cache_read'], ['Ghi cache', 'cache_write'], ['Input chưa cache', 'input'], ['Output', 'output']]
        .map(([n, f]) => ({ name: n, type: 'bar', stack: 't', data: days.map((d) => at(d, f)) })),
    }, true);
    const thieuNgay = days.filter((d) => !byDay.has(d)).length;
    foot('rp-c-ngay', empty ? 'Chưa có usage trong phạm vi lọc.' : `${days.length - thieuNgay}/${days.length} ngày có usage — ngày trống để trống, không vẽ 0.`);
    const byModel = groupBy(ks, (k) => k.model).sort((a, b) => b[1].tong - a[1].tong);
    c = chartOf('rp-c-model');
    if (c) c.setOption({
      color: COLORS, tooltip: { ...tip, trigger: 'item' }, grid: { left: 130, right: 16, top: 8, bottom: 24 },
      xAxis: { type: 'value', axisLabel: axisFmt }, yAxis: { type: 'category', data: byModel.map((m) => m[0]).reverse() },
      series: [{ type: 'bar', name: 'Tổng token', data: byModel.map((m) => m[1].tong).reverse() }],
    }, true);
    foot('rp-c-model', empty ? 'Chưa có usage.' : `${byModel.length} model · ${fmt(ks.reduce((a, k) => a + k.n_du, 0))} lượt đủ số.`);
    const t = sum(ks);
    c = chartOf('rp-c-input');
    if (c) c.setOption({
      color: COLORS, tooltip: { trigger: 'item', valueFormatter: fmt }, legend: { bottom: 0 },
      // Màn hẹp: bỏ nhãn quanh vòng (từng chồng lên nhau + lên chú thích ở 390 px) — chú thích + tooltip đủ nói.
      series: [{ type: 'pie', radius: ['45%', '70%'], center: ['50%', '45%'], label: hep ? { show: false } : { formatter: (p) => p.name + '\n' + p.percent + ' %' },
        data: empty ? [] : [{ name: 'Đọc cache', value: t.cache_read }, { name: 'Ghi cache', value: t.cache_write }, { name: 'Input chưa cache', value: t.input }] }],
    }, true);
    foot('rp-c-input', empty ? 'Chưa có usage.' : `Input tổng ${fmt(t.inTong)} token.`);
    c = chartOf('rp-c-cache');
    if (c) c.setOption({
      color: COLORS, tooltip: { trigger: 'axis', valueFormatter: (v) => (v == null ? 'chưa có usage' : v.toFixed(1) + ' %') },
      grid: { left: 48, right: 12, top: 12, bottom: 28 }, xAxis: { type: 'category', data: days, axisLabel: { hideOverlap: true } },
      yAxis: { type: 'value', min: 0, max: 100, axisLabel: { formatter: '{value} %' } },
      series: [{ type: 'line', name: 'Tỷ lệ đọc cache', connectNulls: false, data: days.map((d) => {
        const v = byDay.get(d); return v && v.inTong > 0 ? +(100 * v.cache_read / v.inTong).toFixed(2) : null;
      }) }],
    }, true);
    foot('rp-c-cache', empty ? 'Chưa có usage.' : `Toàn phạm vi: ${pct(t.cache_read, t.inTong)}.`);
  }

  function kpisHtml(ks) {
    const t = sum(ks);
    if (ks.length === 0) return '<div class="card report-kpi" data-testid="rp-empty"><span>Tổng token</span><strong>chưa đo</strong><small>Chưa có usage trong phạm vi lọc — không phải 0.</small></div>';
    if (t.n_du === 0) {
      // Có lượt nhưng KHÔNG lượt nào đủ số (lỗi / đang chạy) ⟹ «chưa đo», không phải «≥ 0» (đo 30/11: acc10 có 2 lượt đều lỗi).
      return `<div class="card report-kpi" data-testid="rp-empty"><span>Tổng token</span><strong>chưa đo</strong><small>${fmt(t.n)} lượt trong phạm vi, không lượt nào có đủ số (lỗi hoặc đang chạy) — không phải 0.</small></div>`;
    }
    const thieu = t.n - t.n_du;
    const ge = thieu > 0 ? '≥ ' : '';
    const k = (label, v, small, tid) => `<div class="card report-kpi"><span>${label}</span><strong data-testid="${tid}" title="${esc(fmt(v))}">${ge}${fmtc(v)}</strong><small>${small}</small></div>`;
    return k('Tổng token', t.tong, `${fmt(t.n_du)}/${fmt(t.n)} lượt đủ số${thieu ? ` · ${fmt(thieu)} lượt thiếu, không cộng` : ''}`, 'rp-k-tong') +
      k('Input tổng', t.inTong, `chưa cache ${fmtc(t.input)} · ghi cache ${fmtc(t.cache_write)}`, 'rp-k-input') +
      k('Output', t.output, `${fmt(t.n_sub)} lượt của subagent${t.reasoning ? ` · reasoning ${fmtc(t.reasoning)} khai riêng, chưa cộng` : ''}`, 'rp-k-output') +
      k('Đọc cache', t.cache_read, `tỷ lệ đọc cache ${pct(t.cache_read, t.inTong)}`, 'rp-k-cache');
  }

  function sessionRows(d, ks) {
    return groupBy(ks, (k) => k.phien).map(([id, t]) => {
      const p = d.phien[id] || {};
      const k0 = ks.find((k) => k.phien === id) || {};
      return { id, du_an: p.du_an || '', cwd: p.cwd || '', cuoi: p.ts_cuoi || '', cli: k0.cli || '', acc: k0.tai_khoan || CHUA_QT, t };
    }).sort((a, b) => b.t.tong - a.t.tong);
  }
  function tableHtml(rows) {
    const q = R.q.trim().toLowerCase();
    const all = q ? rows.filter((r) => [r.id, r.du_an, r.cwd].some((f) => f.toLowerCase().includes(q))) : rows;
    if (!rows.length) return '<div class="empty" data-testid="rp-no-rows"><h2>Chưa có usage trong phạm vi lọc</h2></div>';
    if (!all.length) return '<div class="empty" data-testid="rp-no-match"><h2>Không có phiên khớp từ khoá</h2></div>';
    const pages = Math.max(1, Math.ceil(all.length / PAGE));
    if (R.page > pages) R.page = pages;
    const from = (R.page - 1) * PAGE;
    const tr = all.slice(from, from + PAGE).map((r, i) => `<tr data-testid="rp-row"><td>${from + i + 1}</td>` +
      `<td><a href="#chat/${encodeURIComponent(r.id)}"><code>${esc(r.id.slice(0, 8))}</code></a></td><td>${esc(r.du_an || '(ngoài)')}</td>` +
      `<td title="${esc(r.cwd)}">${esc(r.cwd.split('/').filter(Boolean).slice(-2).join('/'))}</td><td>${esc(r.cli)}<br><small>${esc(r.acc)}</small></td>` +
      `<td>${fmt(r.t.n_du)}/${fmt(r.t.n)}</td><td>${fmt(r.t.inTong)}</td><td>${fmt(r.t.output)}</td><td>${fmt(r.t.cache_read)}</td><td><b>${fmt(r.t.tong)}</b></td>` +
      `<td title="${esc(r.cuoi)}">${r.cuoi ? esc(new Date(r.cuoi).toLocaleString('vi-VN')) : '—'}</td></tr>`).join('');
    return `<div class="table-wrap"><table><thead><tr><th>STT</th><th>Phiên</th><th>Dự án</th><th>Thư mục</th><th>CLI · tài khoản</th><th>Lượt đủ/tổng</th><th>Input tổng</th><th>Output</th><th>Đọc cache</th><th>Tổng</th><th>Lượt cuối</th></tr></thead><tbody>${tr}</tbody></table></div>` +
      `<div class="table-footer"><span data-testid="rp-range">Hiện ${from + 1}–${Math.min(from + PAGE, all.length)} / ${all.length} phiên${all.length !== rows.length ? ` (lọc từ ${rows.length})` : ''}</span>` +
      `<div class="pager"><button data-rp="prev"${R.page <= 1 ? ' disabled' : ''}>‹ Trước</button><span class="current" data-testid="rp-page">Trang ${R.page}/${pages}</span><button data-rp="next"${R.page >= pages ? ' disabled' : ''}>Sau ›</button></div></div>`;
  }

  function nguonHtml(d) {
    const n = d.nguon;
    const row = (k, v) => `<dt>${k}</dt><dd>${v}</dd>`;
    const oc = (n.opencode || []).map((o) => row(`opencode · ${esc(o.tai_khoan)}`, o.loi
      ? `<b class="report-partial">không đọc được kho: ${esc(o.loi)}</b>`
      : `${fmt(o.so_luot)} lượt (${fmt(o.luot_thieu)} thiếu số) · ${fmt(o.so_phien)} phiên · input theo lượt ${fmt(o.input_luot)} / bộ đếm phiên ${fmt(o.input_phien)}` +
        `${o.input_phien !== o.input_luot ? ` <small class="report-partial">— chênh ${fmt(Math.abs(o.input_phien - o.input_luot))}: lượt cũ không còn trong kho, KHÔNG tính</small>` : ''}`)).join('');
    return `<dl class="meta">${row('Nguồn Claude', 'Nhật ký phiên Claude CLI (.jsonl) — cả subagent')}` +
      row('Tệp đã đọc', `${fmt(n.so_tep)}${n.tep_loi ? ` · <b class="report-partial">${fmt(n.tep_loi)} tệp không đọc được</b>` : ''}`) +
      row('Dòng có usage', fmt(n.dong_co_usage)) +
      row('Dòng trùng đã bỏ', `${fmt(n.dong_trung)} <small>(CLI ghi một dòng cho mỗi khối nội dung của cùng một lượt)</small>`) +
      row('Lượt gọi model', `${fmt(n.so_luot)} · đủ số ${fmt(n.so_luot_du)}`) +
      row('Cùng lượt khác số', `${fmt(n.xung_dot)} <small>(giữ bản ghi sau)</small>`) +
      row('Dòng hỏng', fmt(n.dong_hong)) + row('Dòng CLI tự sinh', `${fmt(n.dong_synthetic)} <small>(không phải lượt gọi model, không tính)</small>`) +
      row('Lượt không có mã', fmt(n.dong_khong_id)) + row('Lượt không đọc được ngày', fmt(n.khong_ngay)) +
      row('Khoảng dữ liệu', `${esc(n.ts_dau ? new Date(n.ts_dau).toLocaleString('vi-VN') : '—')} → ${esc(n.ts_cuoi ? new Date(n.ts_cuoi).toLocaleString('vi-VN') : '—')}`) +
      row('Múi giờ chia ngày', esc(n.mui_gio)) + row('Tài khoản', esc(n.tai_khoan)) +
      (n.quy_thuoc_claude ? row('Quy thuộc tài khoản (Claude)', `${fmt(n.quy_thuoc_claude.da_gan)}/${fmt(n.quy_thuoc_claude.so_phien)} phiên gán được` +
        ` <small>(theo session-env/file-history riêng của từng acc · ${fmt(n.quy_thuoc_claude.nhieu_acc)} phiên có dấu vết ở nhiều acc ⟹ không đoán` +
        `${n.quy_thuoc_claude.bo_symlink ? ` · bỏ ${fmt(n.quy_thuoc_claude.bo_symlink)} thư mục là symlink` : ''})</small>`) : '') +
      oc + row('Đọc lúc', R.resp && R.resp.ok_at_ms ? esc(new Date(R.resp.ok_at_ms).toLocaleTimeString('vi-VN')) : '—') + '</dl>' +
      '<p class="chart-foot">opencode: đếm theo từng lượt trong kho; «reasoning» khai riêng, chưa biết có nằm trong output nên không cộng vào tổng.</p>';
  }

  function update() {
    const d = data();
    const nt = $('#rp-notice');
    if (nt) nt.innerHTML = noticeHtml(d);
    if (!d) {
      const wait = R.resp && R.resp.loading ? 'Đang đọc nhật ký lần đầu (có thể mất vài giây)…' : 'Chưa có số liệu — xem thông báo phía trên.';
      $('#rp-kpis').innerHTML = `<div class="card report-kpi" data-testid="rp-loading"><span>Tổng token</span><strong>…</strong><small>${esc(wait)}</small></div>`;
      $('#rp-table').innerHTML = `<p>${esc(wait)}</p>`;
      $('#rp-nguon').innerHTML = `<p>${esc(wait)}</p>`;
      return;
    }
    const projects = [...new Set(d.khoi.map((k) => k.du_an || '(ngoài)'))].sort();
    const models = [...new Set(d.khoi.map((k) => k.model))].sort();
    fillSelect('rp-project', projects, R.project, 'Mọi dự án');
    fillSelect('rp-model', models, R.model, 'Mọi model');
    fillSelect('rp-cli', [...new Set(d.khoi.map((k) => k.cli))].sort(), R.cli, 'Mọi CLI');
    fillSelect('rp-acc', [...new Set(d.khoi.map((k) => k.tai_khoan || CHUA_QT))].sort(), R.acc, 'Mọi tài khoản');
    const ks = blocks(d);
    $('#rp-kpis').innerHTML = kpisHtml(ks);
    drawCharts(ks);
    R.rows = sessionRows(d, ks);
    $('#rp-table').innerHTML = tableHtml(R.rows);
    $('#rp-nguon').innerHTML = nguonHtml(d);
  }

  function csv() {
    const rows = R.rows || [];
    const q = (s) => '"' + String(s).replace(/"/g, '""') + '"';
    const head = ['phien', 'du_an', 'cwd', 'cli', 'tai_khoan', 'luot_du', 'luot', 'input_chua_cache', 'doc_cache', 'ghi_cache', 'input_tong', 'output', 'tong', 'luot_cuoi'];
    const body = rows.map((r) => [r.id, r.du_an, r.cwd, r.cli, r.acc, r.t.n_du, r.t.n, r.t.input, r.t.cache_read, r.t.cache_write, r.t.inTong, r.t.output, r.t.tong, r.cuoi].map(q).join(','));
    const blob = new Blob(['﻿' + [head.join(','), ...body].join('\r\n')], { type: 'text/csv;charset=utf-8' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = `huba-token-${R.range}-ngay-${isoDay(new Date())}.csv`;
    document.body.appendChild(a); a.click(); a.remove();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  }

  let timer = null;
  function mount(main) {
    if (!$('#rp-root', main)) {
      Object.values(R.charts).forEach((c) => c.dispose());
      R.charts = {};
      main.innerHTML = shell();
      showTab();
      update();
    }
    // Khung đã có ⟹ KHÔNG vẽ lại: app.js gọi mount mỗi 5 giây (nhịp danh sách phiên), vẽ lại sẽ làm biểu đồ chạy hiệu ứng liên tục.
    // Số liệu đổi khi `load()` của màn này nhận bản mới.
    if (!timer) { load(); timer = setInterval(() => { if ($('#rp-root')) load(); }, POLL_MS); }
  }

  document.addEventListener('change', (e) => {
    if (!$('#rp-root')) return;
    const id = e.target.id;
    if (id === 'rp-range') R.range = e.target.value;
    else if (id === 'rp-project') R.project = e.target.value;
    else if (id === 'rp-model') R.model = e.target.value;
    else if (id === 'rp-cli') R.cli = e.target.value;
    else if (id === 'rp-acc') R.acc = e.target.value;
    else return;
    R.page = 1; update();
  });
  document.addEventListener('input', (e) => { if (e.target.id === 'rp-q') { R.q = e.target.value; R.page = 1; $('#rp-table').innerHTML = tableHtml(R.rows || []); } });
  document.addEventListener('click', (e) => {
    if (!$('#rp-root')) return;
    const t = e.target.closest('[data-rp-tab]');
    if (t) { R.tab = t.dataset.rpTab; showTab(); return; }
    const b = e.target.closest('[data-rp]');
    if (!b || b.disabled) return;
    if (b.dataset.rp === 'csv') { csv(); return; }
    R.page += b.dataset.rp === 'next' ? 1 : -1;
    $('#rp-table').innerHTML = tableHtml(R.rows || []);
  });
  window.addEventListener('resize', () => {
    const hep = window.innerWidth < 700;
    if (hep !== R.hep && $('#rp-root') && data()) { R.hep = hep; update(); } // qua ngưỡng: vẽ lại cấu hình (nhãn/chú thích), không chỉ co giãn
    Object.values(R.charts).forEach((c) => c.resize());
  });

  window.HubaReports = { mount };
})();
