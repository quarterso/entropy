//! Files that are cut or written oddly, and a good file that must not look changed.

use std::sync::Arc;

use entropy::lists::Work;
use entropy::lists_out::{json, sum, words};
use entropy::workbook::Book;

fn work(a: &[u8], b: &[u8]) -> Work {
    Work::new([Arc::new(Book::read("old.csv", a).unwrap()), Arc::new(Book::read("new.csv", b).unwrap())])
}

/// 12,55 cut to 12,5 is what the old list says. A number with a comma at the end of a file was trusted.
#[test]
fn a_number_with_a_comma_at_the_end_of_a_file_may_be_cut() {
    let old = "Part;Value\nR1;10,5\nR2;12,5\n";
    for new in ["Part;Value\nR1;10,5\nR2;12,5", "Part;Value\nR1;10,5\nR2;1 250"] {
        let w = work(old.as_bytes(), new.as_bytes());
        assert_ne!(sum(&w).exit_code(), 0, "{new:?}: {}", words(&w));
        assert!(words(&w).contains("may be cut"), "{}", words(&w));
    }
    // A percentage ends with its sign, so it is whole.
    let w = work(b"Part;Value\nR1;10%\nR2;12%\n", b"Part;Value\nR1;10%\nR2;12%");
    assert_eq!(sum(&w).exit_code(), 0, "{}", words(&w));
}

#[test]
fn a_file_in_utf_16_with_half_a_letter_at_its_end_is_not_whole() {
    let wide = |t: &str| [0xff, 0xfe].into_iter().chain(t.encode_utf16().flat_map(u16::to_le_bytes)).collect::<Vec<u8>>();
    let old = wide("Part,Value\nR1,10k\nR2,12k\n");
    let mut new = old.clone();
    assert_eq!(sum(&work(&old, &new)).exit_code(), 0);
    new.push(b'R');
    let w = work(&old, &new);
    assert_eq!(sum(&w).exit_code(), 5, "{}", words(&w));
}

/// One program writes "C1, C2" and another "C1,C2". The same parts in the same order are no change.
#[test]
fn designators_that_are_separated_differently_are_the_same() {
    let old = "Designator,Value\n\"C1, C2\",1u\n\"R1, R2, R3\",5k\n";
    let new = "Designator,Value\n\"C1,C2\",1u\n\"R1;R2 R3\",5k\n";
    let w = work(old.as_bytes(), new.as_bytes());
    assert_eq!(sum(&w).exit_code(), 0, "{}", words(&w));
    assert!(words(&w).contains("separated differently"), "{}", words(&w));
    // Where the designators stand beside the key, too.
    let old = "Item,Designator\n10,\"C1, C2\"\n20,\"R1, R2, R3\"\n30,R9\n";
    let new = "Item,Designator\n10,\"C1,C2\"\n20,\"R1;R2;R3\"\n30,R9\n";
    let w = work(old.as_bytes(), new.as_bytes());
    assert_eq!(sum(&w).exit_code(), 0, "{}", words(&w));
    // Words that only look like a list are not: the space is part of what stands there.
    let w = work(b"Part,Thread\nA1,M3 x8\nA2,M4 x8\n", b"Part,Thread\nA1,\"M3,x8\"\nA2,M4 x8\n");
    assert_eq!(sum(&w).exit_code(), 1, "{}", words(&w));
}

/// R1 listed twice and R2 once, then the other way round: that is not only another order.
#[test]
fn another_designator_listed_twice_is_not_called_another_order() {
    let w = work(b"Item,Designator\n10,\"R1, R1, R2\"\n20,R9\n30,R8\n", b"Item,Designator\n10,\"R1, R2, R2\"\n20,R9\n30,R8\n");
    let say = json(&w)["sheets"][0]["changed"][0]["say"].as_str().unwrap().to_string();
    assert_eq!(say, "Same designators, one listed more than once.");
}

/// Two workbooks or lists of which no row could be held against another never read as "no difference".
#[test]
fn a_comparison_of_nothing_says_so() {
    let s = entropy::lists_out::Sum { nothing: true, open_rows: [2, 2], ..Default::default() };
    assert!(s.line().starts_with("Nothing was compared."), "{}", s.line());
    assert!(!s.line().contains("No difference"));
    assert_eq!(s.exit_code(), 5);
}

/// Also when nothing was left out, and for two lists that have only their header.
#[test]
fn two_empty_lists_are_never_a_match() {
    let s = entropy::lists_out::Sum { nothing: true, ..Default::default() };
    assert!(s.line().starts_with("Nothing was compared."), "{}", s.line());
    assert_eq!(s.exit_code(), 5);
    for head in [&b"Item,Value\n"[..], b"Foo,Bar\n"] {
        let w = work(head, head);
        assert!(sum(&w).line().starts_with("Nothing was compared."), "{}", words(&w));
        assert!(!words(&w).contains("No difference"), "{}", words(&w));
        assert_eq!(sum(&w).exit_code(), 5);
    }
}
