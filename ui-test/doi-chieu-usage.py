#!/usr/bin/env python3
"""Đối chiếu /api/usage (Rust, máy chủ THẬT) với bộ đếm Python ĐỘC LẬP trên cùng nhật ký.

Thăm dò/đọc — không tạo dữ liệu. Dùng: python3 doi-chieu-usage.py <URL có vé> <thư mục projects> [huba.config.json]
In từng dòng SO_SANH và mốc DOI_CHIEU_EXIT=0 (khớp) / 1 (lệch) / 2 (không đo được).
Có tham số thứ ba ⟹ so thêm token THEO DỰ ÁN: dự án của mỗi lượt = thư mục phiên đứng ở lượt ấy (cwd của chính dòng nhật ký),
tính từ `workspace_root`, lấy thêm một bậc khi bậc đầu là ngăn khai trong `project_roots`.
"""
import glob, http.cookiejar, json, os, sys, time, urllib.request

url, root = sys.argv[1], sys.argv[2]
cj = http.cookiejar.CookieJar()
op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(cj))
try:
    op.open(url, timeout=10).read()  # đổi vé lấy cookie (303 → /)
    data = None
    for _ in range(120):
        t0 = time.time()
        v = json.loads(op.open(url.split("/?")[0] + "/api/usage", timeout=60).read())
        if v.get("data"):
            data = v["data"]
            break
        if v.get("error"):
            print("LOI_MAY_CHU", v["error"])
            break
        time.sleep(2)
except Exception as e:  # noqa: BLE001
    print("KHONG_DO_DUOC", e)
    print("DOI_CHIEU_EXIT=2")
    sys.exit(2)
if not data:
    print("KHONG_DO_DUOC chưa có dữ liệu")
    print("DOI_CHIEU_EXIT=2")
    sys.exit(2)

# Bộ đếm độc lập: cùng luật (khử trùng message.id → requestId, bỏ <synthetic>, đủ 4 trường mới cộng).
seen = {}
nolid = []
cwd_cua = {}
cwd_nolid = []
ts_cua = {}
files = sorted(glob.glob(os.path.join(root, "*", "*.jsonl"))) + sorted(
    glob.glob(os.path.join(root, "*", "*", "subagents", "*.jsonl")))
for f in files:
    for line in open(f, encoding="utf-8", errors="replace"):
        if '"usage"' not in line:
            continue
        try:
            d = json.loads(line)
        except Exception:  # noqa: BLE001
            continue
        if d.get("type") != "assistant":
            continue
        m = d.get("message") or {}
        u = m.get("usage")
        if not isinstance(u, dict) or m.get("model") == "<synthetic>":
            continue
        k = m.get("id") or ("req:" + d["requestId"] if d.get("requestId") else None)
        r = (u.get("input_tokens"), u.get("cache_read_input_tokens"),
             u.get("cache_creation_input_tokens"), u.get("output_tokens"))
        if k is None:
            nolid.append(r)
            cwd_nolid.append([d.get("cwd") or ""])
        else:
            seen[k] = r  # bản sau thắng
            cwd_cua.setdefault(k, []).append(d.get("cwd") or "")  # MỌI cwd của lượt, theo thứ tự gặp
            ts_cua.setdefault(k, d.get("timestamp") or "")
# 🔴 Bộ đo không được đo chính mình đang lớn lên: phiên CHẠY bài này (và mọi phiên đang làm việc) ghi thêm lượt giữa lúc máy
# chủ đọc và lúc Python đọc (đo 30/11: lệch đúng 1 lượt, ở chính dự án của phiên đang đo). Cắt theo mốc lượt MỚI NHẤT mà máy chủ
# đã thấy (`nguon.ts_cuoi`): lượt bắt đầu sau mốc ấy không thuộc ảnh máy chủ chụp.
moc = data["nguon"].get("ts_cuoi") or ""
sau_moc = [k for k in seen if moc and ts_cua.get(k, "") > moc]
for k in sau_moc:
    del seen[k]
