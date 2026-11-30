#!/bin/bash
# Đối chứng ngược K7.14 (màn «Cài đặt»): cấy NĂM lỗi giao diện vào `ui/settings.js` cùng lúc, chạy `ui-test/e2e-cai-dat.mjs`,
# các ca canh đúng những lỗi ấy PHẢI ĐỎ; trả mã gốc (so byte). Bài e2e xanh trên mã gốc là việc của lượt chạy thường.
# Dùng: bash scripts/dot-bien-ui-k714.sh <đường tới huba>      Mã: 0 = mọi ca phải đỏ đều đỏ · 1 = có ca xanh oan · 2 = không cấy/không đo được
set -u
HUBA="${1:?thiếu đường tới binary huba}"
GOC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TEP="$GOC/ui/settings.js"
OUT="$GOC/.tmp/dot-bien-ui-k714"
mkdir -p "$OUT" || exit 2
cp "$TEP" "$OUT/settings.js.goc" || exit 2
tra_goc() { cp "$OUT/settings.js.goc" "$TEP"; }
trap tra_goc EXIT

python3 -I - "$TEP" <<'PY'
import sys
f = sys.argv[1]
s = open(f, encoding="utf-8").read()
CAY = [
    # 1 · gửi vân tay của bản vừa tự làm mới NGẦM thay cho bản lúc bắt đầu sửa ⟹ ghi đè thay đổi chưa nhìn thấy ⟹ C8
    ("revision: C.sua.rev }),", "revision: d.revision }),"),
    # 2 · «Lưu…» ghi luôn, không hỏi ⟹ C5
    ("else if (viec === 'luu') { C.sua.xacNhan = true; C.kq = null; update(); }", "else if (viec === 'luu') { luu(); }"),
    # 3 · bị từ chối thì đóng ô sửa, mất chữ đang gõ ⟹ C7
    ("kq = { ok: false, key: h.key, msg: j.error || 'Máy chủ huba trả mã ' + r.status };\n        C.sua.xacNhan = false;",
     "kq = { ok: false, key: h.key, msg: j.error || 'Máy chủ huba trả mã ' + r.status };\n        C.sua = null;"),
    # 4 · bỏ escape giá trị ⟹ G1
    ("return s === '' ? '<span class=\"muted\">(rỗng)</span>' : `<code>${esc(s)}</code>`;", "return s === '' ? '<span class=\"muted\">(rỗng)</span>' : `<code>${s}</code>`;"),
    # 5 · trường không ghi được vẫn có nút Sửa ⟹ C4
    ("const nut = dangSua ? '' : h.sua_duoc", "const nut = dangSua ? '' : true"),
]
for cu, moi in CAY:
    if s.count(cu) != 1:
        print(f"KHÔNG CẤY ĐƯỢC: «{cu}» xuất hiện {s.count(cu)} lần (cần đúng 1)")
        sys.exit(3)
    s = s.replace(cu, moi)
open(f, "w", encoding="utf-8").write(s)
PY
[ $? -eq 0 ] || { echo "DOT_BIEN_UI_EXIT=2"; exit 2; }

cd "$GOC/ui-test" || exit 2
bash ~/projects/scripts/cong-node chay e2e --cho-toi-da 2400 -- node e2e-cai-dat.mjs "$HUBA" > "$OUT/cay.log" 2>&1
rc=$?
tra_goc
cmp -s "$TEP" "$OUT/settings.js.goc" || { echo "⚠ $TEP KHÔNG khớp bản lưu"; echo "DOT_BIEN_UI_EXIT=2"; exit 2; }
grep -q '^MAU_SO=' "$OUT/cay.log" || { echo "KHÔNG ĐO ĐƯỢC: e2e không chạy tới cuối (mã $rc) — xem $OUT/cay.log"; echo "DOT_BIEN_UI_EXIT=2"; exit 2; }

sai=0
phai_do() { # $1 = tiền tố dòng ca phải ĐỎ
  if grep -qF "HỎNG $1" "$OUT/cay.log"; then echo "ĐỎ (đúng)   $1"; else echo "XANH-OAN     $1"; sai=$((sai+1)); fi
}
for e in chromium webkit; do
  for c in 'C4 ' 'C5 ' 'C7 ' 'C8 ' 'G1 '; do phai_do "[$e] $c"; done
done
# Z1 phải XANH ngay cả khi giao diện hỏng: lỗi cấy chỉ được chạm bản sao.
if grep -qF 'ĐẠT  Z1 ' "$OUT/cay.log"; then echo "XANH (đúng) Z1 cấu hình thật không bị đụng"; else echo "ĐỎ-OAN       Z1"; sai=$((sai+1)); fi
grep '^MAU_SO=' "$OUT/cay.log"
echo "XANH_OAN=$sai"
[ "$sai" -eq 0 ] || exit 1
exit 0
