//! `entropy lists` on a parts list with a section title in the middle: a row whose only filled cell is the first. It is a line of
//! the list like another, compared with the same line of the other file, and no longer Not checked. A row that lost cells stays
//! Not checked.
#![cfg(feature = "sql")]

mod close_common;
use close_common::*;

const HEAD: &str = "Part number,Qty,Description\n";

fn lists(name: &str, old: &str, new: &str) -> (i32, String) {
    let d = folder(name);
    let (a, b) = (put(&d, "a.csv", &format!("{HEAD}{old}")), put(&d, "b.csv", &format!("{HEAD}{new}")));
    let (code, o, e) = entropy(&d, &["lists", &a, &b]);
    (code, format!("{o}{e}"))
}

#[test]
fn a_title_between_the_parts_is_a_line_and_one_change_beside_it_is_found() {
    // The title is one cell, with no commas after it, as many programs write it.
    let (code, o) = lists("title-same", "A1,2,Screw\nFasteners\nB2,3,Nut\nC3,5,Bolt\n", "A1,2,Screw\nFasteners\nB2,4,Nut\nC3,5,Bolt\n");
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("1 cell changed in 1 row.") && o.contains("B2, Qty: \"3\" changed to \"4\"."), "{o}");
    assert!(!o.contains("not checked") && !o.contains("fewer cells"), "{o}");
    // Nothing changed: the two lists are the same, and it is said so with exit 0.
    let (code, o) = lists("title-none", "A1,2,Screw\nFasteners\nB2,3,Nut\nC3,5,Bolt\n", "A1,2,Screw\nFasteners\nB2,3,Nut\nC3,5,Bolt\n");
    assert_eq!(code, 0, "{o}");
    assert!(!o.contains("not checked"), "{o}");
    // The title itself changed: that is a removed line and an added one.
    let (code, o) = lists("title-changed", "A1,2,Screw\nFasteners\nB2,3,Nut\n", "A1,2,Screw\nHardware\nB2,3,Nut\n");
    assert_eq!(code, 1, "{o}");
    assert!(o.contains("[added]       Hardware") && o.contains("[removed]     Fasteners") && !o.contains("not checked"), "{o}");
}

#[test]
fn a_row_that_lost_cells_is_still_not_checked() {
    // B2 has the part number and the quantity, and the description is gone: two cells filled, three in the rest.
    let (_, o) = lists("lost", "A1,2,Screw\nB2,3,Nut\nC3,5,Bolt\n", "A1,2,Screw\nB2,3\nC3,5,Bolt\n");
    assert!(o.contains("not checked") && o.contains("fewer cells than the rest (3)") && o.contains("The first is row 3"), "{o}");
    // A row with only its second cell filled is no title either.
    let (_, o) = lists("second", "A1,2,Screw\nB2,3,Nut\nC3,5,Bolt\n", "A1,2,Screw\n,3\nC3,5,Bolt\n");
    assert!(o.contains("fewer cells than the rest (3)"), "{o}");
}