print(f"CAT_THEO_MOC ts_cuoi={moc} · bỏ {len(sau_moc)} lượt ghi sau khi máy chủ đọc")
recs = list(seen.values()) + nolid
du = [r for r in recs if all(isinstance(x, int) for x in r)]
py = {
    "so_luot": len(recs),
    "so_luot_du": len(du),
    "input": sum(r[0] for r in du),
    "cache_read": sum(r[1] for r in du),
    "cache_write": sum(r[2] for r in du),
    "output": sum(r[3] for r in du),
}
khoi = data["khoi"]
# 🔴 Chỉ khối CLAUDE: từ K5.6 `/api/usage` gộp cả lượt opencode (đếm từ kho riêng), mà bộ đếm Python này chỉ đọc nhật ký Claude.
# Đo 30/11: so cả khối opencode thì 5/6 chỉ số LỆCH (35.752 lượt so với 28.083) — bộ đối chiếu đã hết đúng từ K5.6 mà không ai chạy lại.
kc = [k for k in khoi if k["cli"] == "claude"]
rs = {
    "so_luot": sum(k["n"] for k in kc),
    "so_luot_du": sum(k["n_du"] for k in kc),
    "input": sum(k["input"] for k in kc),
    "cache_read": sum(k["cache_read"] for k in kc),
    "cache_write": sum(k["cache_write"] for k in kc),
    "output": sum(k["output"] for k in kc),
}
print("NGUON", json.dumps(data["nguon"], ensure_ascii=False))
lech = 0
for k in py:
    ok = py[k] == rs[k]
    lech += not ok
    print(f"SO_SANH {k}: rust={rs[k]} python={py[k]} {'KHOP' if ok else 'LECH'}")
if len(sys.argv) > 3:
    cfg = json.load(open(sys.argv[3]))
    goc = os.path.realpath(os.path.expanduser(cfg["workspace_root"]))
    ngan = {n.strip().strip("/") for n in cfg.get("project_roots", ["", "AI"])} - {""}

    def du_an(cwd):
        if not cwd or not (cwd == goc or cwd.startswith(goc + "/")):
            return ""
        b = [x for x in os.path.relpath(cwd, goc).split("/") if x and x != "."]
        if not b:
            return ""
        return b[0] + "/" + b[1] if b[0] in ngan and len(b) > 1 else b[0]

    def du_an_luot(cwds):
        # Lượt thuộc dự án ĐẦU TIÊN mà một dòng của nó đứng trong; không dòng nào ⟹ ngoài.
        return next((x for x in map(du_an, cwds) if x), "")

    py_da, rs_da = {}, {}
    nhieu = sum(1 for k in seen if len(set(cwd_cua[k])) > 1)
    for r, c in [(seen[k], cwd_cua[k]) for k in seen] + list(zip(nolid, cwd_nolid)):
        if all(isinstance(x, int) for x in r):
            py_da[du_an_luot(c)] = py_da.get(du_an_luot(c), 0) + sum(r)
    for k in khoi:
        if k["cli"] != "claude":
            continue  # opencode đếm từ kho riêng — bộ đếm Python này chỉ đọc nhật ký Claude
        t = k["input"] + k["cache_read"] + k["cache_write"] + k["output"]
        rs_da[k.get("du_an", "<thiếu>")] = rs_da.get(k.get("du_an", "<thiếu>"), 0) + t
    tong = sum(py_da.values()) or 1
    for ten in sorted(set(py_da) | set(rs_da), key=lambda x: -py_da.get(x, 0)):
        a, b = rs_da.get(ten, 0), py_da.get(ten, 0)
        if a == 0 and b == 0:
            continue
        ok = a == b
        lech += not ok
        print(f"SO_SANH du_an[{ten or '(ngoài)'}]: rust={a} python={b} ({b / tong * 100:.1f}%) {'KHOP' if ok else 'LECH'}")
    a, b = data["nguon"].get("luot_nhieu_cwd"), nhieu
    lech += a != b
    print(f"SO_SANH luot_nhieu_cwd: rust={a} python={b} {'KHOP' if a == b else 'LECH'}")
    print(f"DU_AN: {len(py_da)} nhóm · ngoài dự án {py_da.get('', 0) / tong * 100:.1f}% token")
# Lưu ý: nhật ký của phiên đang chạy lớn lên giữa hai lần đọc ⟹ lệch nhỏ ở vài lượt cuối là có thể.
print(f"DOI_CHIEU_EXIT={1 if lech else 0}")
sys.exit(1 if lech else 0)
