//! `/set` đặt được trường CÓ trong `Config` mà CHƯA nằm trong tệp cấu hình — `pipeline::set_config_field`.
//!
//! Đo 03/12: thêm `orphan_auto_close_min` (Quang «tự đóng sau N phút», đổi được bằng `/set`) thì bản cũ trả
//! «không có trường … trong cấu hình» — tệp của máy viết TRƯỚC khi trường ấy ra đời, serde chỉ điền mặc
//! định lúc nạp. Nay lấy KIỂU từ giá trị mặc định; gõ sai tên vẫn bị từ chối.

mod common;

use huba::config;
use huba::pipeline::set_config_field;

fn cfg_thieu_truong(dir: &std::path::Path) -> config::Config {
    let mut c = common::cfg_for_tests();
    c.config_file = dir.join("huba.config.json");
    c.hub_home = dir.to_path_buf();
    config::save(&c).unwrap();
    // Tệp như của một máy viết trước 03/12: không có trường mới.
    let mut v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&c.config_file).unwrap()).unwrap();
    v.as_object_mut().unwrap().remove("orphan_auto_close_min");
    std::fs::write(&c.config_file, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    c
}

#[test]
fn dat_duoc_truong_moi_chua_co_trong_tep() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = cfg_thieu_truong(dir.path());
    let tho = std::fs::read_to_string(&cfg.config_file).unwrap();
    assert!(
        !tho.contains("orphan_auto_close_min"),
        "fixture hỏng: tệp còn trường ⟹ bài này không đo gì"
    );
    let ket = set_config_field(&cfg, "orphan_auto_close_min", "5").expect("/set trường mới");
    assert!(ket.contains("orphan_auto_close_min"), "{ket}");
    let nap = config::load(Some(&cfg.config_file)).unwrap();
    assert_eq!(nap.orphan_auto_close_min, 5);
}

#[test]
fn go_sai_ten_van_bi_tu_choi() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = cfg_thieu_truong(dir.path());
    assert!(set_config_field(&cfg, "orphan_auto_close_minn", "5").is_err());
    // Kiểu lấy từ mặc định: chữ không phải số thì bị từ chối, không ghi thành chuỗi.
    assert!(set_config_field(&cfg, "orphan_auto_close_min", "ba muoi").is_err());
}
