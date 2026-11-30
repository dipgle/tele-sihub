//! Báo cáo token (K5) — bộ thu usage từ nhật ký phiên của Claude CLI.
//!
//! Phạm vi do chủ máy thu gọn 15/11 (`docs/thiet-ke-desktop.md` §9): **chỉ đếm token đã dùng**,
//! không tiền, không gọi dịch vụ nào. Nguồn = chính nhật ký `.jsonl` CLI đã ghi.
//!
//! 🔴 Một lượt gọi model ⟹ NHIỀU dòng trong nhật ký: CLI ghi một dòng cho mỗi khối nội dung
//! và chép nguyên `usage` vào từng dòng. Đo 30/11 trên `6c397cb0…`: 1.901 dòng có usage /
//! 927 `message.id` ⟹ cộng thẳng là gần gấp đôi. Khử trùng theo `message.id` (rơi về
//! `requestId`), XUYÊN TỆP: phiên resume/fork chép lại lịch sử thì lượt cũ không bị tính hai lần.
//!
//! Ba trạng thái giữ riêng: số thật (kể cả 0 thật) · thiếu trường (`None`, «chưa đo») · dòng hỏng
//! (đếm ở `Scan::dong_hong` + ghi log). Không có chỗ nào biến «thiếu» thành 0.
//!
//! Tài khoản: trên máy này mọi `~/.claude-accN/projects` là symlink về CÙNG một thư mục
//! (đo 30/11), nên thư mục nhật ký KHÔNG nói được phiên thuộc tài khoản nào — bộ thu này
//! không đoán tài khoản (thiết kế §9: nhóm «chưa quy thuộc»).

use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::BufRead;
use std::path::{Path, PathBuf};

/// Một lượt gọi model đã khử trùng.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct UsageRec {
    pub msg_id: String,
    pub session_id: String,
    pub ts: String,
    pub model: String,
    pub cwd: String,
    /// cwd KHÁC mà các dòng trùng `message.id` của cùng lượt mang, theo thứ tự gặp. CLI ghi mỗi khối nội dung một dòng, và
    /// giữa các dòng ấy shell có thể đã `cd` hoặc bị đặt lại về gốc (đo 30/11: 1.871 / 28.084 lượt). Xem [`du_an_cua_luot`].
    #[serde(skip)]
    pub cwd_khac: Vec<String>,
    pub subagent: bool,
    /// Input CHƯA cache (Claude: `input_tokens` không gồm hai trường cache).
    pub input: Option<u64>,
    pub cache_read: Option<u64>,
    pub cache_write: Option<u64>,
    pub output: Option<u64>,
    /// Token suy luận khi nguồn khai RIÊNG (opencode). Chưa biết có nằm trong `output` không ⟹ KHÔNG cộng vào tổng.
    pub reasoning: Option<u64>,
    /// `claude` | `opencode`.
    pub cli: String,
    /// Tài khoản khi nguồn nói chắc (kho opencode thuộc đúng một acc). Rỗng = chưa quy thuộc.
    pub tai_khoan: String,
    #[serde(skip)]
    pub request_id: String,
}

impl UsageRec {
    /// Đủ bốn thành phần ⟹ được vào «tổng đầy đủ».
    pub fn du(&self) -> bool {
        self.input.is_some()
            && self.cache_read.is_some()
            && self.cache_write.is_some()
            && self.output.is_some()
    }
    /// Input tổng = chưa cache + đọc cache + ghi cache. Thiếu một phần ⟹ `None`, không đoán.
    pub fn input_tong(&self) -> Option<u64> {
        Some(self.input? + self.cache_read? + self.cache_write?)
    }
    /// Tổng token = input tổng + output.
    pub fn tong(&self) -> Option<u64> {
        Some(self.input_tong()? + self.output?)
    }
    /// Ngày theo UTC (10 ký tự đầu của mốc ISO). Rỗng nếu nhật ký không có mốc.
    pub fn ngay_utc(&self) -> &str {
        self.ts.get(..10).unwrap_or("")
    }
}

