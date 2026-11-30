#!/bin/bash
# Đối chứng ngược K7.4 (`/api/projects`): cấy từng lỗi vào mã, bộ `tests/ui_projects.rs` PHẢI ĐỎ đúng ca; trả mã gốc, PHẢI XANH.
# Cách chạy + cách đọc kết quả: xem `scripts/dot-bien-lib.sh`. Mã thoát 0 = mọi lỗi cấy đều bị bắt.
DB_TEST=ui_projects
DB_TEP=(src/ui_projects.rs src/uiserver.rs)
DB_OUT=../.tmp/dot-bien-k74
. "$(dirname "$0")/dot-bien-lib.sh"

cay giau_ngan_khong_doc_duoc src/ui_projects.rs \
  '                        "doc_duoc": false,' \
  '                        "doc_duoc": true,' \
  ngan_khong_doc_duoc_duoc_noi_ra_va_khong_keo_ngan_khac
cay khong_giai_symlink src/ui_projects.rs \
  'std::fs::canonicalize(&dir).ok().map(|p| p.display().to_string())' \
  'Some(dir.display().to_string())' \
  du_an_la_symlink_co_duong_that_de_ghep_voi_cwd_cua_phien
cay ngan_luon_la_goc src/ui_projects.rs \
  '.map(|(r, _)| ten_ngan(r).to_string());' \
  '.map(|_| String::new());' \
  danh_sach_du_an_dung_tap_new_nhan_va_dung_cho_mo_phien
cay luat_doan_theo_git src/ui_projects.rs \
  '"claude_md": dir.join("CLAUDE.md").is_file(),' \
  '"claude_md": dir.join(".git").exists(),' \
  danh_sach_du_an_dung_tap_new_nhan_va_dung_cho_mo_phien
cay loi_xoa_ban_cu src/uiserver.rs \
  '    pub fn put_projects(&self, r: Result<serde_json::Value, String>, now: i64) {
        let mut c = self.projects.write().unwrap_or_else(|e| e.into_inner());
        c.tried_at_ms = Some(now);' \
  '    pub fn put_projects(&self, r: Result<serde_json::Value, String>, now: i64) {
        let mut c = self.projects.write().unwrap_or_else(|e| e.into_inner());
        if r.is_err() { c.data = None; }
        c.tried_at_ms = Some(now);' \
  api_projects_can_cookie_va_loi_thi_giu_ban_cu

ket_thuc
