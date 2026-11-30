//! K7.1 — dữ liệu của màn «Hoạt động» trong `huba ui`: CHỈ ĐỌC ba nguồn đã có sẵn, không dựng sổ mới.
//!
//! - **Đuôi `logs/huba.log`** (JSON từng dòng). 🔴 Đo 30/11 trên bản cài: tệp 105 MB ⟹ chỉ đọc [`KHUNG_LOG`] byte cuối
//!   (1 MiB ≈ 4.097 dòng ≈ 4,3 giờ). Trong khung ấy 868/1.063 dòng warn+error là HAI câu lặp ⟹ GOM theo tên sự kiện
//!   (số lần · lần đầu · lần cuối · dòng gần nhất) thay vì trả nghìn hàng giống nhau. Dòng mang `via` (ai/đường nào đổi
//!   cấu hình, mở tài khoản khoá) giữ TỪNG dòng.
//! - **`tin_den`** — tin chủ máy gửi qua Telegram và bước xử lý của nó.
//! - **`runs`** — chỉ lượt HỎNG + tổng (đo 30/11: 18.675 lượt toàn `cycle`, 124 hỏng) · **`cmd_log`** — tên route gần đây.
//!
//! Ba luật của module:
//! 1. «Không đọc được» là trạng thái RIÊNG (`doc_duoc: false` + `ly_do`), không bao giờ thành con số 0.
//! 2. Mỗi nguồn tự khai — một nguồn hỏng không làm trắng nguồn khác.
//! 3. Đường đọc mở cơ sở dữ liệu ở chế độ CHỈ ĐỌC và không tạo tệp: `hubad` là người ghi duy nhất.

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use serde_json::{json, Map, Value};

/// Khung đọc đuôi nhật ký.
pub const KHUNG_LOG: u64 = 1 << 20;
/// Số dòng mang `via` giữ lại (mới nhất).
pub const TOI_DA_SU_KIEN: usize = 200;
/// Số tin đến đưa ra màn (mới nhất).
pub const TOI_DA_TIN: i64 = 200;
/// Số lượt chạy HỎNG đưa ra màn (mới nhất).
pub const TOI_DA_RUN_HONG: i64 = 100;
/// Số lượt gõ lệnh đưa ra màn (mới nhất).
pub const TOI_DA_LENH: i64 = 200;

/// Đuôi của một tệp nhật ký.
pub struct Duoi {
    pub bytes: Vec<u8>,
    /// Cỡ tệp lúc đọc.
    pub co_tep: u64,
    /// Khung bắt đầu GIỮA một dòng ⟹ mảnh đầu không phải dòng trọn.
    pub cat_dau: bool,
}

/// Đọc tối đa `khung` byte cuối của `path`.
///
/// Khung có cắt giữa dòng hay không được ĐO, không đoán: đọc lùi một byte ngay trước khung — nó là xuống dòng thì dòng đầu
/// khung là dòng trọn. Đoán «tệp lớn hơn khung ⟹ luôn bỏ dòng đầu» sẽ vứt oan một dòng mỗi khi khung rơi đúng đầu dòng.
pub fn doc_duoi(path: &Path, khung: u64) -> std::io::Result<Duoi> {
    let mut f = std::fs::File::open(path)?;
    let co_tep = f.metadata()?.len();
    let dau = co_tep.saturating_sub(khung);
    let mut cat_dau = false;
    if dau > 0 {
        f.seek(SeekFrom::Start(dau - 1))?;
        let mut b = [0u8; 1];
        f.read_exact(&mut b)?;
        cat_dau = b[0] != b'\n';
    }
    let mut bytes = Vec::new();
    // `take`: tệp đang được ghi thêm giữa lúc đo cỡ và lúc đọc ⟹ vẫn không vượt khung.
    f.take(khung).read_to_end(&mut bytes)?;
    Ok(Duoi {
        bytes,
        co_tep,
        cat_dau,
    })
}

