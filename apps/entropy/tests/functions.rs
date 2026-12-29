//! Every function that Entropy offers is there, and does what is said of it.
#![cfg(feature = "sql")]

use entropy::offers::FUNCTIONS;
use quarter_query::{Cells, Lake};

#[test]
fn every_function_that_is_offered_works() {
    let d = std::env::temp_dir().join(format!("entropy-functions-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("t.csv");
    std::fs::write(&f, "x,y,w,at\n1,2,a b,2026-12-13T10:20:30\n4,8,c d,2026-12-13T11:40:00\n9,18.5,e f,2026-12-13T12:00:00\n").unwrap();
    let l = Lake::new().unwrap();
    l.open(f.to_str().unwrap()).unwrap();
    // One use of each, and what it gives in the first row.
    let uses = [
        ("count", "count(*)", "3"), ("sum", "sum(x)", "14"), ("avg", "avg(y)", "9.5"), ("min", "min(x)", "1"), ("max", "max(y)", "18.5"), ("median", "median(x)", "4"), ("stddev", "round(stddev(x), 3)", "4.041"),
        ("corr", "round(corr(x, y), 3)", "1"), ("approx_percentile_cont", "approx_percentile_cont(x, 0.95) > 4", "1"), ("round", "round(max(y), 0)", "19"), ("abs", "abs(min(x) - 3)", "2"), ("sqrt", "sqrt(max(x))", "3"),
        ("floor", "floor(max(y))", "18"), ("ceil", "ceil(max(y))", "19"), ("ln", "ln(min(x))", "0"), ("log10", "log10(100.0)", "2"), ("power", "power(max(x), 2)", "81"), ("coalesce", "coalesce(null, max(x))", "9"),
        ("nullif", "nullif(max(x), 1)", "9"), ("try_cast", "try_cast('no' as double) is null", "1"), ("date_trunc", "cast(date_trunc('hour', min(to_timestamp(at))) as varchar)", "2026-12-13T10:00:00"),
        ("date_part", "date_part('hour', min(to_timestamp(at)))", "10"), ("to_timestamp", "cast(min(to_timestamp(at)) as varchar)", "2026-12-13T10:20:30"), ("lower", "lower('AB')", "ab"), ("upper", "upper(min(w))", "A B"), ("trim", "trim('  a ')", "a"),
        ("length", "length(min(w))", "3"), ("substr", "substr('abcd', 2, 2)", "bc"), ("replace", "replace('abc', 'b', 'x')", "axc"), ("split_part", "split_part(min(w), ' ', 2)", "b"), ("regexp_replace", "regexp_replace('a12', '[0-9]+', 'x')", "ax"), ("concat", "concat('a', 'b')", "ab"),
    ];
    let first = |q: &str| {
        let a = l.ask(q, 1).unwrap_or_else(|e| panic!("{q}: {e}"));
        match &a.columns[0].cells { Cells::Numbers(v) => v[0].to_string(), Cells::Words(v) => v[0].clone() }
    };
    for (_, call, want) in uses {
        assert_eq!(first(&format!("select {call} from t")), want, "{call}");
    }
    let windows = [("row_number", "row_number() over (order by x)", "1"), ("lag", "lag(x) over (order by x desc)", "NaN"), ("lead", "lead(x) over (order by x)", "4"), ("first_value", "first_value(x) over (order by x)", "1")];
    for (_, call, want) in windows {
        assert_eq!(first(&format!("select {call} as v from t order by x{} limit 1", if call.contains("desc") { " desc" } else { "" })), want, "{call}");
    }
    assert_eq!(first("select count(*) from generate_series(1, 5)"), "5");
    let tried: Vec<&str> = uses.iter().chain(&windows).map(|u| u.0).chain(["generate_series"]).collect();
    for (f, _) in FUNCTIONS {
        assert!(tried.contains(f), "{f} is offered and was never tried");
    }
    std::fs::remove_dir_all(d).unwrap();
}
