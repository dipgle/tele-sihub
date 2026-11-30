'use strict';
// Màn «Dự án» (K7.5) — dữ liệu THẬT từ `/api/projects` (đúng tập tên `/new -s <dự án>` nhận), ghép ở đây với `/api/sessions`
// (phiên đang làm dự án ấy) và `/api/usage` (token 7 ngày của các phiên chạy trong cây ấy). CHỈ ĐỌC.
// 🔴 Phiên ↔ dự án ghép theo `folder` của phiên (câu trả lời của CHÍNH huba cho «phiên này đang làm dự án nào»,
// `sessions::folder_from_tail`), KHÔNG theo `cwd`: đo 30/11 trên máy thật, cả 7 phiên đều có cwd = gốc workspace (huba mở
// phiên từ thư mục cha rồi `cd` trong đề bài) ⟹ ghép theo cwd cho ra «0 phiên» ở MỌI dự án trong khi 6 dự án đang có phiên.
// So theo ranh giới đường dẫn: `huba` không ăn nhầm `huba-x`. Token: mỗi khối usage mang `du_an` theo thư mục phiên ĐỨNG ở
// từng lượt (cùng dạng `huba` / `AI/x`) — token của lượt chạy khi phiên còn đứng ở gốc workspace không thuộc dự án nào.
// Ngăn (`project_roots`) không đọc được ⟹ nói ra; mọi ngăn đều không đọc được ⟹ «chưa đọc được», KHÔNG «0 dự án».
// Chưa có: mặc định tài khoản/model theo dự án (kế hoạch K7.6 — chờ chủ máy chốt). Mọi chuỗi động qua esc().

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
  const POLL_MS = 30000;
  const PAGE = 20;
  const D = { prj: null, ses: null, use: null, err: null, q: '', page: 1 };

  /** `a` nằm TRONG `b` (chính nó hoặc bậc con) — so theo ranh giới `/`. */
  const trong = (a, b) => !!a && !!b && (a === b || a.startsWith(b.endsWith('/') ? b : b + '/'));
  /** Đường của dự án tính từ gốc workspace — cùng dạng với `folder` của phiên: `huba`, `AI/codetrail`. */
  const duongDuAn = (p) => (p.goc ? p.goc + '/' : '') + p.name;
  /**
   * `folder` của phiên có thuộc dự án mang đường `duong` không. `folder` có thể mang ngăn (`AI/x`) hoặc đã bỏ ngăn (`x` — nhãn
   * của phiên opencode); tên dự án là DUY NHẤT trong danh sách nên bỏ ngăn không gây nhập nhằng.
   */
  function khopFolder(folder, duong) {
    if (!folder || !duong) return false;
    const boNgan = duong.includes('/') ? duong.slice(duong.indexOf('/') + 1) : '';
    return trong(folder, duong) || (!!boNgan && trong(folder, boNgan));
  }
  /** Dự án của MỘT phiên (theo `folder`); `null` = chưa rõ dự án hoặc thư mục ấy không có trong danh sách. */
  function duAnCuaPhien(s, ds) {
    let tot = null;
    for (const p of ds) if (khopFolder(s.folder, duongDuAn(p)) && (!tot || duongDuAn(p).length > duongDuAn(tot).length)) tot = p;
    return tot;
  }
  async function getJson(url) {
    const r = await fetch(url, { credentials: 'same-origin', cache: 'no-store' });
    if (r.status === 401) throw new Error('Phiên đăng nhập hết hạn — chạy lại `huba ui` để lấy liên kết mới');
    if (!r.ok) throw new Error('Máy chủ huba trả mã ' + r.status);
    return r.json();
  }
  async function load() {
    try {
      const [prj, ses, use] = await Promise.all([getJson('/api/projects'), getJson('/api/sessions').catch(() => null), getJson('/api/usage').catch(() => null)]);
      D.prj = prj; D.ses = ses; D.use = use; D.err = null;
    } catch (e) {
      D.err = e.message.startsWith('Phiên') || e.message.startsWith('Máy chủ') ? e.message : 'Mất kết nối tới huba (' + e.message + ')';
    }
    if ($('#da-root')) update();
  }

  function shell() {
    return `<div class="page" id="da-root"><div class="page-top"><div><div class="eyebrow">Dự án</div><h1>Dự án trên máy này</h1>` +
      `<p>Các thư mục huba mở phiên được (đúng tập tên lệnh <code>/new -s</code> nhận), làm mới mỗi ${POLL_MS / 1000} giây. Chỉ đọc.</p></div></div>` +
      `<div id="da-notice"></div><div class="summary-grid" id="da-sum"></div>` +
      `<div class="card"><div class="toolbar"><label class="sr-only" for="da-q">Tìm dự án</label>` +
      `<input id="da-q" type="search" placeholder="Tìm theo tên, đường dẫn…" autocomplete="off"></div><div id="da-table" data-testid="da-table"></div></div>` +
      `<p class="chart-foot" id="da-foot" data-testid="da-foot"></p></div>`;
  }

  const the = (nhan, id, so) => `<div class="card summary"><span>${nhan}</span><strong data-testid="${id}">${so}</strong></div>`;
  const chuaDoc = '<span class="muted" data-chua="1">chưa đọc</span>';

  function update() {
    const resp = D.prj;
    const d = resp && resp.data;
    let tb = '';
    if (D.err) tb += `<div class="notice error" role="alert" data-testid="da-notice">⚠ ${esc(D.err)}${d ? ' — đang hiện dữ liệu CŨ.' : ''}</div>`;
    else if (resp && resp.error) tb += `<div class="notice error" role="alert" data-testid="da-notice">⚠ Lần đọc gần nhất lỗi: ${esc(resp.error)}.${d ? ' Đang hiện dữ liệu CŨ.' : ''}</div>`;
    if (!d) {
      $('#da-notice').innerHTML = tb;
      $('#da-table').innerHTML = `<p data-testid="da-loading">${resp && resp.loading ? 'Đang đọc danh sách dự án lần đầu…' : 'Chưa có dữ liệu — xem thông báo phía trên.'}</p>`;
      $('#da-sum').innerHTML = ''; $('#da-foot').textContent = '';
      return;
    }
    const goc = d.goc || [];
    const gocHong = goc.filter((g) => !g.doc_duoc);
    for (const g of gocHong) tb += `<div class="notice error" role="status" data-testid="da-goc-hong">⚠ Chưa đọc được ngăn «${esc(g.ten || '(gốc)')}»: ${esc(g.ly_do || 'không rõ lý do')}</div>`;
    $('#da-notice').innerHTML = tb;

    const ds = d.projects || [];
    // Danh sách phiên / usage chưa đọc xong ⟹ «chưa đọc», KHÔNG đếm thành 0.
    const phienDs = D.ses && D.ses.data && Array.isArray(D.ses.data.sessions) ? D.ses.data.sessions : null;
    const soPhien = {}; let ngoai = 0;
    for (const s of phienDs || []) { const p = duAnCuaPhien(s, ds); if (p) soPhien[p.name] = (soPhien[p.name] || 0) + 1; else ngoai++; }
    const tok = {}; let coUsage = false;
    if (D.use && D.use.data && D.use.data.phien && Array.isArray(D.use.data.khoi)) {
      coUsage = true;
      const from = new Date(); from.setDate(from.getDate() - 6);
      const f = from.getFullYear() + '-' + String(from.getMonth() + 1).padStart(2, '0') + '-' + String(from.getDate()).padStart(2, '0');
      // Mỗi khối usage mang `du_an` = thư mục phiên ĐANG ĐỨNG ở lượt ấy, cùng dạng với đường dự án (`huba`, `AI/codetrail`).
      const theoDuong = {};
      for (const p of ds) theoDuong[duongDuAn(p)] = p.name;
      for (const k of D.use.data.khoi) { const t = theoDuong[k.du_an || '']; if (t && k.ngay >= f) tok[t] = (tok[t] || 0) + k.input + k.cache_read + k.cache_write + k.output; }
    }

    const docDuocGocNao = goc.some((g) => g.doc_duoc);
    $('#da-sum').innerHTML =
      the('Dự án', 'da-n', docDuocGocNao ? NF.format(ds.length) : '<span class="muted" data-chua="1">chưa đọc được</span>') +
      the('Đã có luật (CLAUDE.md)', 'da-luat', docDuocGocNao ? NF.format(ds.filter((p) => p.claude_md).length) : chuaDoc) +
      the('Đang có phiên chạy', 'da-co-phien', phienDs ? NF.format(Object.keys(soPhien).length) : chuaDoc);
    $('#da-foot').innerHTML = `Gốc workspace <code>${esc(d.workspace_root)}</code> · ngăn: ${goc.map((g) => `<span data-testid="da-goc" data-ok="${g.doc_duoc ? 1 : 0}">${esc(g.ten || '(gốc)')} ${g.doc_duoc ? '✓' : '⚠ không đọc được'}</span>`).join(' · ')}` +
      `${phienDs ? ` · <span data-testid="da-ngoai">${NF.format(ngoai)}</span> phiên đang chạy chưa gắn được với dự án nào ở đây (huba chưa rõ nó làm dự án nào, hoặc thư mục ấy không phải dự án)` : ''}.` +
      ` Mặc định tài khoản / model theo dự án: chưa có — phiên mới chọn tài khoản như lệnh <code>/new</code>.`;

    if (!docDuocGocNao) { $('#da-table').innerHTML = '<div class="empty" data-testid="da-chua-doc"><h2>Chưa đọc được thư mục dự án</h2><p>Không ngăn nào đọc được — xem lý do phía trên. Đây KHÔNG phải «không có dự án».</p></div>'; return; }
    if (!ds.length) { $('#da-table').innerHTML = '<div class="empty" data-testid="da-empty"><h2>Chưa có dự án nào</h2><p>Một thư mục là dự án khi có CLAUDE.md, .git, Cargo.toml hoặc package.json.</p></div>'; return; }
    const q = D.q.trim().toLowerCase();
    const rows = ds.filter((p) => !q || [p.name, p.dir, p.dir_that, p.goc].some((x) => String(x ?? '').toLowerCase().includes(q)));
    if (!rows.length) { $('#da-table').innerHTML = '<div class="empty" data-testid="da-no-match"><h2>Không có dự án khớp</h2></div>'; return; }
    const pages = Math.max(1, Math.ceil(rows.length / PAGE));
    D.page = Math.min(Math.max(1, D.page), pages);
    const from = (D.page - 1) * PAGE;
    const tr = rows.slice(from, from + PAGE).map((p, i) => {
      const n = soPhien[p.name] || 0;
      const oPhien = !phienDs ? chuaDoc
        : n ? `<a href="#sessions/${encodeURIComponent(duongDuAn(p))}" data-testid="da-xem-phien" title="Xem ${n} phiên của ${esc(p.name)}">${NF.format(n)} phiên ›</a>` : '0';
      return `<tr data-testid="da-row" data-name="${esc(p.name)}"><td>${from + i + 1}</td>` +
        `<td><b>${esc(p.name)}</b><br><small class="da-duong"><code>${esc(p.dir)}</code>${p.dir_that && p.dir_that !== p.dir ? ` → <code>${esc(p.dir_that)}</code>` : ''}</small></td>` +
        `<td data-testid="da-ngan">${esc(p.goc || '(gốc)')}</td>` +
        `<td data-testid="da-luat-o">${p.claude_md ? '<span class="pill">✓ có CLAUDE.md</span>' : '<span class="pill amber">⚠ chưa có CLAUDE.md</span>'}</td>` +
        `<td data-testid="da-phien"${phienDs ? '' : ' data-chua="1"'}>${oPhien}</td>` +
        `<td data-testid="da-tok">${coUsage ? (tok[p.name] ? fmtc(tok[p.name]) : '<span class="muted">chưa có</span>') : '<span class="muted">chưa đo</span>'}</td></tr>`;
    }).join('');
    $('#da-table').innerHTML = `<div class="table-wrap"><table><thead><tr><th>STT</th><th>Dự án</th><th>Ngăn</th><th>Luật</th><th>Phiên đang chạy</th><th title="Token của các lượt chạy khi phiên đứng trong thư mục dự án">Token 7 ngày</th></tr></thead><tbody>${tr}</tbody></table></div>` +
      `<div class="table-footer"><span data-testid="da-range">Hiện ${from + 1}–${Math.min(from + PAGE, rows.length)} / ${rows.length} dự án${rows.length !== ds.length ? ` (lọc từ ${ds.length})` : ''}</span>` +
      `<div class="pager"><button data-da="prev"${D.page <= 1 ? ' disabled' : ''}>‹ Trước</button><span class="current" data-testid="da-page">Trang ${D.page}/${pages}</span><button data-da="next"${D.page >= pages ? ' disabled' : ''}>Sau ›</button></div></div>`;
  }

  let timer = null;
  function mount(main) {
    if (!$('#da-root', main)) { main.innerHTML = shell(); $('#da-q').value = D.q; update(); }
    if (!timer) { load(); timer = setInterval(() => { if ($('#da-root')) load(); }, POLL_MS); }
  }
  document.addEventListener('click', (e) => {
    if (!$('#da-root')) return;
    const b = e.target.closest && e.target.closest('button[data-da]');
    if (b && !b.disabled) { D.page += b.dataset.da === 'next' ? 1 : -1; update(); }
  });
  document.addEventListener('input', (e) => { if (e.target.id === 'da-q') { D.q = e.target.value; D.page = 1; update(); } });
  window.HubaProjects = { mount, khopFolder };
})();