/// Kết quả một lượt quét — kèm MẪU SỐ để màn hình nói được độ phủ.
#[derive(Debug, Default, Serialize)]
pub struct Scan {
    pub recs: Vec<UsageRec>,
    pub so_tep: usize,
    pub tep_loi: usize,
    /// Dòng assistant có `usage` (không gồm `<synthetic>`), TRƯỚC khử trùng.
    pub dong_co_usage: usize,
    /// Dòng lặp lại một lượt đã có, cùng số.
    pub dong_trung: usize,
    /// Dòng lặp lại một lượt đã có nhưng KHÁC số — giữ bản sau, đếm ở đây.
    pub xung_dot: usize,
    /// Dòng mang chữ `"usage"` mà không đọc được JSON (dòng khác không được parse nên không đếm).
    pub dong_hong: usize,
    /// Dòng CLI tự sinh (`model: "<synthetic>"`), không phải lượt gọi model.
    pub dong_synthetic: usize,
    /// Dòng có usage mà không có `message.id` lẫn `requestId` ⟹ không khử trùng được, vẫn tính.
    pub dong_khong_id: usize,
    #[serde(skip)]
    da_thay: HashMap<String, usize>,
}

fn so(u: &Value, k: &str) -> Option<u64> {
    u.get(k).and_then(Value::as_u64)
}

fn chu(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

/// Quét MỘT nhật ký. `ten` chỉ để ghi log khi có dòng hỏng.
pub fn quet_claude<R: BufRead>(r: R, ten: &str, scan: &mut Scan) {
    quet_mot(r, ten, false, scan)
}

fn quet_mot<R: BufRead>(r: R, ten: &str, subagent: bool, scan: &mut Scan) {
    let hong_truoc = scan.dong_hong;
    for line in r.lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                scan.dong_hong += 1;
                crate::logging::warn(
                    "usage_read_line_failed",
                    json!({"file": ten, "err": e.to_string()}),
                );
                break;
            }
        };
        // Lọc rẻ trước khi parse: nhật ký vài chục MB, phần lớn là dòng tool_result. Dòng không
        // mang chữ `"usage"` không thể là một lượt gọi model ⟹ bỏ qua mà không parse.
        if !line.contains("\"usage\"") {
            continue;
        }
        let d: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => {
                scan.dong_hong += 1;
                continue;
            }
        };
        if d.get("type").and_then(Value::as_str) != Some("assistant") {
            continue;
        }
        let m = match d.get("message") {
            Some(m) => m,
            None => continue,
        };
        let u = match m.get("usage") {
            Some(u) if u.is_object() => u,
            _ => continue,
        };
        let model = chu(m, "model");
        if model == "<synthetic>" {
            scan.dong_synthetic += 1;
            continue;
        }
        scan.dong_co_usage += 1;
        let rec = UsageRec {
            msg_id: chu(m, "id"),
            session_id: chu(&d, "sessionId"),
            ts: chu(&d, "timestamp"),
            model,
            cwd: chu(&d, "cwd"),
            cwd_khac: Vec::new(),
            subagent: subagent || d.get("isSidechain").and_then(Value::as_bool) == Some(true),
            input: so(u, "input_tokens"),
            cache_read: so(u, "cache_read_input_tokens"),
            cache_write: so(u, "cache_creation_input_tokens"),
            output: so(u, "output_tokens"),
            reasoning: None,
            cli: "claude".into(),
            tai_khoan: String::new(),
            request_id: String::new(),
        };
        let rq = chu(&d, "requestId");
        dua_vao(scan, rec, &rq);
    }
    let hong = scan.dong_hong - hong_truoc;
    if hong > 0 {
        crate::logging::warn("usage_bad_lines", json!({"file": ten, "lines": hong}));
    }
}

