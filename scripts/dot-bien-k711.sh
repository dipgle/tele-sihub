#!/bin/bash
# Đối chứng ngược K7.11–K7.12 (`/api/settings` + sửa một trường có so revision): cấy từng lỗi vào mã, bộ
# `tests/ui_settings.rs` PHẢI ĐỎ đúng ca; trả mã gốc, PHẢI XANH.
# Cách chạy + cách đọc kết quả: xem `scripts/dot-bien-lib.sh`. Mã thoát 0 = mọi lỗi cấy đều bị bắt.
DB_TEST=ui_settings
DB_TEP=(src/ui_settings.rs src/uiserver.rs src/pipeline.rs)
DB_OUT=../.tmp/dot-bien-k711
. "$(dirname "$0")/dot-bien-lib.sh"

# ── đọc ──
cay lo_tai_khoan src/ui_settings.rs \
  'const BO_QUA: &[&str] = &["claude_accounts"];' \
  'const BO_QUA: &[&str] = &["khong_co_gi"];' \
  moi_truong_la_cua_tep_co_mat_voi_dung_gia_tri
cay khac_mac_dinh_luon_sai src/ui_settings.rs \
  '"khac_mac_dinh": mac.is_some_and(|m| m != v),' \
  '"khac_mac_dinh": false,' \
  truong_khac_mac_dinh_duoc_danh_dau_kem_mac_dinh
cay giau_truong_chi_ma_co src/ui_settings.rs \
  '.filter(|d| d["key"].as_str().is_some_and(|k| !da_co.contains(k))),' \
  '.filter(|_| false),' \
  truong_ma_co_ma_tep_chua_co_van_hien_va_khong_sua_duoc
cay revision_hang_so src/ui_settings.rs \
  '    crate::sha256::hex(bytes)' \
  '    crate::sha256::hex(&bytes[..bytes.len().min(8)])' \
  revision_la_sha256_cua_byte_tep_va_doi_khi_tep_doi
cay tep_hong_thanh_rong src/ui_settings.rs \
  '.map_err(|e| format!("tệp cấu hình không phải JSON hợp lệ: {e}"))?;' \
  '.unwrap_or_else(|_| json!({}));' \
  tep_hong_la_loi_noi_duoc_khong_phai_danh_sach_rong
cay ap_dung_khop_tien_to_bua src/ui_settings.rs \
  'key == *k' \
  'key.starts_with(k)' \
  bang_ap_dung_co_can_cu_va_truong_la_khong_doan
cay can_cu_tro_lech_dong src/ui_settings.rs \
  '("poll_interval_sec", "ngay", "bin/hubad.rs:434"),' \
  '("poll_interval_sec", "ngay", "bin/hubad.rs:300"),' \
  bang_ap_dung_tro_dung_dong_ma_dang_doc_truong_ay

# ── ghi ──
cay bo_so_revision src/ui_settings.rs \
  '    if hien != revision_da_doc {' \
  '    if false {' \
  revision_cu_thi_tu_choi_va_tep_khong_doi_mot_byte
cay cho_sua_tai_khoan src/ui_settings.rs \
  '    if BO_QUA.contains(&goc) {' \
  '    if false {' \
  sai_kieu_khoa_cam_khoa_la_deu_tu_choi_nguyen_van_va_khong_ghi
cay danh_sach_co_dau_phay_van_ghi src/ui_settings.rs \
  "Some(s) if !s.contains(',') => Ok(s.trim().to_string())," \
  'Some(s) if true => Ok(s.trim().to_string()),' \
  sai_kieu_khoa_cam_khoa_la_deu_tu_choi_nguyen_van_va_khong_ghi
cay set_van_bao_da_dat_duong_dan src/pipeline.rs \
  '    if crate::ui_settings::KHONG_GHI_DUOC.contains(&dotted.trim()) {' \
  '    if false {' \
  set_tu_telegram_cung_tu_choi_duong_dan_khong_ghi_duoc

# ── cửa HTTP ──
cay loi_xoa_ban_cu src/uiserver.rs \
  '    pub fn put_settings(&self, r: Result<serde_json::Value, String>, now: i64) {
        let mut c = self.settings.write().unwrap_or_else(|e| e.into_inner());
        c.tried_at_ms = Some(now);' \
  '    pub fn put_settings(&self, r: Result<serde_json::Value, String>, now: i64) {
        let mut c = self.settings.write().unwrap_or_else(|e| e.into_inner());
        if r.is_err() { c.data = None; }
        c.tried_at_ms = Some(now);' \
  http::get_can_cookie_va_loi_thi_giu_ban_cu
cay thieu_revision_van_goi src/uiserver.rs \
  '    if revision.is_empty() {' \
  '    if false {' \
  http::post_bi_chan_o_hang_rao_thi_khong_goi_cua_ghi
cay khong_thay_ban_dem src/uiserver.rs \
  '                state.put_settings(Ok(v.clone()), now_ms());' \
  '                let _ = v;' \
  http::post_dung_goi_cua_ghi_mot_lan_va_thay_ban_dem_ngay
cay lech_revision_mat_ma_rieng src/uiserver.rs \
  '"code": "lech_revision",' \
  '"code": "tu_choi",' \
  http::lech_revision_va_tu_choi_la_409_co_ma_rieng

ket_thuc