struct Nhom {
    so_lan: u64,
    dau: String,
    cuoi: String,
    mau: Map<String, Value>,
}

/// Tóm tắt một đuôi nhật ký. Thuần.
///
/// Dòng đúng dạng = đối tượng JSON có `ts` · `level` · `msg` là chuỗi (đúng thứ `logging` ghi). Thứ khác (chữ panic trên
/// stderr, JSON cụt) ⟹ `hong`. Mảnh đầu bị khung cắt (`bo_dau`) và mảnh cuối chưa có xuống dòng — `hubad` đang ghi dở
/// (`bo_cuoi`) — đếm RIÊNG: chúng không hỏng, chỉ là chưa trọn.
///
/// Mỗi dòng đi qua [`crate::logging::redact`] trước khi đọc: nhật ký đã được che lúc GHI, nhưng tệp ấy cũng hứng stderr
/// của tiến trình, và màn này là một cửa RA mới của nó (luật 4).
pub fn tom_tat_log(d: &Duoi) -> Value {
    let text = String::from_utf8_lossy(&d.bytes);
    let mut manh: Vec<&str> = text.split('\n').collect();
    let mut bo_cuoi = 0u64;
    if let Some(cuoi) = manh.pop() {
        if !cuoi.trim().is_empty() {
            bo_cuoi = 1;
        }
    }
    let mut bo_dau = 0u64;
    if d.cat_dau && !manh.is_empty() {
        manh.remove(0);
        bo_dau = 1;
    }

    let (mut dong, mut hong) = (0u64, 0u64);
    let mut muc: BTreeMap<String, u64> = BTreeMap::new();
    let mut nhom: BTreeMap<(String, String), Nhom> = BTreeMap::new();
    let mut su_kien: Vec<Value> = Vec::new();
    let mut so_su_kien = 0u64;
    let (mut tu, mut den): (Option<String>, Option<String>) = (None, None);

    for l in manh {
        let l = l.trim();
        if l.is_empty() {
            continue;
        }
        let Ok(Value::Object(o)) = serde_json::from_str::<Value>(&crate::logging::redact(l)) else {
            hong += 1;
            continue;
        };
        let (Some(ts), Some(level), Some(msg)) = (
            o.get("ts").and_then(Value::as_str).map(str::to_string),
            o.get("level").and_then(Value::as_str).map(str::to_string),
            o.get("msg").and_then(Value::as_str).map(str::to_string),
        ) else {
            hong += 1;
            continue;
        };
        dong += 1;
        *muc.entry(level.clone()).or_insert(0) += 1;
        if tu.is_none() {
            tu = Some(ts.clone());
        }
        den = Some(ts.clone());
        if o.contains_key("via") {
            so_su_kien += 1;
            su_kien.push(Value::Object(o.clone()));
            if su_kien.len() > TOI_DA_SU_KIEN {
                su_kien.remove(0);
            }
        }
        if level == "warn" || level == "error" {
            let mut mau = o;
            for k in ["ts", "level", "msg"] {
                mau.remove(k);
            }
            let n = nhom.entry((level, msg)).or_insert_with(|| Nhom {
                so_lan: 0,
                dau: ts.clone(),
                cuoi: ts.clone(),
                mau: Map::new(),
            });
            n.so_lan += 1;
            n.cuoi = ts;
            n.mau = mau;
        }
    }

    let mut ds: Vec<Value> = nhom
        .into_iter()
        .map(|((level, msg), n)| {
            json!({ "level": level, "msg": msg, "so_lan": n.so_lan, "dau": n.dau, "cuoi": n.cuoi, "mau": n.mau })
        })
        .collect();
    // Mới nhất trước; cùng mốc thì theo tên cho ổn định.
    ds.sort_by(|a, b| {
        let k = |v: &Value| {
            (
                v["cuoi"].as_str().unwrap_or("").to_string(),
                v["msg"].as_str().unwrap_or("").to_string(),
            )
        };
        k(b).0.cmp(&k(a).0).then_with(|| k(a).1.cmp(&k(b).1))
    });
    su_kien.reverse();

    json!({
        "dong": dong,
        "hong": hong,
        "bo_dau": bo_dau,
        "bo_cuoi": bo_cuoi,
        "tu": tu,
        "den": den,
        "muc": muc,
        "nhom": ds,
        "su_kien": su_kien,
        "so_su_kien": so_su_kien,
    })
}