/// Đưa MỘT bản ghi vào `scan`, khử trùng theo `message.id` → `requestId`.
fn dua_vao(scan: &mut Scan, mut rec: UsageRec, request_id: &str) {
    rec.request_id = request_id.to_string();
    let khoa = if !rec.msg_id.is_empty() {
        rec.msg_id.clone()
    } else if !request_id.is_empty() {
        format!("req:{request_id}")
    } else {
        scan.dong_khong_id += 1;
        scan.recs.push(rec);
        return;
    };
    match scan.da_thay.get(&khoa) {
        Some(&i) => {
            // Giữ mọi cwd KHÁC mà lượt này từng mang (thứ tự gặp), kể cả khi bản ghi bị thay vì số liệu lệch.
            let mut cwds: Vec<String> = std::iter::once(scan.recs[i].cwd.clone())
                .chain(scan.recs[i].cwd_khac.iter().cloned())
                .collect();
            // Bản đến sau có thể đã gom cwd riêng trong tệp của nó (gộp xuyên tệp) — giữ cả những cái ấy.
            for c in std::iter::once(&rec.cwd).chain(rec.cwd_khac.iter()) {
                if !cwds.contains(c) {
                    cwds.push(c.clone());
                }
            }
            let cu = &scan.recs[i];
            let cung_so = cu.input == rec.input
                && cu.cache_read == rec.cache_read
                && cu.cache_write == rec.cache_write
                && cu.output == rec.output;
            if cung_so {
                scan.dong_trung += 1;
                if rec.subagent && !cu.subagent {
                    scan.recs[i].subagent = true;
                }
                scan.recs[i].cwd_khac = cwds.split_off(1);
            } else {
                scan.xung_dot += 1;
                let sub = cu.subagent || rec.subagent;
                // Số liệu lấy bản SAU (như cũ); cwd chính vẫn là cwd gặp ĐẦU TIÊN của lượt.
                let dau = cwds.remove(0);
                scan.recs[i] = UsageRec {
                    subagent: sub,
                    cwd: dau,
                    cwd_khac: cwds,
                    ..rec
                };
            }
        }
        None => {
            scan.da_thay.insert(khoa, scan.recs.len());
            scan.recs.push(rec);
        }
    }
}

/// Liệt kê nhật ký: `<root>/<thư-mục-dự-án>/<phiên>.jsonl` (cha) và
/// `<root>/<thư-mục-dự-án>/<phiên>/subagents/*.jsonl` (con). Thứ tự cố định: cha trước con,
/// tên tăng dần ⟹ hai lượt quét cùng dữ liệu ra cùng kết quả.
fn liet_ke(root: &Path, tep_loi: &mut usize) -> Result<Vec<(PathBuf, bool)>> {
    let du_an = std::fs::read_dir(root).with_context(|| format!("đọc {}", root.display()))?;
    let mut tep: Vec<(PathBuf, bool)> = Vec::new();
    for d in du_an.flatten() {
        let p = d.path();
        if !p.is_dir() {
            continue;
        }
        let Ok(ds) = std::fs::read_dir(&p) else {
            *tep_loi += 1;
            crate::logging::warn(
                "usage_dir_unreadable",
                json!({"dir": p.display().to_string()}),
            );
            continue;
        };
        for e in ds.flatten() {
            let q = e.path();
            if q.extension().and_then(|x| x.to_str()) == Some("jsonl") {
                tep.push((q, false));
            } else if q.is_dir() {
                if let Ok(sub) = std::fs::read_dir(q.join("subagents")) {
                    for s in sub.flatten() {
                        let sp = s.path();
                        if sp.extension().and_then(|x| x.to_str()) == Some("jsonl") {
                            tep.push((sp, true));
                        }
                    }
                }
            }
        }
    }
    tep.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    Ok(tep)
}

/// Bộ đệm theo TỆP: chỉ đọc lại tệp đổi cỡ hoặc mtime. Nhật ký trên máy này 718 MB / 289 tệp
/// (đo 30/11) ⟹ quét lại cả cây mỗi lần làm mới là phí; phiên đang chạy chỉ làm đổi vài tệp.
#[derive(Default)]
pub struct BoNho {
    tep: HashMap<PathBuf, (u64, Option<std::time::SystemTime>, Scan)>,
    /// Số tệp phải đọc lại ở lượt `quet` gần nhất (để bài kiểm đo được bộ đệm có tác dụng).
    pub doc_lai: usize,
}

