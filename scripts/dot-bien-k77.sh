#!/bin/bash
# Đối chứng ngược K7.7–K7.8 (`/api/connections` + cửa «Kiểm kết nối Telegram»): cấy từng lỗi vào mã, bộ
# `tests/ui_connections.rs` PHẢI ĐỎ đúng ca; trả mã gốc, PHẢI XANH.
# Cách chạy + cách đọc kết quả: xem `scripts/dot-bien-lib.sh`. Mã thoát 0 = mọi lỗi cấy đều bị bắt.
DB_TEST=ui_connections
DB_TEP=(src/ui_connections.rs src/uiserver.rs)
DB_OUT=../.tmp/dot-bien-k77
. "$(dirname "$0")/dot-bien-lib.sh"

# ── hubd: ba trạng thái phải TÁCH ──
cay pid_dung_lai_van_la_dang_chay src/ui_connections.rs \
  'Song::Song(ten) if ten.trim().is_empty() || la_hubd(&ten) => {' \
  'Song::Song(ten) if !ten.is_empty() || la_hubd(&ten) => {' \
  pid_con_song_nhung_la_chuong_trinh_khac_thi_hubd_khong_chay
cay khoa_khong_doc_duoc_thanh_khong_chay src/ui_connections.rs \
  'Khoa::KhongDocDuoc(e) => return chua_do(format!("không đọc được tệp khoá: {e}")),' \
  'Khoa::KhongDocDuoc(e) => return json!({ "trang_thai": "khong_chay", "ly_do": e }),' \
  khong_co_khoa_la_khong_chay_con_khong_doc_duoc_la_chua_do
cay do_pid_hong_thanh_khong_chay src/ui_connections.rs \
  'let mut v = chua_do(format!("không hỏi được hệ điều hành về pid {pid}: {e}"));' \
  'let mut v = json!({ "trang_thai": "khong_chay", "ly_do": e });' \
  do_pid_hong_la_chua_do_khong_doan_song_hay_chet

# ── Telegram ──
cay lo_gia_tri_token src/ui_connections.rs \
  'json!({ "bien": ten, "co": crate::config::secret_from_env(ten).is_some() });' \
  'json!({ "bien": ten, "co": crate::config::secret_from_env(ten).is_some(), "gia_tri": crate::config::secret_from_env(ten) });' \
  telegram_noi_ten_bien_va_co_thieu_khong_bao_gio_gia_tri
cay chua_khep_dem_ca_tin_da_xong src/ui_connections.rs \
  "coalesce(sum(buoc IN ('nhan','chay')), 0)" \
  'count(*)' \
  telegram_doc_moc_nhan_gui_tu_co_so_du_lieu
cay thieu_csdl_thanh_chua_nhan_tin_nao src/ui_connections.rs \
  'Err(e) => return (khong_doc_duoc(e.clone()), khong_doc_duoc(e)),' \
  'Err(_) => return (json!({ "doc_duoc": true, "gan_nhat": null, "tong": 0, "chua_khep": 0 }), json!({ "doc_duoc": true, "gan_nhat": null })),' \
  telegram_noi_ten_bien_va_co_thieu_khong_bao_gio_gia_tri
cay thieu_so_tin_den_thanh_cau_cua_sqlite src/ui_connections.rs \
  'let nhan = if !co_so_tin_den {' \
  'let nhan = if false {' \
  csdl_co_ma_chua_co_so_tin_den_noi_ro_hubd_chua_tung_chay

# ── MCP ──
cay environ_khop_theo_tien_to src/ui_connections.rs \
  '(k == ten).then(|| v.to_string())' \
  'k.starts_with(ten).then(|| v.to_string())' \
  bien_trong_environ_doc_dung_muc_ngan_bang_nul
cay khong_hubd_thanh_chua_khai src/ui_connections.rs \
  'return chua_do("hubd không chạy nên không có môi trường nào để đọc".into());' \
  'return json!({ "trang_thai": "chua_khai", "bien": BIEN });' \
  mcp_theo_moi_truong_cua_hubd_dang_chay
cay bo_qua_huba_env src/ui_connections.rs \
  'None => match bien_tu_tep_env(hub_home, BIEN) {' \
  'None => match Ok::<Option<String>, String>(None) {' \
  mcp_khai_trong_huba_env_khong_bi_doc_la_chua_khai

# ── cửa HTTP ──
cay loi_xoa_ban_cu src/uiserver.rs \
  '    pub fn put_connections(&self, r: Result<serde_json::Value, String>, now: i64) {
        let mut c = self.connections.write().unwrap_or_else(|e| e.into_inner());
        c.tried_at_ms = Some(now);' \
  '    pub fn put_connections(&self, r: Result<serde_json::Value, String>, now: i64) {
        let mut c = self.connections.write().unwrap_or_else(|e| e.into_inner());
        if r.is_err() { c.data = None; }
        c.tried_at_ms = Some(now);' \
  api_connections_can_cookie_va_loi_thi_giu_ban_cu
cay kiem_goi_hai_lan src/uiserver.rs \
  '                let h = f();' \
  '                let _ = f();
                let h = f();' \
  kiem_telegram_chi_goi_khi_qua_du_hang_rao_va_dung_mot_lan
cay kiem_qua_get_cung_goi src/uiserver.rs \
  '    if path == "/api/connections" {' \
  '    if path == "/api/connections/telegram/check" {
        if let Some(f) = state.telegram_check_fn.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let h = f();
            return json_resp(200, serde_json::json!({ "data": { "ok": h.ok, "detail": h.detail } }));
        }
    }
    if path == "/api/connections" {' \
  kiem_telegram_chi_goi_khi_qua_du_hang_rao_va_dung_mot_lan
cay tu_choi_thanh_loi_may_chu src/uiserver.rs \
  '                return json_resp(
                    200,
                    serde_json::json!({ "data": { "ok": h.ok, "detail": h.detail } }),' \
  '                return json_resp(
                    if h.ok { 200 } else { 502 },
                    serde_json::json!({ "data": { "ok": h.ok, "detail": h.detail } }),' \
  kiem_telegram_bi_tu_choi_van_la_cau_tra_loi_khong_phai_loi_may_chu

ket_thuc
