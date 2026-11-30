#!/bin/bash
# Đối chứng ngược K7.1 (`/api/activity`): cấy từng lỗi vào mã, bộ `tests/ui_activity.rs` PHẢI ĐỎ đúng ca; trả mã gốc, PHẢI XANH.
# Cách chạy + cách đọc kết quả: xem `scripts/dot-bien-lib.sh`. Mã thoát 0 = mọi lỗi cấy đều bị bắt.
DB_TEST=ui_activity
DB_TEP=(src/ui_activity.rs src/uiserver.rs)
DB_OUT=../.tmp/dot-bien-k71
. "$(dirname "$0")/dot-bien-lib.sh"

cay bo_che_bi_mat src/ui_activity.rs \
  'serde_json::from_str::<Value>(&crate::logging::redact(l))' \
  'serde_json::from_str::<Value>(l)' \
  token_bot_trong_nhat_ky_khong_ra_json
cay luon_bo_dong_dau src/ui_activity.rs \
  'if d.cat_dau && !manh.is_empty() {' \
  'if !manh.is_empty() {' \
  tep_nho_hon_khung_khong_bo_dong_nao
cay doan_cat_dau_theo_co_tep src/ui_activity.rs \
  'cat_dau = b[0] != b'"'"'\n'"'"';' \
  'cat_dau = true;' \
  khung_roi_dung_dau_dong_thi_dong_ay_duoc_giu
cay nuot_dong_hong src/ui_activity.rs \
  '        ) else {
            hong += 1;
            continue;
        };' \
  '        ) else {
            continue;
        };' \
  dong_hong_duoc_dem_khong_nuot_thanh_rong
cay khong_gom_cau_lap src/ui_activity.rs \
  'nhom.entry((level, msg))' \
  'nhom.entry((level, format!("{msg}#{dong}")))' \
  canh_bao_lap_duoc_gom_theo_ten_su_kien
cay thieu_tep_thanh_rong src/ui_activity.rs \
  'khong_doc_duoc(format!("không đọc được nhật ký {}: {e}", path.display()))' \
  'json!({ "doc_duoc": true, "dong": 0, "nhom": [] })' \
  thieu_tep_log_la_chua_do_con_tep_rong_la_rong
cay mo_db_tao_tep src/ui_activity.rs \
  'if !db.is_file() {' \
  'if !db.is_file() && rusqlite::Connection::open(db).is_err() {' \
  thieu_co_so_du_lieu_la_chua_do_va_khong_bi_tao_ra
cay gop_do_vao_hong src/ui_activity.rs \
  'coalesce(sum(ok = 0), 0), coalesce(sum(ok IS NULL), 0) FROM runs' \
  'coalesce(sum(ok = 0 OR ok IS NULL), 0), 0 FROM runs' \
  doc_tin_den_runs_lenh_tu_co_so_du_lieu_that
cay loi_xoa_ban_cu src/uiserver.rs \
  '    /// Ghi kết quả một lần làm mới dữ liệu màn «Hoạt động» (K7.1). Lỗi GIỮ bản cũ.
    pub fn put_activity(&self, r: Result<serde_json::Value, String>, now: i64) {
        let mut c = self.activity.write().unwrap_or_else(|e| e.into_inner());
        c.tried_at_ms = Some(now);' \
  '    /// Ghi kết quả một lần làm mới dữ liệu màn «Hoạt động» (K7.1). Lỗi GIỮ bản cũ.
    pub fn put_activity(&self, r: Result<serde_json::Value, String>, now: i64) {
        let mut c = self.activity.write().unwrap_or_else(|e| e.into_inner());
        if r.is_err() { c.data = None; }
        c.tried_at_ms = Some(now);' \
  api_activity_can_cookie_va_loi_thi_giu_ban_cu


ket_thuc