impl BoNho {
    /// Quét `root`, dùng lại kết quả của tệp không đổi, rồi GỘP + khử trùng XUYÊN TỆP.
    pub fn quet(&mut self, root: &Path) -> Result<Scan> {
        let mut tep_loi = 0usize;
        let ds = liet_ke(root, &mut tep_loi)?;
        let mut con: HashMap<PathBuf, (u64, Option<std::time::SystemTime>, Scan)> = HashMap::new();
        self.doc_lai = 0;
        for (p, sub) in &ds {
            let meta = match std::fs::metadata(p) {
                Ok(m) => m,
                Err(e) => {
                    tep_loi += 1;
                    crate::logging::warn(
                        "usage_file_unreadable",
                        json!({"file": p.display().to_string(), "err": e.to_string()}),
                    );
                    continue;
                }
            };
            let (len, mt) = (meta.len(), meta.modified().ok());
            if let Some(cu) = self.tep.remove(p) {
                if cu.0 == len && cu.1 == mt && mt.is_some() {
                    con.insert(p.clone(), cu);
                    continue;
                }
            }
            match std::fs::File::open(p) {
                Ok(f) => {
                    let mut s = Scan::default();
                    quet_mot(
                        std::io::BufReader::new(f),
                        &p.display().to_string(),
                        *sub,
                        &mut s,
                    );
                    self.doc_lai += 1;
                    con.insert(p.clone(), (len, mt, s));
                }
                Err(e) => {
                    tep_loi += 1;
                    crate::logging::warn(
                        "usage_file_unreadable",
                        json!({"file": p.display().to_string(), "err": e.to_string()}),
                    );
                }
            }
        }
        // Tệp đã biến mất rơi khỏi bộ đệm ở đây (chỉ giữ tệp vừa thấy).
        self.tep = con;
        let mut tong = Scan {
            tep_loi,
            ..Scan::default()
        };
        for (p, _) in &ds {
            let Some((_, _, s)) = self.tep.get(p) else {
                continue;
            };
            tong.so_tep += 1;
            tong.dong_co_usage += s.dong_co_usage;
            tong.dong_trung += s.dong_trung;
            tong.xung_dot += s.xung_dot;
            tong.dong_hong += s.dong_hong;
            tong.dong_synthetic += s.dong_synthetic;
            // `dong_khong_id` được `dua_vao` đếm lại khi gộp — không cộng ở đây (tránh đếm hai lần).
            for r in &s.recs {
                let rq = r.request_id.clone();
                dua_vao(&mut tong, r.clone(), &rq);
            }
        }
        Ok(tong)
    }
}

/// Quét một lần, không bộ đệm.
pub fn quet_thu_muc(root: &Path) -> Result<Scan> {
    BoNho::default().quet(root)
}

/// Đối chiếu một kho opencode: tổng theo LƯỢT (thứ được tính) vs bộ đếm TÍCH LUỸ của phiên (`session_v2.tokens_*`).
#[derive(Debug, Default, Clone, Serialize)]
pub struct OpencodeNguon {
    pub tai_khoan: String,
    pub so_phien: u64,
    pub so_luot: u64,
    pub luot_thieu: u64,
    pub input_luot: u64,
    pub output_luot: u64,
    pub input_phien: u64,
    pub output_phien: u64,
    pub loi: Option<String>,
}

