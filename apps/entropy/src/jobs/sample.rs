//! A random sample of rows without replacement (job 33), written to a new file in the order of the old one.

use crate::cli::{fail, flags};
use crate::tidy::Raw;

pub(super) fn run(args: &[String]) -> i32 {
    const U: &str = "usage: entropy sample FILE --n N --seed N --to NEW.csv";
    let (set, plain) = flags(args, &["--n", "--seed", "--to"]);
    let ([file], Some(n), Some(seed), Some(to)) = (plain.as_slice(), super::whole(&set, "--n"), super::whole(&set, "--seed"), set.get("--to")) else { fail(U) };
    let bytes = quarter_report::read_file(file.as_str(), crate::LARGEST_FILE).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let mut raw = Raw::read(&bytes).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    if let Some(t) = raw.torn() {
        println!("Not checked: {t}.");
        return 5;
    }
    let all = raw.rows.len();
    if n == 0 || n > all as u64 {
        fail(&format!("--n must be from 1 to the {all} rows of the table"));
    }
    let mut pick = super::shuffle(all, seed);
    pick.truncate(n as usize);
    pick.sort_unstable();
    raw.rows = pick.iter().map(|i| raw.rows[*i].clone()).collect();
    let note = format!("a random sample of {n} of {all} rows of {} (seed {seed})", crate::tidy_cli::base(file));
    let text = raw.write(Some((&note, true)));
    crate::lists_out::write_new(std::path::Path::new(to), text.as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    println!("Wrote {to}: {note}. The file that was read is not changed.");
    0
}
