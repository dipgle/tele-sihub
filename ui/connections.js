'use strict';
// Màn «Kết nối» (K7.9) — dữ liệu THẬT từ `/api/connections`: dịch vụ nền hubd · kênh Telegram (từng chiều nhận/gửi) · MCP.
// CHỈ ĐỌC, máy chủ không tự gọi mạng. Riêng nút «Kiểm kết nối Telegram» (K7.8) gọi `getMe` MỘT lần khi chủ máy bấm — phép dò
// không đẻ ra tin nhắn nào.
// Ba trạng thái luôn tách bằng CHỮ + icon (không chỉ màu): đang chạy / không chạy / chưa đo được. «Có biến token» KHÔNG phải
// «nối được» — chỉ nút kiểm mới nói được điều đó. Mọi chuỗi động qua esc().

(function () {
  const $ = (s, r = document) => r.querySelector(s);
  const esc = (v) =>
    String(v ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const NF = new Intl.NumberFormat('vi-VN');
  const POLL_MS = 15000;
  const K = { resp: null, err: null, kiem: null, busy: false };

  const two = (n) => String(n).padStart(2, '0');
  function luc(iso) {
    const t = Date.parse(iso || '');
    if (!Number.isFinite(t)) return null;
    const d = new Date(t), s = Math.max(0, Math.round((Date.now() - t) / 1000));
    const truoc = s < 60 ? s + ' giây' : s < 3600 ? Math.floor(s / 60) + ' phút' : s < 86400 ? Math.floor(s / 3600) + ' giờ' : Math.floor(s / 86400) + ' ngày';
    return `${two(d.getDate())}/${two(d.getMonth() + 1)} ${two(d.getHours())}:${two(d.getMinutes())} (${truoc} trước)`;
  }
  const pill = (loai, chu) => `<span class="pill ${loai === 'ok' ? '' : loai === 'hong' ? 'red' : loai === 'canh' ? 'amber' : 'gray'}" data-kn="${loai}">${loai === 'ok' ? '✓' : loai === 'hong' ? '✕' : loai === 'canh' ? '⚠' : '?'} ${esc(chu)}</span>`;
  const dong = (nhan, id, noiDung) => `<dt>${nhan}</dt><dd data-testid="${id}">${noiDung}</dd>`;

  async function load() {
    try {
      const r = await fetch('/api/connections', { credentials: 'same-origin', cache: 'no-store' });
      if (r.status === 401) throw new Error('Phiên đăng nhập hết hạn — chạy lại `huba ui` để lấy liên kết mới');
      if (!r.ok) throw new Error('Máy chủ huba trả mã ' + r.status);
      K.resp = await r.json(); K.err = null;
    } catch (e) {
      K.err = e.message.startsWith('Phiên') || e.message.startsWith('Máy chủ') ? e.message : 'Mất kết nối tới huba (' + e.message + ')';
    }
    if ($('#kn-root')) update();
  }

  // K7.8 — hỏi Telegram `getMe` bằng token đang cấu hình. Chỉ chạy khi bấm; kết quả nói NGUYÊN VĂN lời của huba.
  async function kiem() {
    if (K.busy) return;
    K.busy = true; K.kiem = null; update();
    try {
      const r = await fetch('/api/connections/telegram/check', { method: 'POST', credentials: 'same-origin', cache: 'no-store', headers: { 'Content-Type': 'application/json' }, body: '{}' });
      const j = await r.json().catch(() => ({}));
      K.kiem = r.ok && j.data ? { ok: !!j.data.ok, msg: j.data.detail || '(huba không nói gì thêm)', luc: Date.now() } : { ok: false, msg: j.error || 'Máy chủ huba trả mã ' + r.status, luc: Date.now() };
    } catch (e) {
      K.kiem = { ok: false, msg: 'Mất kết nối tới huba (' + e.message + ') — chưa kiểm được', luc: Date.now() };
    }
    K.busy = false; update();
  }

  function shell() {
    return `<div class="page" id="kn-root"><div class="page-top"><div><div class="eyebrow">Kết nối</div><h1>huba đang nối với những gì</h1>` +
      `<p>Dịch vụ nền trên máy này, kênh Telegram theo từng chiều, MCP đi kèm. Đọc lại mỗi ${POLL_MS / 1000} giây; không tự gọi ra mạng.</p></div></div>` +
      `<div id="kn-notice"></div><div id="kn-body"></div></div>`;
  }

  function theHubd(h) {
    const tt = h.trang_thai;
    const p = tt === 'dang_chay' ? pill('ok', 'Đang chạy') : tt === 'khong_chay' ? pill('hong', 'Không chạy') : pill('chua', 'Chưa đo được');
    return `<div class="card kn-the" data-testid="kn-hubd"><h2>Dịch vụ nền (hubd)</h2><dl class="meta">` +
      dong('Trạng thái', 'kn-hubd-tt', p + (tt === 'dang_chay' ? ` <small>pid ${esc(h.pid)}${h.ten ? ' · ' + esc(h.ten) : ''}</small>` : '')) +
      (h.ly_do ? dong('Vì sao', 'kn-hubd-ly-do', esc(h.ly_do)) : '') +
      dong('Giao diện này', 'kn-ui', pill('ok', 'Đang phục vụ') + ' <small>trang bạn đang xem do <code>huba ui</code> trên máy này trả về</small>') +
      `</dl>${tt === 'dang_chay' ? '' : '<p class="kn-ghi-chu" data-testid="kn-hubd-he-qua">⚠ hubd không chạy thì không ai nhận lệnh từ Telegram và không ai báo «vừa xong»; giao diện này vẫn đọc được phiên.</p>'}</div>`;
  }

  function theTelegram(t, hubdChay) {
    const bien = (b, ten) => (b.co ? pill('ok', 'có') : pill('hong', 'thiếu')) + ` <small>biến <code>${esc(b.bien)}</code> (${ten})</small>`;
    const nhan = t.nhan || {}, gui = t.gui || {};
    const oNhan = !nhan.doc_duoc ? pill('chua', 'Chưa đo được') + ` <small>${esc(nhan.ly_do || '')}</small>`
      : nhan.gan_nhat ? `${esc(luc(nhan.gan_nhat))} <small><span data-testid="kn-tg-nhan-tong">${NF.format(nhan.tong)}</span> tin còn trong sổ · <span data-testid="kn-tg-nhan-cho">${NF.format(nhan.chua_khep)}</span> tin chưa chạy xong</small>` : '<span class="muted">chưa nhận tin nào</span>';
    const oGui = !gui.doc_duoc ? pill('chua', 'Chưa đo được') + ` <small>${esc(gui.ly_do || '')}</small>`
      : gui.gan_nhat ? `${esc(luc(gui.gan_nhat))} <small>lần gần nhất huba ghi sổ một tin đã gửi</small>` : '<span class="muted">chưa ghi nhận lần gửi nào</span>';
    const kq = K.kiem ? `<div class="notice ${K.kiem.ok ? 'info' : 'error'}" role="status" data-testid="kn-kiem-kq" data-ok="${K.kiem.ok ? 1 : 0}">${K.kiem.ok ? '✓' : '✕'} ${esc(K.kiem.msg)} <small>(kiểm lúc ${two(new Date(K.kiem.luc).getHours())}:${two(new Date(K.kiem.luc).getMinutes())}:${two(new Date(K.kiem.luc).getSeconds())})</small></div>` : '';
    return `<div class="card kn-the" data-testid="kn-telegram"><h2>Telegram</h2><dl class="meta">` +
      dong('Kênh', 'kn-tg-bat', t.bat ? pill('ok', 'Bật') : pill('canh', 'Tắt trong cấu hình')) +
      dong('Token bot', 'kn-tg-token', bien(t.token, 'chỉ tên biến — giá trị không rời máy chủ')) +
      dong('Chat chủ máy', 'kn-tg-chat', bien(t.chat, 'lệnh chỉ nhận từ đúng chat này')) +
      dong('Chiều nhận', 'kn-tg-nhan', oNhan) + dong('Chiều gửi', 'kn-tg-gui', oGui) + `</dl>` +
      `${hubdChay ? '' : '<p class="kn-ghi-chu" data-testid="kn-tg-khong-hubd">⚠ hubd không chạy ⟹ hiện không ai đọc tin Telegram, dù cấu hình đủ.</p>'}` +
      `<div class="actions"><button type="button" data-kn-kiem="1" data-testid="kn-kiem"${K.busy ? ' disabled' : ''}>${K.busy ? 'Đang hỏi Telegram…' : 'Kiểm kết nối Telegram'}</button>` +
      `<small class="muted">hỏi Telegram «bot này là ai» bằng token đang cấu hình — không gửi tin nào</small></div>${kq}</div>`;
  }

  function theMcp(m) {
    const tt = m.trang_thai;
    const p = tt === 'co' ? pill('ok', 'Có') : tt === 'thieu_tep' ? pill('hong', 'Thiếu tệp') : tt === 'chua_khai' ? pill('canh', 'Chưa khai') : pill('chua', 'Chưa đo được');
    return `<div class="card kn-the" data-testid="kn-mcp"><h2>MCP project-agent</h2><dl class="meta">` +
      dong('Trạng thái', 'kn-mcp-tt', p) +
      (m.duong ? dong('Binary', 'kn-mcp-duong', `<code>${esc(m.duong)}</code>`) : '') +
      (m.ly_do ? dong('Vì sao', 'kn-mcp-ly-do', esc(m.ly_do)) : '') +
      dong('Nguồn', 'kn-mcp-bien', `biến <code>${esc(m.bien)}</code> ` + (m.nguon === 'tep_env'
        ? 'trong tệp <code>huba.env</code> — hubd nạp tệp này lúc khởi động; sửa tệp sau đó thì phải khởi động lại hubd mới có hiệu lực'
        : 'trong môi trường của hubd đang chạy')) + `</dl></div>`;
  }

  function update() {
    const resp = K.resp, d = resp && resp.data;
    let tb = '';
    if (K.err) tb = `<div class="notice error" role="alert" data-testid="kn-notice">⚠ ${esc(K.err)}${d ? ' — đang hiện dữ liệu CŨ.' : ''}</div>`;
    else if (resp && resp.error) tb = `<div class="notice error" role="alert" data-testid="kn-notice">⚠ Lần đọc gần nhất lỗi: ${esc(resp.error)}.${d ? ' Đang hiện dữ liệu CŨ.' : ''}</div>`;
    $('#kn-notice').innerHTML = tb;
    if (!d) { $('#kn-body').innerHTML = `<p data-testid="kn-loading">${resp && resp.loading ? 'Đang đọc trạng thái kết nối lần đầu…' : 'Chưa có dữ liệu — xem thông báo phía trên.'}</p>`; return; }
    $('#kn-body').innerHTML = `<div class="kn-luoi">${theHubd(d.hubd || {})}${theTelegram(d.telegram || { token: {}, chat: {} }, (d.hubd || {}).trang_thai === 'dang_chay')}${theMcp(d.mcp || {})}</div>` +
      `<p class="kn-ghi-chu" data-testid="kn-foot">huba hiện có MỘT kênh điều khiển từ xa là Telegram; kênh khác chưa hỗ trợ. Đổi token / chat: trang <code>huba accounts</code> (nút «Thêm tài khoản · đăng nhập…» ở màn Tài khoản &amp; model).</p>`;
  }

  let timer = null;
  function mount(main) {
    if (!$('#kn-root', main)) { main.innerHTML = shell(); update(); }
    if (!timer) { load(); timer = setInterval(() => { if ($('#kn-root')) load(); }, POLL_MS); }
  }
  document.addEventListener('click', (e) => {
    if ($('#kn-root') && e.target.closest && e.target.closest('button[data-kn-kiem]')) kiem();
  });
  window.HubaConnections = { mount };
})();
