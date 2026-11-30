'use strict';
// Màn «Hoạt động» (K7.2) — dữ liệu THẬT từ `/api/activity`: đuôi nhật ký huba (cảnh báo/lỗi đã GOM theo tên sự kiện, dòng
// mang `via` giữ từng dòng) · tin chủ máy gửi qua Telegram · lượt vòng HỎNG · lệnh gõ gần đây. CHỈ ĐỌC.
// Nguồn nào không đọc được ⟹ nói «chưa đo» kèm lý do, KHÔNG hiện 0. Mọi chuỗi động qua esc().
// K7.3: «Xuất chẩn đoán» = đúng tập đang lọc, tạo tại trình duyệt (không thêm cửa máy chủ).

(function () {
  const $ = (s, r = document) => r.querySelector(s);
  const esc = (v) =>
    String(v ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const NF = new Intl.NumberFormat('vi-VN');
  const POLL_MS = 15000;
  const PAGE = 20;
  const H = { resp: null, err: null, q: '', nguon: 'all', muc: 'all', page: 1, open: {} };

  const NGUON = { log: 'Nhật ký', 'thay-doi': 'Thay đổi', telegram: 'Telegram', vong: 'Vòng chạy', lenh: 'Lệnh' };
  const MUC = { loi: 'Lỗi', 'canh-bao': 'Cảnh báo', 'thong-tin': 'Thông tin' };
  const BUOC = { nhan: 'chờ chạy', chay: 'đang chạy', xong: 'xong', do: 'chạy dở lúc huba tắt', bo: 'bỏ vì quá cũ' };

  const two = (n) => String(n).padStart(2, '0');
  function gio(ms) {
    if (!Number.isFinite(ms)) return '—';
    const d = new Date(ms);
    return `${two(d.getDate())}/${two(d.getMonth() + 1)} ${two(d.getHours())}:${two(d.getMinutes())}:${two(d.getSeconds())}`;
  }
  const kv = (o) => Object.entries(o || {}).map(([k, v]) => `${k}=${typeof v === 'string' ? v : JSON.stringify(v)}`).join(' · ');

  /** Mọi nguồn về MỘT dạng hàng: {key, nguon, muc, t, suKien, chiTiet, goc}. Nguồn không đọc được thì không sinh hàng nào. */
  function hang(d) {
    const out = [];
    const log = d.log || {};
    if (log.doc_duoc) {
      for (const n of log.nhom || []) {
        out.push({
          key: `log:${n.level}:${n.msg}`, nguon: 'log', muc: n.level === 'error' ? 'loi' : 'canh-bao', t: Date.parse(n.cuoi),
          suKien: n.msg, chiTiet: `${NF.format(n.so_lan)} lần${n.so_lan > 1 ? ` · từ ${gio(Date.parse(n.dau))}` : ''}${Object.keys(n.mau || {}).length ? ' · ' + kv(n.mau) : ''}`, goc: n,
        });
      }
      for (const s of log.su_kien || []) {
        const { ts, level, msg, ...rest } = s;
        out.push({ key: `sk:${ts}:${msg}`, nguon: 'thay-doi', muc: level === 'error' ? 'loi' : level === 'warn' ? 'canh-bao' : 'thong-tin', t: Date.parse(ts), suKien: msg, chiTiet: kv(rest), goc: s });
      }
    }
    const tin = d.tin_den || {};
    if (tin.doc_duoc) {
      for (const t of tin.hang || []) {
        out.push({
          key: `tin:${t.update_id}`, nguon: 'telegram', muc: t.buoc === 'do' || t.buoc === 'bo' ? 'canh-bao' : 'thong-tin', t: Date.parse(t.nhan_luc),
          suKien: `${t.loai} · ${BUOC[t.buoc] || t.buoc}`, chiTiet: t.chu, goc: t,
        });
      }
    }
    const runs = d.runs || {};
    if (runs.doc_duoc) {
      for (const r of runs.hang || []) {
        out.push({ key: `run:${r.id}`, nguon: 'vong', muc: 'loi', t: Date.parse(r.started_at), suKien: `${r.adapter}/${r.phase} hỏng`, chiTiet: r.err || '(không có câu lỗi)', goc: r });
      }
    }
    const lenh = d.lenh || {};
    if (lenh.doc_duoc) {
      (lenh.hang || []).forEach((l, i) => {
        out.push({ key: `lenh:${l.ts}:${l.name}:${i}`, nguon: 'lenh', muc: 'thong-tin', t: Date.parse(l.ts), suKien: '/' + l.name, chiTiet: '', goc: l });
      });
    }
    out.sort((a, b) => (b.t || 0) - (a.t || 0));
    return out;
  }

  function loc(all) {
    const q = H.q.trim().toLowerCase();
    return all.filter((r) =>
      (H.nguon === 'all' || r.nguon === H.nguon) &&
      (H.muc === 'all' || r.muc === H.muc) &&
      (!q || [NGUON[r.nguon], MUC[r.muc], r.suKien, r.chiTiet].some((x) => String(x ?? '').toLowerCase().includes(q))));
  }

  async function load() {
    try {
      const r = await fetch('/api/activity', { credentials: 'same-origin', cache: 'no-store' });
      if (r.status === 401) throw new Error('Phiên đăng nhập hết hạn — chạy lại `huba ui` để lấy liên kết mới');
      if (!r.ok) throw new Error('Máy chủ huba trả mã ' + r.status);
      H.resp = await r.json(); H.err = null;
    } catch (e) {
      H.err = e.message.startsWith('Phiên') || e.message.startsWith('Máy chủ') ? e.message : 'Mất kết nối tới huba (' + e.message + ')';
    }
    if ($('#hd-root')) update();
  }

  function shell() {
    return `<div class="page" id="hd-root"><div class="page-top"><div><div class="eyebrow">Hoạt động</div><h1>Việc huba vừa làm và vừa gặp</h1>` +
      `<p>Đuôi nhật ký huba (cảnh báo và lỗi gom theo tên sự kiện), tin gửi qua Telegram, lượt vòng hỏng, lệnh gần đây. Chỉ đọc, làm mới mỗi ${POLL_MS / 1000} giây.</p></div>` +
      `<div class="actions"><button type="button" class="link-button" data-hd-xuat="1" data-testid="hd-xuat">Xuất chẩn đoán (JSON)</button></div></div>` +
      `<div id="hd-notice"></div><div class="summary-grid" id="hd-sum"></div>` +
      `<div class="card"><div class="toolbar"><label class="sr-only" for="hd-q">Tìm trong hoạt động</label>` +
      `<input id="hd-q" type="search" placeholder="Tìm theo sự kiện, chi tiết…" autocomplete="off">` +
      `<label class="sr-only" for="hd-nguon">Nguồn</label><select id="hd-nguon"><option value="all">Mọi nguồn</option>` +
      Object.entries(NGUON).map(([k, v]) => `<option value="${k}">${v}</option>`).join('') + `</select>` +
      `<label class="sr-only" for="hd-muc">Mức</label><select id="hd-muc"><option value="all">Mọi mức</option>` +
      Object.entries(MUC).map(([k, v]) => `<option value="${k}">${v}</option>`).join('') + `</select></div>` +
      `<div id="hd-table" data-testid="hd-table"></div></div><p class="chart-foot" id="hd-foot" data-testid="hd-foot"></p></div>`;
  }

  const the = (nhan, id, so) => `<div class="card summary"><span>${nhan}</span><strong data-testid="${id}">${so}</strong></div>`;
  const chuaDo = '<span class="muted" data-chua="1">chưa đo</span>';

  function update() {
    const resp = H.resp;
    const d = resp && resp.data;
    const n = $('#hd-notice');
    let tb = '';
    if (H.err) tb += `<div class="notice error" role="alert" data-testid="hd-notice">⚠ ${esc(H.err)}${d ? ' — đang hiện dữ liệu CŨ.' : ''}</div>`;
    else if (resp && resp.error) tb += `<div class="notice error" role="alert" data-testid="hd-notice">⚠ Lần đọc gần nhất lỗi: ${esc(resp.error)}.${d ? ' Đang hiện dữ liệu CŨ.' : ''}</div>`;
    if (d) {
      for (const [k, ten] of [['log', 'nhật ký'], ['tin_den', 'sổ tin Telegram'], ['runs', 'sổ lượt vòng'], ['lenh', 'sổ lệnh']]) {
        const b = d[k];
        if (!b || !b.doc_duoc) tb += `<div class="notice error" role="status" data-testid="hd-nguon-hong" data-nguon="${k}">⚠ Chưa đọc được ${ten}: ${esc((b && b.ly_do) || 'không rõ lý do')}</div>`;
      }
    }
    n.innerHTML = tb;
    if (!d) {
      $('#hd-table').innerHTML = `<p data-testid="hd-loading">${resp && resp.loading ? 'Đang đọc hoạt động lần đầu…' : 'Chưa có dữ liệu — xem thông báo phía trên.'}</p>`;
      $('#hd-sum').innerHTML = ''; $('#hd-foot').textContent = '';
      return;
    }
    const log = d.log || {}, tin = d.tin_den || {}, runs = d.runs || {};
    const m = log.muc || {};
    $('#hd-sum').innerHTML =
      the('Lỗi trong khung nhật ký', 'hd-loi', log.doc_duoc ? NF.format(m.error || 0) : chuaDo) +
      the('Cảnh báo trong khung nhật ký', 'hd-canh-bao', log.doc_duoc ? NF.format(m.warn || 0) : chuaDo) +
      the('Tin Telegram còn trong sổ', 'hd-tin', tin.doc_duoc ? NF.format(tin.tong) : chuaDo) +
      the('Lượt vòng hỏng / tổng', 'hd-vong', runs.doc_duoc ? `${NF.format(runs.hong)} / ${NF.format(runs.tong)}` : chuaDo);
    $('#hd-foot').innerHTML = log.doc_duoc
      ? `Nhật ký <code>${esc(log.tep)}</code>: đọc ${NF.format(Math.round(log.khung_bytes / 1024))} KB cuối của ${NF.format(Math.round(log.co_tep / 1024))} KB — ` +
        `<span data-testid="hd-dong">${NF.format(log.dong)}</span> dòng từ ${gio(Date.parse(log.tu))} tới ${gio(Date.parse(log.den))}` +
        ` · <span data-testid="hd-hong">${NF.format(log.hong)}</span> dòng không đọc được` +
        `${log.bo_dau ? ' · bỏ 1 dòng đầu bị khung cắt' : ''}${log.bo_cuoi ? ' · 1 dòng cuối đang ghi dở' : ''}. Hoạt động cũ hơn khung này không hiện ở đây.`
      : '';

    const all = hang(d);
    const rows = loc(all);
    H.rows = rows;
    if (!all.length) { $('#hd-table').innerHTML = '<div class="empty" data-testid="hd-empty"><h2>Chưa có hoạt động nào</h2><p>Các nguồn đọc được đều đang trống.</p></div>'; return; }
    if (!rows.length) { $('#hd-table').innerHTML = '<div class="empty" data-testid="hd-no-match"><h2>Không có hoạt động khớp</h2></div>'; return; }
    const pages = Math.max(1, Math.ceil(rows.length / PAGE));
    H.page = Math.min(Math.max(1, H.page), pages);
    const from = (H.page - 1) * PAGE;
    const tr = rows.slice(from, from + PAGE).map((r, i) =>
      `<tr data-testid="hd-row" data-nguon="${r.nguon}" data-muc="${r.muc}"><td>${from + i + 1}</td><td>${esc(gio(r.t))}</td><td>${esc(NGUON[r.nguon])}</td>` +
      `<td><span class="pill ${r.muc === 'loi' ? 'red' : r.muc === 'canh-bao' ? 'amber' : 'gray'}">${r.muc === 'loi' ? '✕' : r.muc === 'canh-bao' ? '⚠' : 'ℹ'} ${esc(MUC[r.muc])}</span></td>` +
      `<td data-testid="hd-su-kien"><code>${esc(r.suKien)}</code></td>` +
      `<td class="hd-chi-tiet" data-testid="hd-chi-tiet">${esc(r.chiTiet)}` +
      `<details${H.open[r.key] ? ' open' : ''} data-hd-open="${esc(r.key)}"><summary>bản ghi gốc</summary><pre>${esc(JSON.stringify(r.goc, null, 2))}</pre></details></td></tr>`).join('');
    $('#hd-table').innerHTML = `<div class="table-wrap"><table><thead><tr><th>STT</th><th>Thời gian</th><th>Nguồn</th><th>Mức</th><th>Sự kiện</th><th>Chi tiết</th></tr></thead><tbody>${tr}</tbody></table></div>` +
      `<div class="table-footer"><span data-testid="hd-range">Hiện ${from + 1}–${Math.min(from + PAGE, rows.length)} / ${rows.length} hoạt động${rows.length !== all.length ? ` (lọc từ ${all.length})` : ''}</span>` +
      `<div class="pager"><button data-hd="prev"${H.page <= 1 ? ' disabled' : ''}>‹ Trước</button><span class="current" data-testid="hd-page">Trang ${H.page}/${pages}</span><button data-hd="next"${H.page >= pages ? ' disabled' : ''}>Sau ›</button></div></div>`;
  }

  // K7.3 — tệp chẩn đoán: đúng tập ĐANG lọc + phần tóm tắt nguồn (để người nhận biết khung đọc tới đâu, nguồn nào chưa đo).
  function xuat() {
    const d = H.resp && H.resp.data;
    if (!d) return;
    const rows = loc(hang(d));
    const nguon = {};
    for (const k of ['log', 'tin_den', 'runs', 'lenh']) {
      const b = d[k] || {};
      nguon[k] = b.doc_duoc
        ? { doc_duoc: true, ...(k === 'log' ? { tep: b.tep, co_tep: b.co_tep, khung_bytes: b.khung_bytes, dong: b.dong, hong: b.hong, tu: b.tu, den: b.den, muc: b.muc } : {}), ...(k === 'tin_den' ? { tong: b.tong, theo_buoc: b.theo_buoc } : {}), ...(k === 'runs' ? { tong: b.tong, hong: b.hong, do: b.do } : {}) }
        : { doc_duoc: false, ly_do: b.ly_do || null };
    }
    const body = {
      loai: 'huba-chan-doan', xuat_luc: new Date().toISOString(), doc_luc_ms: H.resp.ok_at_ms,
      bo_loc: { tim: H.q, nguon: H.nguon, muc: H.muc }, so_hang: rows.length, nguon,
      hang: rows.map((r) => ({ thoi_gian: Number.isFinite(r.t) ? new Date(r.t).toISOString() : null, nguon: r.nguon, muc: r.muc, su_kien: r.suKien, chi_tiet: r.chiTiet, goc: r.goc })),
    };
    const blob = new Blob([JSON.stringify(body, null, 2)], { type: 'application/json;charset=utf-8' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    const t = new Date();
    a.download = `huba-chan-doan-${t.getFullYear()}${two(t.getMonth() + 1)}${two(t.getDate())}-${two(t.getHours())}${two(t.getMinutes())}.json`;
    document.body.appendChild(a); a.click(); a.remove();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  }

  let timer = null;
  function mount(main) {
    if (!$('#hd-root', main)) {
      main.innerHTML = shell();
      $('#hd-q').value = H.q; $('#hd-nguon').value = H.nguon; $('#hd-muc').value = H.muc;
      update();
    }
    if (!timer) { load(); timer = setInterval(() => { if ($('#hd-root')) load(); }, POLL_MS); }
  }
  document.addEventListener('click', (e) => {
    if (!$('#hd-root')) return;
    if (e.target.closest && e.target.closest('button[data-hd-xuat]')) { xuat(); return; }
    const b = e.target.closest && e.target.closest('button[data-hd]');
    if (b && !b.disabled) { H.page += b.dataset.hd === 'next' ? 1 : -1; update(); }
  });
  document.addEventListener('input', (e) => { if (e.target.id === 'hd-q') { H.q = e.target.value; H.page = 1; update(); } });
  document.addEventListener('change', (e) => {
    if (e.target.id === 'hd-nguon') { H.nguon = e.target.value; H.page = 1; update(); }
    if (e.target.id === 'hd-muc') { H.muc = e.target.value; H.page = 1; update(); }
  });
  document.addEventListener('toggle', (e) => { const k = e.target.dataset && e.target.dataset.hdOpen; if (k) H.open[k] = e.target.open; }, true);
  window.HubaActivity = { mount };
})();
