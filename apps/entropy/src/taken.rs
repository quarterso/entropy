//! The words of the command line that say what a subgroup is, for `capability`, `control` and `study`. The three commands read
//! them in one place, so they answer for the same numbers. `mean`, `normality` and `hist` take their one column here too, with the
//! reason for the rows that are left out.

use std::collections::HashMap;

use crate::cli::{column_at, fail};
use crate::sheet::Sheet;
use crate::subgroups::{By, Taken};

const WAYS: [&str; 3] = ["--by", "--size", "--across"];

/// Every word that is read here: the subgroups, the way that the spread within them is worked out, and the reason for leaving out
/// the rows that have no value.
pub(crate) const FLAGS: [&str; 5] = ["--by", "--size", "--across", "--within", "--leave-out"];

/// Takes the values and their subgroups, or ends the command with the reason. `column` is the column that was named, which
/// there is none of with `--across`.
pub(crate) fn take(s: &Sheet, file: &str, column: Option<&str>, set: &HashMap<&str, &str>) -> Taken {
    if WAYS.iter().filter(|f| set.contains_key(**f)).count() > 1 {
        fail("use one of --by, --size and --across: each of them says what a subgroup is");
    }
    let (at, by) = match (column, set.get("--across")) {
        (Some(_), Some(_)) => fail("with --across the columns are named there, so name no other column"),
        (None, None) => fail("name a column, or several across a row with --across A,B,C"),
        (None, Some(list)) => (0, By::Row(list.split(',').map(|n| column_at(s, file, n.trim())).collect())),
        (Some(column), None) => {
            let by = match (set.get("--by"), set.get("--size")) {
                (Some(b), _) => By::Column(column_at(s, file, b)),
                (None, Some(n)) => By::Size(n.parse().unwrap_or_else(|_| fail("--size needs a whole number, such as 5"))),
                (None, None) => By::Single,
            };
            (column_at(s, file, column), by)
        }
    };
    if by == By::Single && s.columns[at].numbers().is_none() {
        fail(&format!("{} holds no numbers", s.columns[at].name));
    }
    let mut t = crate::subgroups::take(s, at, &by).unwrap_or_else(|e| fail(&e));
    if let Some(how) = set.get("--within") {
        if t.split.is_none() {
            fail("--within needs subgroups: name them with --by, --size or --across. The spread of single readings comes from the moving range");
        }
        t.within = crate::capability::Within::named(how).unwrap_or_else(|e| fail(&e));
    }
    if let Some(why) = set.get("--leave-out") {
        t.leave_out(why).unwrap_or_else(|e| fail(&format!("--leave-out: {e}")));
    }
    t
}

/// The words of `capability` and `study` for points beyond 3 sigma that stay: which ones, what was checked, and who looked. The control
/// chart and held limits have none.
pub(crate) const STAY: [&str; 2] = ["--points-stay", "--because"];

/// Takes those words, or ends the command with what is missing.
pub(crate) fn sign(t: &mut Taken, set: &HashMap<&str, &str>) {
    let word = |k: &str| set.get(k).copied().unwrap_or_default();
    let Some(points) = set.get("--points-stay") else {
        if set.contains_key("--because") {
            fail("--because goes with --points-stay, which names the rows or subgroups beyond 3 sigma that stay");
        }
        return;
    };
    let points = points.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
    t.signed = Some(crate::points_stay::Signed::new(points, word("--because"), word("--who"), quarter_report::today()).unwrap_or_else(|e| fail(&e)));
}
