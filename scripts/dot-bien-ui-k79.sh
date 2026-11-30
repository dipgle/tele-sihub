#!/bin/bash
# Đối chứng ngược K7.9 (màn «Kết nối»): cấy NĂM lỗi giao diện vào `ui/connections.js` cùng lúc, chạy `ui-test/e2e-ket-noi.mjs`,
# các ca canh đúng những lỗi ấy PHẢI ĐỎ; trả mã gốc (so byte). Bài e2e xanh trên mã gốc là việc của lượt chạy thường.
# Dùng: bash scripts/dot-bien-ui-k79.sh <đường tới huba>      Mã: 0 = mọi ca phải đỏ đều đỏ · 1 = có ca xanh oan · 2 = không cấy/không đo được
set -u
HUBA="${1:?thiếu đường tới binary huba}"
GOC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TEP="$GOC/ui/connections.js"
OUT="$GOC/.tmp/dot-bien-ui-k79"
mkdir -p "$OUT" || exit 2
cp "$TEP" "$OUT/connections.js.goc" || exit 2
tra_goc() { cp "$OUT/connections.js.goc" "$TEP"; }
trap tra_goc EXIT

python3 -I - "$TEP" <<'PY'
import sys
f = sys.argv[1]
s = open(f, encoding="utf-8").read()
CAY = [
    # 1 · câu cảnh báo in cỡ chú thích biểu đồ (9 px) ⟹ G1b
    ('<p class="kn-ghi-chu" data-testid="kn-hubd-he-qua">', '<p class="chart-foot" data-testid="kn-hubd-he-qua">'),
    # 2 · «chưa đo được» của hubd bị gộp vào «không chạy» ⟹ G2 · S6
    ("pill('hong', 'Không chạy') : pill('chua', 'Chưa đo được');", "pill('hong', 'Không chạy') : pill('hong', 'Không chạy');"),
    # 3 · bỏ escape lý do ⟹ G6
    ("dong('Vì sao', 'kn-hubd-ly-do', esc(h.ly_do))", "dong('Vì sao', 'kn-hubd-ly-do', h.ly_do)"),
    # 4 · chiều nhận không đọc được bị nói thành «chưa nhận tin nào» ⟹ G3 · S3
    ("const oNhan = !nhan.doc_duoc ?", "const oNhan = false ?"),
    # 5 · Telegram từ chối vẫn hiện ✓ ⟹ G4
    ("{ ok: !!j.data.ok,", "{ ok: true,"),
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
bash ~/projects/scripts/cong-node chay e2e --cho-toi-da 2400 -- node e2e-ket-noi.mjs "$HUBA" > "$OUT/cay.log" 2>&1
rc=$?
tra_goc
cmp -s "$TEP" "$OUT/connections.js.goc" || { echo "⚠ $TEP KHÔNG khớp bản lưu"; echo "DOT_BIEN_UI_EXIT=2"; exit 2; }
grep -q '^MAU_SO=' "$OUT/cay.log" || { echo "KHÔNG ĐO ĐƯỢC: e2e không chạy tới cuối (mã $rc) — xem $OUT/cay.log"; echo "DOT_BIEN_UI_EXIT=2"; exit 2; }

sai=0
phai_do() { # $1 = tiền tố dòng ca phải ĐỎ
  if grep -qF "HỎNG $1" "$OUT/cay.log"; then echo "ĐỎ (đúng)   $1"; else echo "XANH-OAN     $1"; sai=$((sai+1)); fi
}
for e in chromium webkit; do
  for c in 'G1b ' 'G2 ' 'G3 ' 'G4 ' 'G6 '; do phai_do "[$e] $c"; done
done
phai_do '[bản sao] S3 '
phai_do '[bản sao] S6 '
grep '^MAU_SO=' "$OUT/cay.log"
echo "XANH_OAN=$sai"
[ "$sai" -eq 0 ] || exit 1
exit 0
