#!/bin/bash
# Phần dùng chung của các kịch bản đối chứng ngược (đột biến): cấy MỘT lỗi vào mã, bộ test PHẢI đỏ ở ĐÚNG ca; trả mã gốc,
# PHẢI xanh. Không chạy trực tiếp — kịch bản `dot-bien-<việc>.sh` khai ba biến rồi `source` tệp này:
#   DB_TEST = tên bộ test tích hợp (rust/tests/<tên>.rs)
#   DB_TEP  = mảng tệp nguồn sẽ bị cấy (đường tương đối từ rust/)
#   DB_OUT  = thư mục log + bản lưu mã gốc (dưới .tmp/)
# rồi gọi `cay <tên> <tệp> <chuỗi cũ> <chuỗi mới> <ca phải đỏ>` cho từng lỗi và kết bằng `ket_thuc`.
# Kết quả: dòng "DB <tên> => ĐỎ|XANH-OAN|…" và "GOC => XANH|ĐỎ-OAN"; cuối cùng DOT_BIEN_EXIT (0 = mọi lỗi cấy đều bị bắt).
# Binary test được CHÉP ra thư mục sạch rồi mới chạy (cùng lý do với gate.sh: target/debug/deps quá đông mục).
# Bản lưu mã gốc nằm ở `$DB_OUT/<tên tệp>.goc`; chạy dở ⟹ chép tay từ đó về `rust/src/`.
set -u
cd "$(dirname "${BASH_SOURCE[1]}")/../rust" || exit 2
mkdir -p "$DB_OUT" || exit 2
luu() { echo "$DB_OUT/$(basename "$1").goc"; }
for f in "${DB_TEP[@]}"; do cp "$f" "$(luu "$f")" || exit 2; done
sai=0

tra_goc() { for f in "${DB_TEP[@]}"; do cp "$(luu "$f")" "$f"; done; }

# Dựng + chép + chạy. Mã: 0 xanh · 1 đỏ (test hỏng HOẶC không biên dịch được) · 2 không đo được (không thấy binary).
chay() { # $1 = nhãn log
  cargo test --offline --test "$DB_TEST" --no-run --message-format=json > "$DB_OUT/$1.build.json" 2> "$DB_OUT/$1.build.err" || return 1
  local bin
  bin="$(python3 -I -c '
import json,sys
for l in open(sys.argv[1]):
    try: o=json.loads(l)
    except Exception: continue
    if o.get("reason")=="compiler-artifact" and o.get("executable") and o["target"]["name"]==sys.argv[2]: print(o["executable"])
' "$DB_OUT/$1.build.json" "$DB_TEST" | tail -n 1)"
  [ -n "$bin" ] && [ -e "$bin" ] || return 2
  cp "$bin" "$DB_OUT/$1.bin" || return 2
  "$DB_OUT/$1.bin" > "$DB_OUT/$1.log" 2>&1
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
  if [ -f "$DB_OUT/$1.log" ] && grep -q "^test $5 \.\.\. FAILED" "$DB_OUT/$1.log"; then
    echo "DB $1 => ĐỎ (đúng ca $5)"
  else
    echo "DB $1 => ĐỎ SAI CHỖ (ca $5 không đỏ — xem $DB_OUT/$1.log / $1.build.err)"; sai=$((sai+1))
  fi
}

ket_thuc() {
  tra_goc
  chay goc; local rc=$?
  if [ $rc -eq 0 ]; then echo "GOC => XANH (đúng)"; else echo "GOC => ĐỎ-OAN (mã $rc)"; sai=$((sai+1)); fi
  for f in "${DB_TEP[@]}"; do
    cmp -s "$f" "$(luu "$f")" || { echo "⚠ $f KHÔNG khớp bản lưu $(luu "$f")"; sai=$((sai+1)); }
  done
  echo "DOT_BIEN_EXIT=$sai"
  exit "$sai"
}
