//! Audit finding A18: lines with the wrong number of cells were dropped and every check still passed.

use std::path::PathBuf;

use entropy::rules;

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Place {
        let p = std::env::temp_dir().join(format!("entropy-audit-a-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join(rules::FILE), "[[table]]\nfiles = \"*.csv\"\n[table.column.amps]\nmost = 40\n").unwrap();
        Place(p)
    }
    fn run(&self, csv: &str) -> (String, bool) {
        let f = self.0.join("run.csv");
        std::fs::write(&f, csv).unwrap();
        let (_, all) = rules::file(&f, rules::read).unwrap();
        (format!("{} / {}", rules::sum(&all), rules::told(&all)), all.iter().all(|x| x.holds))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const GOOD: &str = "time,amps,note\n1,10,ok\n2,11,ok\n3,12,ok\n";

#[test]
fn a18_a_line_with_a_cell_too_many_or_too_few_fails_the_checks() {
    let p = Place::new("a18");
    assert!(p.run(GOOD).1);
    // An unquoted comma in the note: the 99 is in the file, and was not looked at.
    let (said, held) = p.run(&format!("{GOOD}7,99,over limit, tripped\n"));
    assert!(!held && said.contains("line 5") && said.contains("not read"), "{said}");
    // One cell missing.
    let (said, held) = p.run(&format!("{GOOD}7,99\n"));
    assert!(!held && said.contains("line 5"), "{said}");
}

/// A line that ends in the separator, and empty lines, are not a fault.
#[test]
fn a18_a_clean_file_still_passes() {
    let p = Place::new("a18-clean");
    let (said, held) = p.run("time,amps,note\n1,10,ok\n\n2,11,ok\n");
    assert!(held, "{said}");
}

/// The window does `rules::find` and then `rules::check` on a sheet it read itself, not `rules::file`.
#[test]
fn a18_the_window_path_fails_too() {
    let p = Place::new("a18-window");
    let f = p.0.join("run.csv");
    std::fs::write(&f, format!("{GOOD}7,99,over limit, tripped\n8,12,\"two\nlines\"\n")).unwrap();
    let (_, t) = rules::find(&f).unwrap().unwrap();
    let s = rules::read(&f).unwrap();
    let all = rules::check(&t, &s);
    assert!(all.iter().any(|x| !x.holds && x.detail.contains("line 5")), "{}", rules::sum(&all));
    assert!(rules::sum(&all).contains("not checked"), "{}", rules::sum(&all));
}

/// Lines that were not read were not checked, and the answer says that word: not "failed", and never a pass.
#[test]
fn a18_lines_that_were_not_read_make_the_answer_not_checked() {
    let p = Place::new("a18-word");
    let f = p.0.join("run.csv");
    std::fs::write(&f, format!("{GOOD}7,99,over limit, tripped\n")).unwrap();
    let (_, all) = rules::file(&f, rules::read).unwrap();
    let skipped = all.iter().find(|x| x.rule == "every line of the file was read").expect("the finding is there");
    assert!(skipped.not_checked && !skipped.holds, "{skipped:?}");
    let said = rules::sum(&all);
    assert!(said.contains("not checked") && !said.contains("failed"), "{said}");
}
