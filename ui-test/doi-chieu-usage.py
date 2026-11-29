#!/usr/bin/env python3
"""Đối chiếu /api/usage (Rust, máy chủ THẬT) với bộ đếm Python ĐỘC LẬP trên cùng nhật ký.

Thăm dò/đọc — không tạo dữ liệu. Dùng: python3 doi-chieu-usage.py <URL có vé> <thư mục projects>
In từng dòng SO_SANH và mốc DOI_CHIEU_EXIT=0 (khớp) / 1 (lệch) / 2 (không đo được).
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
        else:
            seen[k] = r  # bản sau thắng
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
rs = {
    "so_luot": data["nguon"]["so_luot"],
    "so_luot_du": data["nguon"]["so_luot_du"],
    "input": sum(k["input"] for k in khoi),
    "cache_read": sum(k["cache_read"] for k in khoi),
    "cache_write": sum(k["cache_write"] for k in khoi),
    "output": sum(k["output"] for k in khoi),
}
print("NGUON", json.dumps(data["nguon"], ensure_ascii=False))
lech = 0
for k in py:
    ok = py[k] == rs[k]
    lech += not ok
    print(f"SO_SANH {k}: rust={rs[k]} python={py[k]} {'KHOP' if ok else 'LECH'}")
# Lưu ý: nhật ký của phiên đang chạy lớn lên giữa hai lần đọc ⟹ lệch nhỏ ở vài lượt cuối là có thể.
print(f"DOI_CHIEU_EXIT={1 if lech else 0}")
sys.exit(1 if lech else 0)