/// Đọc usage từ kho opencode của MỘT tài khoản (chỉ đọc).
///
/// Đo 30/11 (acc8 4.820 lượt · acc9 2.824 lượt): mỗi lượt `session_message.type='assistant'` mang
/// `data.tokens = {input, output, reasoning, cache:{read,write}}`; `input` KHÔNG gồm cache (cache.read > input ở 98 %
/// lượt) ⟹ cùng ngữ nghĩa Claude. Bộ đếm của phiên là tích luỹ và KHÔNG bằng tổng lượt còn trong kho ⟹ tính theo
/// LƯỢT, phần chênh trả về ở [`OpencodeNguon`] để màn hình nói ra. Lượt thiếu `tokens` (đang chạy / hỏng) ⟹ `None`.
pub fn quet_opencode(db: &Path, tai_khoan: &str, scan: &mut Scan) -> OpencodeNguon {
    let mut ng = OpencodeNguon {
        tai_khoan: tai_khoan.to_string(),
        ..Default::default()
    };
    let r = (|| -> Result<()> {
        let conn = rusqlite::Connection::open_with_flags(
            db,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.busy_timeout(std::time::Duration::from_millis(500))?;
        let mut st = conn.prepare(
            "SELECT m.id, m.session_id, m.time_created, m.data, s.directory, s.parent_id \
             FROM session_message m JOIN session_v2 s ON s.id = m.session_id \
             WHERE m.type = 'assistant' ORDER BY m.time_created, m.id",
        )?;
        let mut rows = st.query([])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let sid: String = row.get(1)?;
            let t: i64 = row.get(2)?;
            let data: String = row.get(3)?;
            let dir: String = row.get::<_, Option<String>>(4)?.unwrap_or_default();
            let parent: Option<String> = row.get(5)?;
            let d: Value = match serde_json::from_str(&data) {
                Ok(v) => v,
                Err(_) => {
                    scan.dong_hong += 1;
                    continue;
                }
            };
            let tk = d.get("tokens");
            let g = |k: &str| tk.and_then(|x| x.get(k)).and_then(Value::as_u64);
            let c = |k: &str| {
                tk.and_then(|x| x.get("cache"))
                    .and_then(|x| x.get(k))
                    .and_then(Value::as_u64)
            };
            let ts = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(t)
                .map(|x| x.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
                .unwrap_or_default();
            let rec = UsageRec {
                msg_id: format!("oc:{tai_khoan}:{id}"),
                session_id: sid,
                ts,
                model: d
                    .get("model")
                    .and_then(|m| m.get("id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                cwd: dir,
                cwd_khac: Vec::new(),
                subagent: parent.is_some_and(|p| !p.is_empty()),
                input: g("input"),
                cache_read: c("read"),
                cache_write: c("write"),
                output: g("output"),
                reasoning: g("reasoning"),
                cli: "opencode".into(),
                tai_khoan: tai_khoan.to_string(),
                request_id: String::new(),
            };
            ng.so_luot += 1;
            if rec.du() {
                ng.input_luot += rec.input.unwrap_or(0);
                ng.output_luot += rec.output.unwrap_or(0);
            } else {
                ng.luot_thieu += 1;
            }
            scan.dong_co_usage += 1;
            dua_vao(scan, rec, "");
        }
        let (n, i, o): (i64, Option<i64>, Option<i64>) = conn.query_row(
            "SELECT count(*), sum(tokens_input), sum(tokens_output) FROM session_v2",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        ng.so_phien = n.max(0) as u64;
        ng.input_phien = i.unwrap_or(0).max(0) as u64;
        ng.output_phien = o.unwrap_or(0).max(0) as u64;
        Ok(())
    })();
    if let Err(e) = r {
        crate::logging::warn(
            "usage_opencode_unreadable",
            json!({"db": db.display().to_string(), "acc": tai_khoan, "err": e.to_string()}),
        );
        ng.loi = Some(e.to_string());
    }
    ng
}

/// Kết quả quy thuộc tài khoản cho lượt Claude — kèm mẫu số để màn hình nói được tỷ lệ.
#[derive(Debug, Default, Clone, Serialize)]
pub struct QuyThuoc {
    /// Số phiên Claude có lượt.
    pub so_phien: u64,
    /// Phiên có dấu vết ở ĐÚNG một tài khoản ⟹ đã gán.
    pub da_gan: u64,
    /// Phiên có dấu vết ở NHIỀU tài khoản ⟹ không đoán.
    pub nhieu_acc: u64,
    /// Thư mục dấu vết là symlink ⟹ bỏ (không phải bằng chứng riêng của acc).
    pub bo_symlink: u64,
}

/// Gán tài khoản cho lượt Claude theo `session-env/<id>` · `file-history/<id>` trong thư mục cấu hình của từng acc.
///
/// Thư mục nhật ký chung (symlink) KHÔNG nói được tài khoản; hai thư mục này thì riêng (đo 30/11: 174/247 nhật ký thuộc
/// đúng một acc, 0 thuộc nhiều acc). Đúng một acc ⟹ gán · nhiều acc ⟹ để trống + đếm · symlink ⟹ bỏ + đếm.
/// Lượt đã có tài khoản (opencode) không bị đụng.
pub fn quy_thuoc_claude(scan: &mut Scan, accs: &[(String, PathBuf)]) -> QuyThuoc {
    let mut q = QuyThuoc::default();
    let mut chu: HashMap<String, Vec<String>> = HashMap::new();
    for (ten, dir) in accs {
        for sub in ["session-env", "file-history"] {
            let d = dir.join(sub);
            match std::fs::symlink_metadata(&d) {
                Ok(m) if m.file_type().is_symlink() => {
                    q.bo_symlink += 1;
                    continue;
                }
                Ok(m) if m.is_dir() => {}
                _ => continue,
            }
            let Ok(rd) = std::fs::read_dir(&d) else {
                crate::logging::warn(
                    "usage_attribution_dir_unreadable",
                    json!({"dir": d.display().to_string()}),
                );
                continue;
            };
            for e in rd.flatten() {
                let id = e.file_name().to_string_lossy().to_string();
                let v = chu.entry(id).or_default();
                if !v.contains(ten) {
                    v.push(ten.clone());
                }
            }
        }
    }
    let mut phien: HashMap<String, Option<String>> = HashMap::new();
    for r in scan.recs.iter_mut() {
        if r.cli != "claude" || !r.tai_khoan.is_empty() {
            continue;
        }
        let gan = phien.entry(r.session_id.clone()).or_insert_with(|| {
            match chu.get(&r.session_id).map(|v| v.as_slice()) {
                Some([mot]) => Some(mot.clone()),
                _ => None,
            }
        });
        if let Some(t) = gan {
            r.tai_khoan = t.clone();
        }
    }
    q.so_phien = phien.len() as u64;
    q.da_gan = phien.values().filter(|v| v.is_some()).count() as u64;
    q.nhieu_acc = phien
        .keys()
        .filter(|id| chu.get(*id).is_some_and(|v| v.len() > 1))
        .count() as u64;
    q
}

/// Dự án của một `cwd`, cùng dạng với `folder` của phiên (`huba`, `AI/codetrail`): thành phần ĐẦU dưới gốc workspace; khi
/// thành phần đầu là một NGĂN đã khai (`project_roots`, vd `AI`) thì lấy thêm bậc sau. Đứng ngay gốc, hoặc ngoài gốc ⟹ rỗng.
pub fn du_an_cua(cwd: &str, goc: &Path, ngan: &[String]) -> String {
    let Ok(rel) = Path::new(cwd).strip_prefix(goc) else {
        return String::new();
    };
    let mut bac = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string());
    let Some(dau) = bac.next() else {
        return String::new();
    };
    let la_ngan = ngan
        .iter()
        .any(|n| n.trim().trim_matches('/') == dau.as_str());
    match bac.next() {
        Some(sau) if la_ngan => format!("{dau}/{sau}"),
        _ => dau,
    }
}

/// Dự án của MỘT lượt: dự án ĐẦU TIÊN mà một dòng của lượt đứng trong (cwd chính trước, rồi các cwd khác theo thứ tự gặp);
/// không dòng nào đứng trong dự án ⟹ rỗng. «Dòng đầu thắng» trần đưa cả lượt về «ngoài» chỉ vì dòng đầu được ghi trước lệnh `cd`.
pub fn du_an_cua_luot(r: &UsageRec, goc: &Path, ngan: &[String]) -> String {
    std::iter::once(&r.cwd)
        .chain(r.cwd_khac.iter())
        .map(|c| du_an_cua(c, goc, ngan))
        .find(|d| !d.is_empty())
        .unwrap_or_default()
}

/// Gom về «khối» (ngày giờ máy × model × phiên) để giao diện tự lọc/cộng mà không phải tải
/// từng lượt. Tổng chỉ cộng bản ghi ĐỦ; `n - n_du` là phần thiếu, công bố riêng.
pub fn tong_hop(
    scan: &Scan,
    goc: &Path,
    ngan: &[String],
    oc: &[OpencodeNguon],
    qt: Option<&QuyThuoc>,
) -> Value {
    use chrono::{DateTime, Local};
    #[derive(Default)]
    struct K {
        n: u64,
        n_du: u64,
        n_sub: u64,
        input: u64,
        cache_read: u64,
        cache_write: u64,
        output: u64,
        reasoning: u64,
    }
    // 🔴 Dự án nằm TRONG khoá, quy theo cwd của TỪNG lượt. Đo 30/11 (10.274 lượt, 2,33 tỷ token/7 ngày): quy theo cwd đầu
    // của phiên thì 98,9 % token về «(ngoài)» — huba mở mọi phiên từ gốc workspace rồi `cd` trong đề bài; theo từng lượt
    // thì còn 4,7 %.
    type Khoa = (String, String, String, String, String, String);
    // Token theo dự án của từng phiên ⟹ «dự án của phiên» = dự án THẬT ăn nhiều token nhất (hiện ở bảng theo phiên).
    let mut theo_du_an: std::collections::BTreeMap<
        String,
        std::collections::BTreeMap<String, u64>,
    > = Default::default();
    let mut khoi: std::collections::BTreeMap<Khoa, K> = Default::default();
    let mut phien: std::collections::BTreeMap<String, (String, String, String)> =
        Default::default();
    let mut khong_ngay = 0u64;
    let (mut ts_dau, mut ts_cuoi) = (String::new(), String::new());
    for r in &scan.recs {
        let ngay = match DateTime::parse_from_rfc3339(&r.ts) {
            Ok(t) => t.with_timezone(&Local).format("%Y-%m-%d").to_string(),
            Err(_) => {
                khong_ngay += 1;
                String::new()
            }
        };
        if !r.ts.is_empty() {
            if ts_dau.is_empty() || r.ts < ts_dau {
                ts_dau = r.ts.clone();
            }
            if r.ts > ts_cuoi {
                ts_cuoi = r.ts.clone();
            }
        }
        let du_an = du_an_cua_luot(r, goc, ngan);
        let k = khoi
            .entry((
                ngay,
                r.model.clone(),
                r.session_id.clone(),
                r.cli.clone(),
                r.tai_khoan.clone(),
                du_an.clone(),
            ))
            .or_default();
        k.n += 1;
        if r.subagent {
            k.n_sub += 1;
        }
        if r.du() {
            k.n_du += 1;
            k.input += r.input.unwrap_or(0);
            k.cache_read += r.cache_read.unwrap_or(0);
            k.cache_write += r.cache_write.unwrap_or(0);
            k.output += r.output.unwrap_or(0);
            k.reasoning += r.reasoning.unwrap_or(0);
            *theo_du_an
                .entry(r.session_id.clone())
                .or_default()
                .entry(du_an)
                .or_default() += r.input.unwrap_or(0)
                + r.cache_read.unwrap_or(0)
                + r.cache_write.unwrap_or(0)
                + r.output.unwrap_or(0);
        }
        let p = phien
            .entry(r.session_id.clone())
            .or_insert_with(|| (r.cwd.clone(), r.ts.clone(), r.ts.clone()));
        if p.0.is_empty() && !r.subagent {
            p.0 = r.cwd.clone();
        }
        if !r.ts.is_empty() && (p.1.is_empty() || r.ts < p.1) {
            p.1 = r.ts.clone();
        }
        if r.ts > p.2 {
            p.2 = r.ts.clone();
        }
    }
    let so_du = scan.recs.iter().filter(|r| r.du()).count();
    json!({
        "nguon": {
            "loai": "claude-jsonl + opencode.db",
            "opencode": oc,
            "quy_thuoc_claude": qt,
            "so_tep": scan.so_tep,
            "tep_loi": scan.tep_loi,
            "dong_co_usage": scan.dong_co_usage,
            "dong_trung": scan.dong_trung,
            "xung_dot": scan.xung_dot,
            "dong_hong": scan.dong_hong,
            "dong_synthetic": scan.dong_synthetic,
            "dong_khong_id": scan.dong_khong_id,
            "so_luot": scan.recs.len(),
            "luot_nhieu_cwd": scan.recs.iter().filter(|r| !r.cwd_khac.is_empty()).count(),
            "so_luot_du": so_du,
            "khong_ngay": khong_ngay,
            "ts_dau": ts_dau,
            "ts_cuoi": ts_cuoi,
            "mui_gio": Local::now().format("%:z").to_string(),
            "tai_khoan": "Claude: theo session-env/file-history của từng tài khoản (phiên không có dấu vết hoặc có ở nhiều acc ⟹ chưa quy thuộc); opencode: theo kho của từng tài khoản",
        },
        "khoi": khoi.into_iter().map(|((ngay, model, phien, cli, tai_khoan, du_an), k)| json!({
            "ngay": ngay, "model": model, "du_an": du_an, "phien": phien, "cli": cli, "tai_khoan": tai_khoan,
            "reasoning": k.reasoning,
            "n": k.n, "n_du": k.n_du, "n_sub": k.n_sub,
            "input": k.input, "cache_read": k.cache_read,
            "cache_write": k.cache_write, "output": k.output,
        })).collect::<Vec<_>>(),
        "phien": phien.into_iter().map(|(id, (cwd, dau, cuoi))| {
            // Nhiều token nhất trong các dự án THẬT (tên không rỗng); không lượt đủ nào ở dự án thật ⟹ theo cwd đầu.
            let du_an = theo_du_an
                .get(&id)
                .and_then(|m| {
                    m.iter()
                        .filter(|(ten, _)| !ten.is_empty())
                        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
                        .map(|(ten, _)| ten.clone())
                })
                .unwrap_or_else(|| du_an_cua(&cwd, goc, ngan));
            (id, json!({"cwd": cwd, "du_an": du_an, "ts_dau": dau, "ts_cuoi": cuoi}))
        }).collect::<serde_json::Map<_, _>>(),
    })
}
