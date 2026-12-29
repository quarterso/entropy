//! Scale work M3: a workbook over the limit is refused by its size, before any of it is read. The file is sparse.

#[test]
fn a_workbook_over_the_limit_is_refused_with_both_numbers() {
    let f = std::env::temp_dir().join(format!("entropy-limit-{}.xlsx", std::process::id()));
    std::fs::File::create(&f).unwrap().set_len(entropy::LARGEST_FILE + 1).unwrap();
    let why = entropy::workbook::Book::open(&f).map(|_| ()).unwrap_err();
    std::fs::remove_file(&f).ok();
    assert!(why.contains("it is 2049 MB") && why.contains("limit of 2048 MB"), "{why}");
}
