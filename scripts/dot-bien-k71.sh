#!/bin/bash
# Đối chứng ngược K7.1 (`/api/activity`): cấy từng lỗi vào mã, bộ `tests/ui_activity.rs` PHẢI ĐỎ; trả mã gốc, PHẢI XANH.
# Kết quả: dòng "DB <tên> => ĐỎ|XANH-OAN" và "GOC => XANH|ĐỎ-OAN"; cuối cùng DOT_BIEN_EXIT (0 = mọi lỗi cấy đều bị bắt).
# Binary test được CHÉP ra thư mục sạch rồi mới chạy (cùng lý do với gate.sh: target/debug/deps quá đông mục).
# Bản lưu mã gốc nằm ở `.tmp/dot-bien-k71/<tên tệp>.goc`; chạy dở ⟹ chép tay từ đó về `rust/src/`.
set -u
cd "$(dirname "$0")/../rust" || exit 2
TEP=(src/ui_activity.rs src/uiserver.rs)
OUT=../.tmp/dot-bien-k71
mkdir -p "$OUT" || exit 2
luu() { echo "$OUT/$(basename "$1").goc"; }
for f in "${TEP[@]}"; do cp "$f" "$(luu "$f")" || exit 2; done
sai=0

tra_goc() { for f in "${TEP[@]}"; do cp "$(luu "$f")" "$f"; done; }

# Dựng + chép + chạy. Mã: 0 xanh · 1 đỏ (test hỏng HOẶC không biên dịch được) · 2 không đo được (không thấy binary).
chay() { # $1 = nhãn log
  cargo test --offline --test ui_activity --no-run --message-format=json > "$OUT/$1.build.json" 2> "$OUT/$1.build.err" || return 1
  local bin
  bin="$(python3 -I -c '
import json,sys
for l in open(sys.argv[1]):
    try: o=json.loads(l)
    except Exception: continue
    if o.get("reason")=="compiler-artifact" and o.get("executable") and o["target"]["name"]=="ui_activity": print(o["executable"])
' "$OUT/$1.build.json" | tail -n 1)"
  [ -n "$bin" ] && [ -e "$bin" ] || return 2
  cp "$bin" "$OUT/$1.bin" || return 2
  "$OUT/$1.bin" > "$OUT/$1.log" 2>&1
}

cay() { # $1 = tên, $2 = tệp, $3 = chuỗi cũ, $4 = chuỗi mới, $5 = ca PHẢI đỏ
  tra_goc
  python3 -I - "$2" "$3" "$4" <<'PY'
import sys
f, cu, moi = sys.argv[1:4]
s = open(f, encoding="utf-8").read()
if s.count(cu) != 1:
    print(f"KHÔNG CẤY ĐƯỢC: «{cu}» xuất hiện {s.count(cu)} lần (cần đúng 1)")
    sys.exit(3)
open(f, "w", encoding="utf-8").write(s.replace(cu, moi))
PY
  if [ $? -ne 0 ]; then echo "DB $1 => KHÔNG CẤY ĐƯỢC"; sai=$((sai+1)); return; fi
  chay "$1"; local rc=$?
  if [ $rc -eq 2 ]; then echo "DB $1 => KHÔNG ĐO ĐƯỢC (không thấy binary)"; sai=$((sai+1)); return; fi
  if [ $rc -eq 0 ]; then echo "DB $1 => XANH-OAN (lỗi cấy mà test vẫn xanh)"; sai=$((sai+1)); return; fi
  # Đỏ phải đỏ ĐÚNG CA: biên dịch hỏng hay ca khác đỏ thì chưa chứng minh được gì về lỗi vừa cấy.
  if [ -f "$OUT/$1.log" ] && grep -q "^test $5 \.\.\. FAILED" "$OUT/$1.log"; then
    echo "DB $1 => ĐỎ (đúng ca $5)"
  else
    echo "DB $1 => ĐỎ SAI CHỖ (ca $5 không đỏ — xem $OUT/$1.log / $1.build.err)"; sai=$((sai+1))
  fi
}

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

tra_goc
chay goc; rc=$?
if [ $rc -eq 0 ]; then echo "GOC => XANH (đúng)"; else echo "GOC => ĐỎ-OAN (mã $rc)"; sai=$((sai+1)); fi
for f in "${TEP[@]}"; do
  cmp -s "$f" "$(luu "$f")" || { echo "⚠ $f KHÔNG khớp bản lưu $(luu "$f")"; sai=$((sai+1)); }
done
echo "DOT_BIEN_EXIT=$sai"
exit $sai
