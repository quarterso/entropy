//! Files that are no table say what they are.

use entropy::lists::read_any;
use entropy::sheet::Sheet;

#[test]
fn a_pdf_is_never_read_as_a_table() {
    let pdf = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\nxref\n0 3\n0000000000 65535 f \n0000000009 00000 n \n0000000052 00000 n \ntrailer\n";
    for said in [read_any("sheet.pdf", pdf).err(), Sheet::read(pdf).err()] {
        assert!(said.as_ref().is_some_and(|e| e.contains("it is a PDF, not a table")), "{said:?}");
    }
}

#[test]
fn an_empty_file_is_said_to_be_empty() {
    for bytes in [&b""[..], b"\r\n \n", b"\xef\xbb\xbf"] {
        for said in [read_any("e.csv", bytes).err(), Sheet::read(bytes).err()] {
            assert_eq!(said.as_deref(), Some("the file is empty"), "{bytes:?}");
        }
    }
}

#[test]
fn an_old_excel_file_is_told_what_to_do() {
    // The first bytes of an .xls of before 2007, as instruments and older programs still write them.
    let xls = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1\x00\x00\x00\x00\x00\x00\x00\x00";
    for said in [read_any("old.xls", xls).err(), Sheet::read(xls).err()] {
        assert!(said.as_ref().is_some_and(|e| e.contains("save it as .xlsx")), "{said:?}");
    }
}
