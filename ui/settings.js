'use strict';
// Màn «Cài đặt» (K7.14) — dữ liệu THẬT từ `/api/settings`: từng trường lá của tệp cấu hình đang chạy (trừ tài khoản — màn
// Tài khoản & model), kèm mặc định trong mã và «áp dụng khi nào» (bảng K7.13 của máy chủ, có chỗ đọc trong mã làm căn cứ).
// Sửa MỘT trường tại chỗ, hai bước (gõ → xác nhận «từ A thành B»), qua `POST /api/settings {key, value, revision}` — cùng
// đường ghi với lệnh `/set` trên Telegram. `revision` là vân tay của tệp lúc màn đọc: tệp đã đổi ở nơi khác ⟹ máy chủ TỪ CHỐI,
// màn nạp lại và GIỮ chữ đang gõ để người dùng tự quyết có lưu nữa không. Không có «đã lưu» nào do màn tự nói: câu xác nhận là
// câu của máy chủ, và hàng hiện giá trị đọc LẠI từ tệp. Đang sửa thì màn không tự vẽ lại (không mất chữ, không mất con trỏ).
// Tệp cấu hình chỉ giữ TÊN biến env, không có bí mật. Mọi chuỗi động qua esc().

(function () {
  const $ = (s, r = document) => r.querySelector(s);
  const esc = (v) =>
    String(v ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const POLL_MS = 15000;
  const PAGE = 20;
  // sua = { key, chu, xacNhan, rev } — trường đang sửa, chữ đang gõ, đã sang bước xác nhận chưa, và vân tay tệp LÚC BẮT ĐẦU sửa.
  // 🔴 Gửi `rev` ấy chứ không gửi vân tay của bản vừa tự làm mới: đang sửa thì bảng không vẽ lại, nên bản làm mới ngầm là thứ
  // người dùng CHƯA nhìn thấy — gửi vân tay của nó là qua mặt đúng cái hàng rào revision dựng lên để chặn.
  const C = { resp: null, err: null, q: '', page: 1, sua: null, busy: false, kq: null };

  const AP_DUNG = {
    ngay: ['ok', 'ngay', 'hubd đọc lại tệp ở vòng kế'],
    phien_moi: ['canh', 'phiên mới', 'phiên đang chạy giữ giá trị cũ'],
    khoi_dong_lai: ['hong', 'cần khởi động lại hubd', 'chỉ đọc lúc hubd khởi động'],
    chua_do: ['chua', 'chưa đo', 'chưa xác định được chỗ đọc trong mã'],
  };
  const KIEU = { bool: 'bật/tắt', so: 'số', chu: 'chữ', ds_chu: 'danh sách', ds_khac: 'danh sách đối tượng', muc_rong: 'mục rỗng', chua_dat: 'chưa đặt' };
  const pill = (loai, chu) => `<span class="pill ${loai === 'ok' ? '' : loai === 'hong' ? 'red' : loai === 'canh' ? 'amber' : 'gray'}">${esc(chu)}</span>`;

  /** Giá trị ⟹ chữ để HIỆN và để đặt vào ô nhập (danh sách ngăn bằng dấu phẩy, như `/set`). */
  function chuCua(v, kieu) {
    if (kieu === 'ds_chu') return (v || []).join(', ');
    if (kieu === 'bool') return v ? 'true' : 'false';
    if (v !== null && typeof v === 'object') return JSON.stringify(v);
    return String(v ?? '');
  }
  function hien(v, kieu) {
    if (kieu === 'bool') return v ? pill('ok', '✓ bật') : pill('chua', '○ tắt');
    if (kieu === 'ds_chu') return (v || []).length ? (v || []).map((x) => `<code>${esc(x)}</code>`).join(', ') : '<span class="muted">(rỗng)</span>';
    if (kieu === 'muc_rong') return '<span class="muted">(chưa có mục con nào)</span>';
    if (kieu === 'chua_dat') return '<span class="muted">(chưa đặt)</span>';
    const s = chuCua(v, kieu);
    return s === '' ? '<span class="muted">(rỗng)</span>' : `<code>${esc(s)}</code>`;
  }
  /** Chữ đang gõ ⟹ giá trị JSON gửi đi. Số không đọc được thì gửi NGUYÊN chữ — máy chủ từ chối bằng lời của nó. */
  function giaTriGui(chu, kieu) {
    if (kieu === 'bool') return chu === 'true';
    if (kieu === 'so') { const t = chu.trim().replace(',', '.'); return t !== '' && Number.isFinite(Number(t)) ? Number(t) : chu; }
    if (kieu === 'ds_chu') return chu.split(',').map((x) => x.trim()).filter(Boolean);
    return chu;
  }

  async function load(force) {
    try {
      const r = await fetch('/api/settings', { credentials: 'same-origin', cache: 'no-store' });
      if (r.status === 401) throw new Error('Phiên đăng nhập hết hạn — chạy lại `huba ui` để lấy liên kết mới');
      if (!r.ok) throw new Error('Máy chủ huba trả mã ' + r.status);
      C.resp = await r.json(); C.err = null;
    } catch (e) {
      C.err = e.message.startsWith('Phiên') || e.message.startsWith('Máy chủ') ? e.message : 'Mất kết nối tới huba (' + e.message + ')';
    }
    // Đang sửa ⟹ không vẽ lại bảng (giữ chữ + con trỏ); dữ liệu mới vẫn nằm trong C.resp cho lần vẽ kế.
    if ($('#cd-root') && (force || !C.sua)) update();
  }

  async function luu() {
    const d = C.resp && C.resp.data;
    const h = d && (d.truong || []).find((x) => x.key === (C.sua || {}).key);
    if (!h || C.busy) return;
    C.busy = true; update();
    let kq;
    try {
      const r = await fetch('/api/settings', {
        method: 'POST', credentials: 'same-origin', cache: 'no-store', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ key: h.key, value: giaTriGui(C.sua.chu, h.kieu), revision: C.sua.rev }),
      });
      const j = await r.json().catch(() => ({}));
      if (r.ok && j.data) {
        if (j.data.settings) C.resp = { ...C.resp, data: j.data.settings, error: null };
        kq = { ok: true, key: h.key, msg: j.data.msg || 'máy chủ đã ghi' };
        C.sua = null;
      } else if (j.code === 'lech_revision') {
        kq = { ok: false, key: h.key, lech: true, msg: 'Tệp cấu hình đã đổi ở nơi khác từ lúc màn này đọc — CHƯA lưu gì. Đã nạp lại giá trị mới; chữ bạn đang gõ vẫn còn, xem lại rồi lưu nếu vẫn muốn.' };
        C.sua.xacNhan = false;
        C.busy = false; C.kq = kq;
        await load(true);
        // Bảng vừa vẽ lại bằng giá trị mới ⟹ từ đây người dùng ĐÃ thấy bản này.
        if (C.sua && C.resp && C.resp.data) C.sua.rev = C.resp.data.revision;
        return;
      } else {
        kq = { ok: false, key: h.key, msg: j.error || 'Máy chủ huba trả mã ' + r.status };
        C.sua.xacNhan = false;
      }
    } catch (e) {
      kq = { ok: false, key: h.key, msg: 'Mất kết nối tới huba (' + e.message + ') — KHÔNG biết đã lưu hay chưa; xem lại giá trị sau khi nối lại.' };
      C.sua.xacNhan = false;
    }
    C.busy = false; C.kq = kq; update();
  }

  function shell() {
    return `<div class="page" id="cd-root"><div class="page-top"><div><div class="eyebrow">Cài đặt</div><h1>Cấu hình huba đang chạy</h1>` +
      `<p>Từng trường của tệp cấu hình, mặc định trong mã, và khi nào thay đổi có hiệu lực. Sửa ở đây = lệnh <code>/set</code> trên Telegram. Tài khoản &amp; model có màn riêng.</p></div></div>` +
      `<div id="cd-notice"></div>` +
      `<div class="card"><div class="toolbar"><label class="sr-only" for="cd-q">Tìm trường cấu hình</label>` +
      `<input id="cd-q" type="search" placeholder="Tìm theo tên trường, giá trị…" autocomplete="off"></div><div id="cd-table" data-testid="cd-table"></div></div>` +
      `<p class="cd-ghi-chu" id="cd-foot" data-testid="cd-foot"></p></div>`;
  }

  function oSua(h) {
    const s = C.sua;
    if (s.xacNhan) {
      return `<div class="cd-xac-nhan" data-testid="cd-xac-nhan">Đổi <b>${esc(h.key)}</b> từ ${hien(h.value, h.kieu)} thành ${hien(giaTriGui(s.chu, h.kieu), typeof giaTriGui(s.chu, h.kieu) === 'string' && h.kieu === 'so' ? 'chu' : h.kieu)}?` +
        ` <span class="actions"><button type="button" data-cd="xac-nhan" data-testid="cd-dong-y"${C.busy ? ' disabled' : ''}>${C.busy ? 'Đang lưu…' : 'Xác nhận lưu'}</button>` +
        `<button type="button" data-cd="lui" data-testid="cd-lui"${C.busy ? ' disabled' : ''}>Sửa tiếp</button></span></div>`;
    }
    const o = h.kieu === 'bool'
      ? `<select id="cd-o" data-testid="cd-o" aria-label="Giá trị mới của ${esc(h.key)}"><option value="true"${s.chu === 'true' ? ' selected' : ''}>bật (true)</option><option value="false"${s.chu === 'false' ? ' selected' : ''}>tắt (false)</option></select>`
      : `<input id="cd-o" data-testid="cd-o" type="text" value="${esc(s.chu)}" aria-label="Giá trị mới của ${esc(h.key)}" autocomplete="off" spellcheck="false"${h.kieu === 'so' ? ' inputmode="decimal"' : ''}>`;
    return `<div class="cd-sua">${o}<span class="actions"><button type="button" data-cd="luu" data-testid="cd-luu">Lưu…</button><button type="button" data-cd="huy" data-testid="cd-huy">Huỷ</button></span>` +
      `${h.kieu === 'ds_chu' ? '<small>ngăn các mục bằng dấu phẩy</small>' : ''}</div>`;
  }

  function update() {
    const resp = C.resp, d = resp && resp.data;
    let tb = '';
    if (C.err) tb += `<div class="notice error" role="alert" data-testid="cd-notice">⚠ ${esc(C.err)}${d ? ' — đang hiện dữ liệu CŨ.' : ''}</div>`;
    else if (resp && resp.error) tb += `<div class="notice error" role="alert" data-testid="cd-notice">⚠ Lần đọc gần nhất lỗi: ${esc(resp.error)}.${d ? ' Đang hiện dữ liệu CŨ.' : ''}</div>`;
    if (C.kq) tb += `<div class="notice ${C.kq.ok ? 'info' : 'error'}" role="status" data-testid="cd-kq" data-ok="${C.kq.ok ? 1 : 0}"${C.kq.lech ? ' data-lech="1"' : ''}>${C.kq.ok ? '✓' : '✕'} ${esc(C.kq.msg)}</div>`;
    $('#cd-notice').innerHTML = tb;
    if (!d) { $('#cd-table').innerHTML = `<p data-testid="cd-loading">${resp && resp.loading ? 'Đang đọc cấu hình lần đầu…' : 'Chưa có dữ liệu — xem thông báo phía trên.'}</p>`; $('#cd-foot').textContent = ''; return; }
    const ds = d.truong || [];
    $('#cd-foot').innerHTML = `Tệp <code>${esc(d.tep || '')}</code> · huba ${esc(d.version || '')} · vân tay tệp <code data-testid="cd-rev">${esc(String(d.revision || '').slice(0, 12))}</code> · ` +
      `<span data-testid="cd-n">${ds.length}</span> trường, <span data-testid="cd-khac">${ds.filter((x) => x.khac_mac_dinh).length}</span> khác mặc định.`;
    const q = C.q.trim().toLowerCase();
    const rows = ds.filter((x) => !q || x.key.toLowerCase().includes(q) || chuCua(x.value, x.kieu).toLowerCase().includes(q));
    if (!rows.length) { $('#cd-table').innerHTML = '<div class="empty" data-testid="cd-no-match"><h2>Không có trường khớp</h2></div>'; return; }
    const pages = Math.max(1, Math.ceil(rows.length / PAGE));
    C.page = Math.min(Math.max(1, C.page), pages);
    const from = (C.page - 1) * PAGE;
    const tr = rows.slice(from, from + PAGE).map((h, i) => {
      const dangSua = C.sua && C.sua.key === h.key;
      const ad = AP_DUNG[h.ap_dung] || AP_DUNG.chua_do;
      const mac = !h.co_mac_dinh ? '<span class="muted">không có</span>' : h.khac_mac_dinh ? hien(h.mac_dinh, h.kieu) : '<span class="muted">đang là mặc định</span>';
      const nut = dangSua ? '' : h.sua_duoc
        ? `<button type="button" data-cd="sua" data-key="${esc(h.key)}" data-testid="cd-sua"${C.sua ? ' disabled' : ''}>Sửa</button>`
        : `<small data-testid="cd-khong-sua">${esc(h.ly_do_khong_sua || 'không sửa được ở đây')}</small>`;
      return `<tr data-testid="cd-row" data-key="${esc(h.key)}"${h.khac_mac_dinh ? ' data-khac="1"' : ''}><td>${from + i + 1}</td>` +
        `<td><b>${esc(h.key)}</b><br><small>${esc(KIEU[h.kieu] || h.kieu)}${h.trong_tep ? '' : ' · chưa có trong tệp'}</small></td>` +
        `<td data-testid="cd-gia-tri">${dangSua ? oSua(h) : hien(h.value, h.kieu)}</td>` +
        `<td data-testid="cd-mac-dinh">${mac}</td>` +
        `<td data-testid="cd-ap-dung" title="${esc(h.ap_dung_nguon ? 'căn cứ: ' + h.ap_dung_nguon : ad[2])}">${pill(ad[0], ad[1])}<small>${esc(ad[2])}</small></td>` +
        `<td class="cd-nut">${nut}</td></tr>`;
    }).join('');
    $('#cd-table').innerHTML = `<div class="table-wrap"><table><thead><tr><th>STT</th><th>Trường</th><th>Giá trị</th><th>Mặc định</th><th>Áp dụng</th><th></th></tr></thead><tbody>${tr}</tbody></table></div>` +
      `<div class="table-footer"><span data-testid="cd-range">Hiện ${from + 1}–${Math.min(from + PAGE, rows.length)} / ${rows.length} trường${rows.length !== ds.length ? ` (lọc từ ${ds.length})` : ''}</span>` +
      `<div class="pager"><button data-cd="prev"${C.page <= 1 || C.sua ? ' disabled' : ''}>‹ Trước</button><span class="current" data-testid="cd-page">Trang ${C.page}/${pages}</span><button data-cd="next"${C.page >= pages || C.sua ? ' disabled' : ''}>Sau ›</button></div></div>`;
    const o = $('#cd-o');
    if (o && document.activeElement !== o) o.focus();
  }

  let timer = null;
  function mount(main) {
    if (!$('#cd-root', main)) { main.innerHTML = shell(); $('#cd-q').value = C.q; update(); }
    if (!timer) { load(); timer = setInterval(() => { if ($('#cd-root')) load(); }, POLL_MS); }
  }
  document.addEventListener('click', (e) => {
    if (!$('#cd-root')) return;
    const b = e.target.closest && e.target.closest('button[data-cd]');
    if (!b || b.disabled) return;
    const viec = b.dataset.cd;
    if (viec === 'prev' || viec === 'next') { C.page += viec === 'next' ? 1 : -1; update(); return; }
    if (viec === 'sua') {
      const h = ((C.resp && C.resp.data && C.resp.data.truong) || []).find((x) => x.key === b.dataset.key);
      if (h) { C.sua = { key: h.key, chu: chuCua(h.value, h.kieu), xacNhan: false, rev: C.resp.data.revision }; C.kq = null; update(); }
      return;
    }
    if (!C.sua) return;
    if (viec === 'huy') { C.sua = null; C.kq = null; update(); }
    else if (viec === 'luu') { C.sua.xacNhan = true; C.kq = null; update(); }
    else if (viec === 'lui') { C.sua.xacNhan = false; update(); }
    else if (viec === 'xac-nhan') luu();
  });
  document.addEventListener('input', (e) => {
    if (e.target.id === 'cd-q') { C.q = e.target.value; C.page = 1; if (!C.sua) update(); }
    else if (e.target.id === 'cd-o' && C.sua) C.sua.chu = e.target.value;
  });
  document.addEventListener('change', (e) => { if (e.target.id === 'cd-o' && C.sua) C.sua.chu = e.target.value; });
  window.HubaSettings = { mount };
})();