fn khong_doc_duoc(ly_do: String) -> Value {
    json!({ "doc_duoc": false, "ly_do": ly_do })
}

/// Khối nhật ký của màn: đọc được ⟹ tóm tắt + `doc_duoc: true`; không ⟹ `doc_duoc: false` + lý do, KHÔNG có con số nào.
pub fn khoi_log(path: &Path, khung: u64) -> Value {
    match doc_duoi(path, khung) {
        Ok(d) => {
            let mut v = tom_tat_log(&d);
            if let Some(o) = v.as_object_mut() {
                o.insert("doc_duoc".into(), json!(true));
                o.insert("tep".into(), json!(path.display().to_string()));
                o.insert("co_tep".into(), json!(d.co_tep));
                o.insert("khung_bytes".into(), json!(d.bytes.len()));
            }
            v
        }
        Err(e) => {
            crate::logging::warn(
                "ui_activity_log_unreadable",
                json!({ "path": path.display().to_string(), "err": e.to_string() }),
            );
            khong_doc_duoc(format!("không đọc được nhật ký {}: {e}", path.display()))
        }
    }
}

fn khoi_tin_den(c: &rusqlite::Connection) -> rusqlite::Result<Value> {
    let tong: i64 = c.query_row("SELECT count(*) FROM tin_den", [], |r| r.get(0))?;
    let mut theo_buoc: BTreeMap<String, i64> = BTreeMap::new();
    let mut st = c.prepare("SELECT buoc, count(*) FROM tin_den GROUP BY buoc")?;
    for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (b, n) = row?;
        theo_buoc.insert(b, n);
    }
    let mut st = c.prepare(
        "SELECT update_id, nhan_luc, gui_luc, loai, chu, buoc, doi_luc FROM tin_den \
         ORDER BY update_id DESC LIMIT ?1",
    )?;
    let hang = st
        .query_map([TOI_DA_TIN], |r| {
            Ok(json!({
                "update_id": r.get::<_, i64>(0)?,
                "nhan_luc": r.get::<_, String>(1)?,
                "gui_luc": r.get::<_, Option<i64>>(2)?,
                "loai": r.get::<_, String>(3)?,
                // Chữ của CHỦ MÁY, hiện cho chính chủ máy (luật 5: không giấu). Chỉ che thứ có hình dạng khoá (luật 4).
                "chu": crate::logging::redact(&r.get::<_, String>(4)?),
                "buoc": r.get::<_, String>(5)?,
                "doi_luc": r.get::<_, String>(6)?,
            }))
        })?
        .collect::<rusqlite::Result<Vec<Value>>>()?;
    Ok(json!({ "doc_duoc": true, "tong": tong, "theo_buoc": theo_buoc, "hang": hang }))
}

fn khoi_runs(c: &rusqlite::Connection) -> rusqlite::Result<Value> {
    // `ok` NULL = lượt chưa khép (đang chạy, hoặc tiến trình chết giữa chừng) — đếm riêng, không gộp vào đạt hay hỏng.
    let (tong, hong, do_): (i64, i64, i64) = c.query_row(
        "SELECT count(*), coalesce(sum(ok = 0), 0), coalesce(sum(ok IS NULL), 0) FROM runs",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let mut st = c.prepare(
        "SELECT id, adapter, phase, started_at, finished_at, err, skipped FROM runs \
         WHERE ok = 0 ORDER BY id DESC LIMIT ?1",
    )?;
    let hang = st
        .query_map([TOI_DA_RUN_HONG], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "adapter": r.get::<_, String>(1)?,
                "phase": r.get::<_, String>(2)?,
                "started_at": r.get::<_, String>(3)?,
                "finished_at": r.get::<_, Option<String>>(4)?,
                "err": r.get::<_, Option<String>>(5)?.map(|e| crate::logging::redact(&e)),
                "skipped": r.get::<_, Option<String>>(6)?,
            }))
        })?
        .collect::<rusqlite::Result<Vec<Value>>>()?;
    Ok(json!({ "doc_duoc": true, "tong": tong, "hong": hong, "do": do_, "hang": hang }))
}

