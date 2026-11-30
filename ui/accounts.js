'use strict';
// Màn «Tài khoản & model» (K6.2) — dữ liệu THẬT từ `/api/accounts` (+ `/api/sessions` đếm phiên, + `/api/usage` token 7 ngày).
// Chỉ ĐỌC ở bước này; thêm/sửa/khoá vẫn ở `huba accounts` (K6.3+ sẽ đưa vào đây).
// Hạn mức là SỐ CHẾT nếu cũ (CLAUDE.md): bản đọc CŨ ⟺ tuổi > thời gian còn lại tới lúc đặt lại ⟹ ghi «cũ», không trình bày như số sống.
// Không có số ⟹ «chưa đo được», KHÔNG hiện 0 %. Mọi chuỗi động qua esc().

(function () {
  const $ = (s, r = document) => r.querySelector(s);
  const esc = (v) =>
    String(v ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const NF = new Intl.NumberFormat('vi-VN');
  const N1 = new Intl.NumberFormat('vi-VN', { maximumFractionDigits: 1 });
  const fmtc = (n) => {
    const a = Math.abs(n);
    if (a >= 1e9) return N1.format(n / 1e9) + ' tỷ';
    if (a >= 1e6) return N1.format(n / 1e6) + ' triệu';
    if (a >= 1e3) return N1.format(n / 1e3) + ' nghìn';
    return NF.format(n);
  };
  const POLL_MS = 15000;
  const A = { acc: null, ses: null, use: null, err: null, fetchedAt: 0, q: '', open: {}, busy: null, kq: null, edit: null, nhap: null, trang: null };

  // K6.3 khoá / mở khoá — cửa ghi là `accounts::set_locked` (chung với Telegram và `huba accounts`). Hỏi xác nhận trước:
  // khoá ⟹ huba thôi tự chọn / tự mở phiên trên tài khoản ấy. Kết quả nói NGUYÊN VĂN lời máy chủ; lỗi thì không đổi gì trên màn.
  // K6.4 đổi model / effort — cửa ghi `accounts::doi_model_effort` (cấu hình trước, settings.json của tài khoản sau).
  const MUC = { claude: ['low', 'medium', 'high', 'xhigh', 'max'], opencode: ['default', 'low', 'high', 'max'] };
  async function luuModel(ten) {
    if (A.busy) return;
    const model = ($('#ac-model') || {}).value ?? '';
    const effort = ($('#ac-effort') || {}).value ?? '';
    A.busy = ten; A.kq = null;
    A.nhap = { model, effort }; // bản nháp sống RIÊNG khỏi việc vẽ lại: bị từ chối thì ô vẫn giữ đúng chữ vừa gõ
    try {
      const r = await fetch('/api/accounts/' + encodeURIComponent(ten) + '/model', {
        method: 'POST', credentials: 'same-origin', cache: 'no-store',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ model: model.trim() || null, effort: effort || null }),
      });
      const j = await r.json().catch(() => ({}));
      A.kq = r.ok ? { ok: true, msg: (j.data && j.data.message) || 'Đã lưu.' } : { ok: false, msg: j.error || 'Máy chủ huba trả mã ' + r.status };
      if (r.ok) { A.edit = null; A.nhap = null; } // lỗi ⟹ GIỮ biểu mẫu với chữ đang gõ để sửa lại
    } catch (e) {
      A.kq = { ok: false, msg: 'Mất kết nối tới huba (' + e.message + ') — chưa rõ đã lưu hay chưa; xem lại sau lần làm mới.' };
    }
    A.busy = null;
    A.dangVe = true; update(); A.dangVe = false;
    await load();
  }
  function modelCell(a) {
    if (A.edit !== a.name) {
      return `${esc(a.model || 'mặc định của CLI')}${a.effort ? `<br><small>effort ${esc(a.effort)}</small>` : ''}` +
        (a.in_config ? `<br><button type="button" class="link-button" data-ac-sua="${esc(a.name)}"${A.busy || A.edit ? ' disabled' : ''}>Sửa</button>` : '');
    }
    const muc = MUC[a.cli] || MUC.claude;
    return `<div class="ac-edit" data-testid="ac-edit"><label class="sr-only" for="ac-model">Model</label>` +
      `<input id="ac-model" value="${esc(A.nhap ? A.nhap.model : a.model || '')}" placeholder="trống = mặc định của CLI" autocomplete="off">` +
      `<label class="sr-only" for="ac-effort">Effort</label><select id="ac-effort"><option value="">effort mặc định</option>` +
      muc.map((m) => `<option value="${m}"${(A.nhap ? A.nhap.effort : a.effort) === m ? ' selected' : ''}>${m}</option>`).join('') + `</select>` +
      `<div><button type="button" data-ac-luu="${esc(a.name)}"${A.busy ? ' disabled' : ''}>${A.busy === a.name ? 'Đang lưu…' : 'Lưu'}</button> ` +
      `<button type="button" class="link-button" data-ac-huy="1">Huỷ</button></div></div>`;
  }

  // K6.5 thêm tài khoản · đăng nhập: bật trang `huba accounts` (đã có, đủ luồng) và đưa LIÊN KẾT để bấm — không chép luồng ấy vào đây.
  // Liên kết thay vì tự mở cửa sổ: mở sau một yêu cầu mạng thì trình duyệt chặn popup.
  async function moTrang() {
    if (A.busy) return;
    A.busy = '(trang)'; A.trang = null; A.kq = null; A.dangVe = true; update(); A.dangVe = false;
    try {
      const r = await fetch('/api/accounts-page/open', { method: 'POST', credentials: 'same-origin', cache: 'no-store', headers: { 'Content-Type': 'application/json' }, body: '{}' });
      const j = await r.json().catch(() => ({}));
      if (r.ok && j.data && j.data.url) A.trang = j.data.url;
      else A.kq = { ok: false, msg: j.error || 'Máy chủ huba trả mã ' + r.status };
    } catch (e) {
      A.kq = { ok: false, msg: 'Mất kết nối tới huba (' + e.message + ')' };
    }
    A.busy = null; A.dangVe = true; update(); A.dangVe = false;
  }

  async function doiKhoa(ten, khoa) {
    if (A.busy) return;
    const hoi = khoa
      ? `Khoá ${ten}? huba sẽ thôi tự chọn và tự mở phiên trên tài khoản này (phiên đang chạy không bị đóng).`
      : `Mở khoá ${ten}? huba sẽ dùng lại tài khoản này.`;
    if (!window.confirm(hoi)) return;
    A.busy = ten; A.kq = null; update();
    try {
      const r = await fetch('/api/accounts/' + encodeURIComponent(ten) + '/lock', {
        method: 'POST', credentials: 'same-origin', cache: 'no-store',
        headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ locked: khoa }),
      });
      const j = await r.json().catch(() => ({}));
      A.kq = r.ok ? { ok: true, msg: (j.data && j.data.message) || 'Đã đổi.' } : { ok: false, msg: j.error || 'Máy chủ huba trả mã ' + r.status };
    } catch (e) {
      A.kq = { ok: false, msg: 'Mất kết nối tới huba (' + e.message + ') — chưa rõ đã đổi hay chưa; xem lại cột khoá sau lần làm mới.' };
    }
    A.busy = null;
    await load();
  }

  async function getJson(url) {
    const r = await fetch(url, { credentials: 'same-origin', cache: 'no-store' });
    if (r.status === 401) throw new Error('Phiên đăng nhập hết hạn — chạy lại `huba ui` để lấy liên kết mới');
    if (!r.ok) throw new Error('Máy chủ huba trả mã ' + r.status);
    return r.json();
  }
  async function load() {
    try {
      const [acc, ses, use] = await Promise.all([getJson('/api/accounts'), getJson('/api/sessions').catch(() => null), getJson('/api/usage').catch(() => null)]);
      A.acc = acc; A.ses = ses; A.use = use; A.err = null; A.fetchedAt = Date.now();
    } catch (e) {
      A.err = e.message.startsWith('Phiên') || e.message.startsWith('Máy chủ') ? e.message : 'Mất kết nối tới huba (' + e.message + ')';
    }
    if ($('#ac-root')) update();
  }

  const ago = (ms) => {
    const s = Math.max(0, Math.round(ms / 1000));
    if (s < 60) return s + ' giây';
    if (s < 3600) return Math.floor(s / 60) + ' phút';
    if (s < 86400) return Math.floor(s / 3600) + ' giờ';
    return Math.floor(s / 86400) + ' ngày';
  };
  /**
   * Một ô hạn mức: % + tuổi. Cũ ⟺ tuổi > thời gian còn lại tới lúc đặt lại. Nguồn KHÔNG có mốc đặt lại ⟹ xét theo độ dài
   * cửa sổ (`cuaSoMs`): đọc lâu hơn cả một cửa sổ thì chắc chắn cửa sổ ấy đã qua (đo 30/11: «5 giờ · 0 % · đọc 16 giờ trước»
   * từng KHÔNG bị gắn «cũ» vì thiếu mốc).
   */
  function quotaCell(nhan, pct, resetsAt, fetchedMs, why, cuaSoMs) {
    if (pct == null) return `<div data-q="khong-do"><small>${nhan}:</small> <span class="muted">chưa đo được</span>${why ? `<br><small class="muted">${esc(why)}</small>` : ''}</div>`;
    const now = Date.now();
    const age = fetchedMs ? now - fetchedMs : null;
    const reset = Date.parse(resetsAt || '');
    const con = reset ? reset - now : null;
    const cu = age == null || (con != null ? age > con : age > cuaSoMs);
    return `<div><small>${nhan}:</small> <b>${esc(pct)} %</b>${cu ? ' <span class="pill amber" data-q="cu">cũ</span>' : ''}<br><small>đọc ${age == null ? '?' : ago(age)} trước` +
      `${reset ? ` · đặt lại ${con > 0 ? 'sau ' + ago(con) : 'đã qua'}` : ' · không rõ lúc đặt lại'}</small></div>`;
  }

  function shell() {
    return `<div class="page" id="ac-root"><div class="page-top"><div><div class="eyebrow">Tài khoản & model</div><h1>Tài khoản trên máy này</h1>` +
      `<p>Đọc từ cấu hình huba + sổ của từng CLI, làm mới mỗi ${POLL_MS / 1000} giây. Khoá / mở khoá, sửa model · effort ngay tại đây.</p></div>` +
      `<div class="actions"><button type="button" class="link-button" data-ac-mo-trang="1" data-testid="ac-mo-trang">Thêm tài khoản · đăng nhập…</button></div></div>` +
      `<div id="ac-notice"></div><div class="summary-grid" id="ac-sum"></div>` +
      `<div class="card"><div class="toolbar"><label class="sr-only" for="ac-q">Tìm tài khoản</label>` +
      `<input id="ac-q" type="search" placeholder="Tìm theo tên, CLI, model…" autocomplete="off"></div><div id="ac-table" data-testid="ac-table"></div></div></div>`;
  }

  function update() {
    const d = A.acc && A.acc.data;
    const n = $('#ac-notice');
    const trang = A.trang ? `<div class="notice info" role="status" data-testid="ac-trang">Trang quản lý đã bật: <a href="${esc(A.trang)}" target="_blank" rel="noopener noreferrer" data-testid="ac-trang-link">mở trang thêm tài khoản · đăng nhập</a> <small>(vé trong liên kết chỉ dùng MỘT lần; tắt <code>huba ui</code> thì trang ấy cũng tắt)</small></div>` : '';
    const kq = trang + (A.kq ? `<div class="notice ${A.kq.ok ? 'info' : 'error'}" role="status" data-testid="ac-kq" data-ok="${A.kq.ok ? 1 : 0}">${esc(A.kq.msg)}</div>` : '');
    if (A.err) n.innerHTML = kq + `<div class="notice error" role="alert" data-testid="ac-notice">⚠ ${esc(A.err)}${d ? ' — đang hiện dữ liệu CŨ.' : ''}</div>`;
    else if (A.acc && A.acc.error) n.innerHTML = kq + `<div class="notice error" role="alert" data-testid="ac-notice">⚠ Lần đọc gần nhất lỗi: ${esc(A.acc.error)}.${d ? ' Đang hiện dữ liệu CŨ.' : ''}</div>`;
    else n.innerHTML = kq;
    if (!d) {
      $('#ac-table').innerHTML = `<p data-testid="ac-loading">${A.acc && A.acc.loading ? 'Đang đọc danh sách tài khoản lần đầu…' : 'Chưa có dữ liệu — xem thông báo phía trên.'}</p>`;
      $('#ac-sum').innerHTML = '';
      return;
    }
    const accs = d.accounts;
    // Danh sách phiên chưa đọc xong / lỗi ⟹ «chưa đọc», KHÔNG đếm thành 0 (0 là một sự thật, «chưa đọc» là không biết).
    const dsPhien = A.ses && A.ses.data && Array.isArray(A.ses.data.sessions) ? A.ses.data.sessions : null;
    const phien = {};
    for (const s of dsPhien || []) if (s.account) phien[s.account] = (phien[s.account] || 0) + 1;
    const tok = {};
    let coUsage = false;
    if (A.use && A.use.data) {
      coUsage = true;
      const from = new Date(); from.setDate(from.getDate() - 6);
      const f = from.getFullYear() + '-' + String(from.getMonth() + 1).padStart(2, '0') + '-' + String(from.getDate()).padStart(2, '0');
      for (const k of A.use.data.khoi) if (k.tai_khoan && k.ngay >= f) tok[k.tai_khoan] = (tok[k.tai_khoan] || 0) + k.input + k.cache_read + k.cache_write + k.output;
    }
    const dung = accs.filter((a) => !a.locked).length;
    const hong = accs.filter((a) => a.checks.ok < a.checks.total).length;
    $('#ac-sum').innerHTML = `<div class="card summary"><span>Tài khoản</span><strong data-testid="ac-n">${accs.length}</strong></div>` +
      `<div class="card summary"><span>Đang dùng được (không khoá)</span><strong data-testid="ac-mo">${dung}</strong></div>` +
      `<div class="card summary"><span>Có mục chẩn đoán chưa đạt</span><strong data-testid="ac-hong">${hong}</strong></div>`;
    // Đang sửa ⟹ KHÔNG vẽ lại bảng theo nhịp làm mới (mất chữ đang gõ). Chỉ vẽ lại khi chính thao tác của biểu mẫu yêu cầu.
    if (A.edit && $('#ac-model') && !A.dangVe) return;
    const q = A.q.trim().toLowerCase();
    const rows = accs.filter((a) => !q || [a.name, a.cli, a.model, a.launch, a.effort].some((x) => String(x ?? '').toLowerCase().includes(q)));
    if (!rows.length) { $('#ac-table').innerHTML = '<div class="empty" data-testid="ac-no-match"><h2>Không có tài khoản khớp</h2></div>'; return; }
    const tr = rows.map((a, i) => {
      const qq = a.quota;
      const han = a.cli !== 'claude'
        ? '<span class="muted" data-q="khong-ap-dung">không áp dụng</span>'
        : quotaCell('Tuần', qq && qq.week_pct, qq && qq.week_resets_at, qq && qq.fetched_at_ms, qq && qq.why_unknown, 7 * 86400e3) +
          (qq && qq.week_pct == null && qq.hour5_pct == null ? '' : quotaCell('5 giờ', qq && qq.hour5_pct, qq && qq.hour5_resets_at, qq && qq.fetched_at_ms, null, 5 * 3600e3));
      const pr = a.checks.problems;
      const cd = `<span class="pill ${pr.length ? 'amber' : ''}" data-testid="ac-cd">${a.checks.ok}/${a.checks.total}</span>` +
        (pr.length ? `<details${A.open[a.name] ? ' open' : ''} data-ac-open="${esc(a.name)}"><summary>${pr.length} mục</summary><ul class="tight">${pr.map((p) => `<li>${esc(p.text)}</li>`).join('')}</ul></details>` : '');
      return `<tr data-testid="ac-row" data-name="${esc(a.name)}"><td>${i + 1}</td>` +
        `<td><b>${esc(a.name)}</b>${a.locked ? ' <span class="pill gray" data-testid="ac-khoa">🔒 khoá</span>' : ''}<br><small><code>${esc(a.launch || '')}</code></small>` +
        (a.in_config ? `<br><button type="button" class="link-button" data-ac-khoa="${esc(a.name)}" data-khoa="${a.locked ? 0 : 1}"${A.busy ? ' disabled' : ''}>${A.busy === a.name ? 'Đang đổi…' : a.locked ? 'Mở khoá' : 'Khoá'}</button>` : '') + `</td>` +
        `<td>${esc(a.cli)}</td><td data-testid="ac-model">${modelCell(a)}</td>` +
        `<td>${cd}</td><td data-testid="ac-han">${han}</td><td data-testid="ac-phien"${dsPhien ? '' : ' data-chua="1"'}>${dsPhien ? phien[a.name] || 0 : '<span class="muted">chưa đọc</span>'}</td>` +
        `<td data-testid="ac-tok">${coUsage ? (tok[a.name] ? fmtc(tok[a.name]) : '<span class="muted">chưa có</span>') : '<span class="muted">chưa đo</span>'}</td></tr>`;
    }).join('');
    $('#ac-table').innerHTML = `<div class="table-wrap"><table><thead><tr><th>STT</th><th>Tài khoản</th><th>CLI</th><th>Model</th><th>Chẩn đoán</th>` +
      `<th>Hạn mức</th><th>Phiên đang chạy</th><th>Token 7 ngày</th></tr></thead><tbody>${tr}</tbody></table></div>` +
      `<div class="table-footer"><span data-testid="ac-range">${rows.length} / ${accs.length} tài khoản</span></div>` +
      `<p class="chart-foot">Hạn mức là con số CLI ghi lúc phiên tương tác chạy — «cũ» khi tuổi lớn hơn thời gian còn lại tới lúc đặt lại. Token 7 ngày: phần đã quy thuộc tài khoản (màn Báo cáo token).</p>`;
  }

  let timer = null;
  function mount(main) {
    if (!$('#ac-root', main)) { main.innerHTML = shell(); $('#ac-q').value = A.q; update(); }
    if (!timer) { load(); timer = setInterval(() => { if ($('#ac-root')) load(); }, POLL_MS); }
  }
  document.addEventListener('click', (e) => {
    const mt = e.target.closest && e.target.closest('button[data-ac-mo-trang]');
    if (mt && $('#ac-root')) { moTrang(); return; }
    const sua = e.target.closest && e.target.closest('button[data-ac-sua]');
    if (sua && !sua.disabled) { A.edit = sua.dataset.acSua; A.kq = null; A.nhap = null; A.dangVe = true; update(); A.dangVe = false; const m = $('#ac-model'); if (m) m.focus(); return; }
    const luu = e.target.closest && e.target.closest('button[data-ac-luu]');
    if (luu && !luu.disabled) { luuModel(luu.dataset.acLuu); return; }
    if (e.target.closest && e.target.closest('button[data-ac-huy]')) { A.edit = null; A.nhap = null; A.dangVe = true; update(); A.dangVe = false; return; }
    const b = e.target.closest && e.target.closest('button[data-ac-khoa]');
    if (b && !b.disabled && $('#ac-root')) doiKhoa(b.dataset.acKhoa, b.dataset.khoa === '1');
  });
  document.addEventListener('input', (e) => { if (e.target.id === 'ac-q') { A.q = e.target.value; A.dangVe = true; update(); A.dangVe = false; } });
  document.addEventListener('toggle', (e) => { const n = e.target.dataset && e.target.dataset.acOpen; if (n) A.open[n] = e.target.open; }, true);
  window.HubaAccounts = { mount };
})();
