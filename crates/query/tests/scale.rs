//! Scale work M3: a join that needs more memory than a question may take ends with a message. The tables are made here.
//! Run with `--nocapture` to read the numbers. One test only in this file: the counter is of the whole program.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

struct Counted;
static NOW: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn took(n: usize) {
    PEAK.fetch_max(NOW.fetch_add(n, Relaxed) + n, Relaxed);
}

unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            took(l.size());
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        NOW.fetch_sub(l.size(), Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, new) };
        if !q.is_null() {
            if new > l.size() {
                took(new - l.size());
            } else {
                NOW.fetch_sub(l.size() - new, Relaxed);
            }
        }
        q
    }
}

#[global_allocator]
static COUNTED: Counted = Counted;

use quarter_query::{Cells, Column, Lake};

fn table(lake: &Lake, name: &str, rows: usize) {
    let number = |name: &str, v: Vec<f64>| Column { name: name.into(), kind: "Float64".into(), cells: Cells::Numbers(v) };
    let k = (0..rows).map(|i| i as f64).collect();
    let v = (0..rows).map(|i| (i % 997) as f64).collect();
    lake.add_cells(std::path::Path::new(name), &[number("k", k), number("v", v)]).unwrap();
}

const JOIN: &str = "select count(*) n from a join b on a.k = b.k";

#[test]
fn a_join_that_is_too_large_is_said() {
    let lake = Lake::new().unwrap();
    table(&lake, "a.csv", 1_000_000);
    table(&lake, "b.csv", 1_000_000);
    let before = NOW.load(Relaxed);
    PEAK.store(before, Relaxed);
    let from = Instant::now();
    let a = lake.ask(JOIN, 1).unwrap();
    println!("query, no small budget: join of 1M by 1M rows in {} ms, peak memory {} MB", from.elapsed().as_millis(), (PEAK.load(Relaxed) - before) >> 20);
    assert_eq!(a.columns[0].cells, Cells::Numbers(vec![1_000_000.]));
    drop(lake);
    // 8 MB is less than one side of the join: it ends with a message, and gives no part of an answer.
    let small = Lake::within(8 << 20, 1 << 30).unwrap();
    table(&small, "a.csv", 1_000_000);
    table(&small, "b.csv", 1_000_000);
    let why = small.ask(JOIN, 1).unwrap_err();
    assert!(why.contains("needs more memory"), "{why}");
    // What fits is answered as before.
    assert_eq!(small.ask("select count(*) n from a where k < 10", 1).unwrap().columns[0].cells, Cells::Numbers(vec![10.]));
    // A sort that does not fit spills to disk and is answered.
    let spills = Lake::within(64 << 20, 4 << 30).unwrap();
    table(&spills, "c.csv", 3_000_000);
    let before = NOW.load(Relaxed);
    PEAK.store(before, Relaxed);
    let sorted = spills.ask("select sum(r) s from (select row_number() over (order by v, k) r from c) t", 1).unwrap();
    println!("query, 64 MB budget: sort of 3M rows, peak memory {} MB", (PEAK.load(Relaxed) - before) >> 20);
    assert_eq!(sorted.columns[0].cells, Cells::Numbers(vec![4_500_001_500_000.]));
}