fn khoi_lenh(c: &rusqlite::Connection) -> rusqlite::Result<Value> {
    let mut st = c.prepare("SELECT ts, name FROM cmd_log ORDER BY id DESC LIMIT ?1")?;
    let hang = st
        .query_map([TOI_DA_LENH], |r| {
            Ok(json!({ "ts": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)? }))
        })?
        .collect::<rusqlite::Result<Vec<Value>>>()?;
    Ok(json!({ "doc_duoc": true, "hang": hang }))
}

/// Mở cơ sở dữ liệu của huba CHỈ ĐỌC cho các màn của `huba ui` (Hoạt động · Kết nối). `Err` = lý do nói được với người xem.
///
/// Kiểm tệp có thật trước: `Connection::open` trần sẽ TẠO một tệp rỗng ở đường dẫn sai, và lượt sau đọc tệp rỗng ấy thành
/// «thiếu bảng» thay cho «chưa có cơ sở dữ liệu».
pub fn mo_chi_doc(db: &Path) -> Result<rusqlite::Connection, String> {
    if !db.is_file() {
        crate::logging::warn(
            "ui_activity_db_missing",
            json!({ "path": db.display().to_string() }),
        );
        return Err(format!(
            "chưa có cơ sở dữ liệu {} — hubd chưa từng chạy với cấu hình này",
            db.display()
        ));
    }
    let c = rusqlite::Connection::open_with_flags(
        db,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| {
        crate::logging::warn(
            "ui_activity_db_unreadable",
            json!({ "path": db.display().to_string(), "err": e.to_string() }),
        );
        format!("không mở được cơ sở dữ liệu {}: {e}", db.display())
    })?;
    if let Err(e) = c.busy_timeout(std::time::Duration::from_secs(2)) {
        crate::logging::warn(
            "ui_activity_db_busy_timeout_failed",
            json!({ "err": e.to_string() }),
        );
    }
    Ok(c)
}

/// Ba khối đọc từ cơ sở dữ liệu của huba: `tin_den` · `runs` · `lenh`. Mỗi khối tự khai đọc được hay không.
pub fn khoi_db(db: &Path) -> Value {
    let c = match mo_chi_doc(db) {
        Ok(c) => c,
        Err(ly_do) => {
            return json!({
                "tin_den": khong_doc_duoc(ly_do.clone()),
                "runs": khong_doc_duoc(ly_do.clone()),
                "lenh": khong_doc_duoc(ly_do),
            })
        }
    };
    let khoi = |ten: &str, r: rusqlite::Result<Value>| {
        r.unwrap_or_else(|e| {
            crate::logging::warn(
                "ui_activity_table_unreadable",
                json!({ "table": ten, "err": e.to_string() }),
            );
            khong_doc_duoc(format!("không đọc được bảng {ten}: {e}"))
        })
    };
    json!({
        "tin_den": khoi("tin_den", khoi_tin_den(&c)),
        "runs": khoi("runs", khoi_runs(&c)),
        "lenh": khoi("cmd_log", khoi_lenh(&c)),
    })
}

/// Toàn bộ dữ liệu màn «Hoạt động»: `log` + `tin_den` + `runs` + `lenh`.
pub fn activity_json(cfg: &crate::config::Config) -> Value {
    let mut v = khoi_db(&cfg.db);
    if let Some(o) = v.as_object_mut() {
        o.insert("log".into(), khoi_log(&cfg.log_file, KHUNG_LOG));
    }
    v
}
