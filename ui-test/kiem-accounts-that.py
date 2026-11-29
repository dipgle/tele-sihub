#!/usr/bin/env python3
"""Thăm dò CHỈ ĐỌC: /api/accounts trên cấu hình THẬT không chứa giá trị bí mật thật nào.

Gom ứng viên bí mật: giá trị `extra_env`, chuỗi lá trong `opencode_config`, giá trị trong mọi `env_file` và huba.env.
KHÔNG in giá trị — chỉ in số đếm. Mã: 0 sạch · 1 rò · 2 không đo được.
"""
import http.cookiejar, json, os, sys, time, urllib.request

url, cfg_path = sys.argv[1], sys.argv[2]
cfg = json.load(open(cfg_path))
cands = set()

def la(v):
    if isinstance(v, str):
        if len(v) >= 8:
            cands.add(v)
    elif isinstance(v, dict):
        for x in v.values():
            la(x)
    elif isinstance(v, list):
        for x in v:
            la(x)

def env_file(p):
    p = os.path.expanduser(p)
    try:
        for line in open(p):
            if "=" in line and not line.lstrip().startswith("#"):
                v = line.split("=", 1)[1].strip().strip('"').strip("'")
                if len(v) >= 8:
                    cands.add(v)
    except OSError:
        pass

for a in cfg.get("claude_accounts", []):
    la(a.get("extra_env") or {})
    la(a.get("opencode_config") or {})
    if a.get("env_file"):
        env_file(a["env_file"])
env_file(os.path.join(os.path.dirname(cfg_path), "huba.env"))
# Bỏ ứng viên trùng với thứ CÔNG KHAI (đường dẫn, URL) — chúng không phải bí mật và sẽ có trong JSON đúng ý.
pub = set()
for a in cfg.get("claude_accounts", []):
    for k in ("config_dir", "base_url", "env_file", "launch", "model"):
        if a.get(k):
            pub.add(a[k])
cands -= pub

op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
op.open(url, timeout=10).read()
body = None
for _ in range(60):
    v = json.loads(op.open(url.split("/?")[0] + "/api/accounts", timeout=30).read())
    if v.get("data"):
        body = json.dumps(v["data"], ensure_ascii=False)
        break
    time.sleep(1)
if body is None:
    print("KHONG_DO_DUOC: /api/accounts chưa có dữ liệu")
    sys.exit(2)
if not cands:
    print("KHONG_DO_DUOC: không gom được ứng viên bí mật nào để so (phép kiểm sẽ mù)")
    sys.exit(2)
ro = sum(1 for c in cands if c in body)
d = json.loads(body)
print(f"UNG_VIEN={len(cands)} RO={ro} TAI_KHOAN={len(d['accounts'])}")
for a in d["accounts"]:
    q = a.get("quota") or {}
    print(f"  {a['name']:8} {a['cli']:9} khoa={a['locked']!s:5} chan_doan={a['checks']['ok']}/{a['checks']['total']} "
          f"tuan={q.get('week_pct')} 5h={q.get('hour5_pct')} model={a.get('model')}")
sys.exit(1 if ro else 0)
