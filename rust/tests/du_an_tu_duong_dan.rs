//! Tên dự án phải theo THƯ MỤC PHIÊN THẬT SỰ LÀM VIỆC, không theo vài lần chạm.
//!
//! 🔴 Hà 13/12: *"áp tên cho đúng dự án đi"* — phiên `Kiểm tra sbtc…` làm cả ngày
//! trong `sbtc` mà danh sách ghi `[projects]`. Bài kiểm này khoá CẢ HAI chiều,
//! vì chiều ngược lại đã trả giá 16/11: phiên mở ở gốc đọc 2 tệp của `zkey`
//! KHÔNG được đổi tên thành `[zkey]`.

use std::fs;
use std::path::PathBuf;

use huba::sessions::du_an_tu_duong_dan;

fn dung_goc(ten: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("huba-ten-{}-{ten}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    // Tệp ở GỐC — không bao giờ là dự án.
    fs::write(d.join("CLAUDE.md"), "# gốc\n").unwrap();
    for p in ["sbtc", "dwork", "aihub"] {
        let p = d.join(p);
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join("CLAUDE.md"), format!("# {p:?}\n")).unwrap();
    }
    // Thư mục con KHÔNG phải dự án (không mốc nào).
    fs::create_dir_all(d.join("scratch")).unwrap();
    d
}

#[test]
fn phien_lam_ca_ngay_trong_mot_du_an_thi_lay_ten_du_an_do() {
    let g = dung_goc("ca-ngay");
    let root = g.to_string_lossy().to_string();
    let mut t = String::new();
    for i in 0..38 {
        t.push_str(&format!("cd {root}/sbtc && node x.js {i}\n"));
    }
    for _ in 0..3 {
        t.push_str(&format!("đọc {root}/CLAUDE.md\n"));
    }
    assert_eq!(du_an_tu_duong_dan(&t, &root), Some("sbtc".to_string()));
}

/// Ca 16/11 — 2 lần chạm KHÔNG phải một dự án được giao. Đây là vế giữ cho bản
/// vá này không mở lại đúng lỗi cũ.
#[test]
fn vai_lan_cham_khong_duoc_dat_ten() {
    let g = dung_goc("vai-lan");
    let root = g.to_string_lossy().to_string();
    let t = format!("xem {root}/aihub/MEMORY.md\nrồi {root}/aihub/src/a.ts\n");
    assert_eq!(du_an_tu_duong_dan(&t, &root), None);
}

#[test]
fn nguong_75_phan_tram_va_hon_han_muc_nhi() {
    let g = dung_goc("nguong");
    let root = g.to_string_lossy().to_string();
    let dung = |a: usize, b: usize| {
        let mut t = String::new();
        for _ in 0..a {
            t.push_str(&format!("{root}/sbtc/a\n"));
        }
        for _ in 0..b {
            t.push_str(&format!("{root}/dwork/b\n"));
        }
        t
    };
    assert_eq!(
        du_an_tu_duong_dan(&dung(6, 2), &root),
        Some("sbtc".to_string()),
        "6/8 = 75% đúng ngưỡng, dẫn đầu rõ"
    );
    assert_eq!(
        du_an_tu_duong_dan(&dung(6, 3), &root),
        None,
        "6/9 = 67% — chưa đủ áp đảo"
    );
    assert_eq!(
        du_an_tu_duong_dan(&dung(6, 6), &root),
        None,
        "hoà — không chọn bừa"
    );
}

#[test]
fn tep_o_goc_va_thu_muc_khong_phai_du_an_deu_bi_loai() {
    let g = dung_goc("loai");
    let root = g.to_string_lossy().to_string();
    let mut t = String::new();
    for _ in 0..10 {
        t.push_str(&format!("{root}/CLAUDE.md\n"));
        t.push_str(&format!("{root}/scratch/x\n"));
    }
    assert_eq!(du_an_tu_duong_dan(&t, &root), None);
}

/// Ngăn kéo `AI/` không phải dự án nhưng dự án nằm TRONG nó (`AI/tfl5`) thì
/// có: ca 20/12 `ses_d6efe175` (`tfl5/mobile`) bị gán `[huba]` vì mọi đường dẫn
/// `…/AI/tfl5/…` bị bỏ qua còn output grep `…/huba/…` thì được đếm.
#[test]
fn du_an_trong_ngan_keo_ai_van_dem_duoc() {
    let g = dung_goc("ngan-keo");
    let tfl5 = g.join("AI/tfl5");
    fs::create_dir_all(&tfl5).unwrap();
    fs::write(tfl5.join("CLAUDE.md"), "# tfl5\n").unwrap();
    let root = g.to_string_lossy().to_string();
    let mut t = String::new();
    for i in 0..10 {
        t.push_str(&format!("cd {root}/AI/tfl5 && node x.js {i}\n"));
    }
    for i in 0..2 {
        t.push_str(&format!("{root}/huba/rust/src/f{i}.rs\n"));
    }
    assert_eq!(
        du_an_tu_duong_dan(&t, &root),
        Some("AI/tfl5".to_string()),
        "10/12 = 83% vào AI/tfl5; 2 lần nhắc huba không được đổi tên"
    );
}

/// Dây nối: hàm đúng mà `opencode_live_session` không gọi thì danh sách vẫn
/// `[projects]`. Khoá bằng mã nguồn, đúng nếp `cycle_wiring.rs`.
#[test]
fn opencode_live_session_dung_du_an_tu_duong_dan() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/sessions.rs"))
        .expect("đọc được src/sessions.rs");
    let start = src
        .find("fn opencode_live_session(")
        .expect("không còn opencode_live_session");
    let rest = &src[start..];
    let end = rest[1..]
        .find("\npub fn ")
        .or_else(|| rest[1..].find("\nfn "))
        .map(|i| i + 1)
        .unwrap_or(rest.len());
    assert!(
        rest[..end].contains("du_an_tu_duong_dan("),
        "opencode_live_session không dùng du_an_tu_duong_dan ⟹ phiên làm trong sbtc vẫn mang [projects]"
    );
}
