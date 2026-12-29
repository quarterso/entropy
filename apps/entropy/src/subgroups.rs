//! Which values belong together for a control chart and a capability: a column of words or of whole numbers (1, 1, 1, 2, 2, 2),
//! a fixed number of rows that follow each other, or the columns of one row. The command line and the window both ask here, so
//! they never take two different subgroups for one file.

use crate::mixed::RowUnits;
use crate::sheet::Sheet;

/// The subgroup of each value, as a place in `words`. Place 0 is no subgroup.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Split {
    pub groups: Vec<u32>,
    pub words: Vec<String>,
    /// What a person should know of how the subgroups were made.
    pub notes: Vec<String>,
}

/// Values that stand across the rows: each row is a subgroup, and they are read row by row.
#[derive(Debug, Clone, PartialEq)]
pub struct Across {
    /// "x1, x2, x3"
    pub name: String,
    pub unit: String,
    /// What the columns of units give for the rows.
    pub rows_unit: RowUnits,
    pub values: Vec<f64>,
    pub split: Split,
    /// The columns, by their place in the table.
    pub columns: Vec<usize>,
    /// Cells with something in them that is no number.
    pub odd: usize,
}

impl Across {
    /// The row and the column of a value, both counted from 0.
    pub fn place(&self, i: usize) -> (usize, usize) {
        (i / self.columns.len(), self.columns[i % self.columns.len()])
    }
}

/// What a subgroup is, as a person chose it.
#[derive(Debug, Clone, PartialEq)]
pub enum By {
    /// None: single readings in the order of the file.
    Single,
    /// The words or whole numbers of the column at this place.
    Column(usize),
    /// So many rows that follow each other.
    Size(usize),
    /// These columns, with one subgroup in each row.
    Row(Vec<usize>),
}

/// The values that a control chart, a histogram and a capability are worked out from, with their subgroups.
#[derive(Debug, Clone, PartialEq)]
pub struct Taken {
    pub name: String,
    pub unit: String,
    /// What a column of units gives for the rows. The heading and its `unit` do not say it.
    pub rows_unit: RowUnits,
    pub values: Vec<f64>,
    /// None for single readings.
    pub split: Option<Split>,
    pub across: Option<Across>,
    /// Every column that was read, by its place: the measurement first, then the one that names the subgroups.
    pub columns: Vec<usize>,
    /// The rows that give no value, in words (see `leftout`). Empty when every row is used.
    pub left: String,
    /// Why they are left out, once a person said it.
    pub excused: Option<String>,
    /// They are a few empty cells, which hold nothing back (see [`crate::leftout::few`]).
    pub few: bool,
    /// How the spread within the subgroups is worked out.
    pub within: crate::capability::Within,
    /// Why the values are not all readings: a row Average or Range stands under them (see `summary`). Then nothing passes.
    pub summary: Option<String>,
    /// What a named person wrote about the points beyond 3 sigma. It counts in the capability and its study only.
    pub signed: Option<crate::points_stay::Signed>,
}

impl Taken {
    pub fn groups(&self) -> Option<&[u32]> {
        self.split.as_ref().map(|s| s.groups.as_slice())
    }

    pub fn words(&self) -> &[String] {
        match &self.split {
            Some(s) => &s.words,
            None => &[],
        }
    }

    pub fn notes(&self) -> Vec<String> {
        let mut notes = self.split.as_ref().map(|s| s.notes.clone()).unwrap_or_default();
        notes.extend(self.left_words());
        notes.extend(self.summary.as_ref().map(|why| format!("Look at the table: {why}.")));
        notes
    }

    /// The rows that are not used, each of them, and the reason or what is needed to go on. None when every row is used.
    pub fn left_words(&self) -> Option<String> {
        if self.left.is_empty() {
            return None;
        }
        Some(match &self.excused {
            Some(why) => format!("Left out by the person who made this study: {}. Reason: {why}.", self.left),
            None if self.few => format!("Not used: {}. {} of {} readings {} no value. Empty cells hold back a PASS only when they are more than 1 in {}.", self.left, self.empty(), self.values.len(), if self.empty() == 1 { "has" } else { "have" }, crate::leftout::ONE_IN),
            None => {
                let measured = match self.no_subgroup() {
                    0 => String::new(),
                    1 => " 1 row has a value and no subgroup. Enter the subgroup in the file.".to_string(),
                    n => format!(" {n} rows have a value and no subgroup. Enter the subgroups in the file."),
                };
                format!("Not used: {}.{measured} Nothing is passed until a person says that they are left out, and why (--leave-out REASON, or the box Rows left out).", self.left)
            }
        })
    }

    /// The values that were measured and are in no subgroup.
    pub fn no_subgroup(&self) -> usize {
        self.groups().map_or(0, |g| self.values.iter().enumerate().filter(|(i, v)| v.is_finite() && g.get(*i).is_none_or(|g| *g == 0)).count())
    }

    /// The readings that have no value.
    pub(crate) fn empty(&self) -> usize {
        self.values.iter().filter(|v| !v.is_finite()).count()
    }

    /// Why the study goes on without the rows that have no value: the reason of a person, or that they are a few empty cells. None when
    /// it does not.
    pub fn excuse(&self) -> Option<String> {
        self.excused.clone().or_else(|| self.few.then(|| crate::leftout::FEW.to_string()))
    }

    /// Leaves the rows without a value out, for this reason. A reason that says nothing is an error.
    pub fn leave_out(&mut self, why: &str) -> Result<(), String> {
        let why = crate::leftout::reason(why)?;
        if !self.left.is_empty() {
            self.excused = Some(why);
        }
        Ok(())
    }

    /// The names of the columns that were read, for the words of a file that was not read whole.
    pub fn names<'a>(&self, s: &'a Sheet) -> Vec<&'a str> {
        self.columns.iter().map(|k| s.columns[*k].name.as_str()).collect()
    }

    /// The control chart of the values. The rows of its points are rows of the file, also where a row holds several values.
    pub fn control(&self) -> Result<crate::control::Control, String> {
        let mut c = self.said(crate::control::control_with(&self.values, self.groups(), self.words(), self.within)?);
        c.excused = self.excuse();
        Ok(c)
    }

    /// The control chart with the limits of the first `rows` rows of the file, which `from` names. The rows after them are judged.
    pub fn control_held(&self, rows: usize, from: String) -> Result<crate::control::Control, String> {
        self.only_readings()?;
        // Across a row each row holds several values.
        let n = rows.saturating_mul(self.across.as_ref().map_or(1, |a| a.columns.len()));
        if n == 0 || n >= self.values.len() {
            return Err(format!("{from} leave no row to judge, or none to take the limits from"));
        }
        let base = crate::control::control_with(&self.values[..n], self.groups().map(|g| &g[..n]), self.words(), self.within).map_err(|e| format!("{from} give no limits. {e}"))?;
        let limits = crate::held::Limits::of(&base, from);
        Ok(self.held_note(self.said(crate::control::control_against(&self.values, self.groups(), self.words(), limits, n)?)))
    }

    /// The control chart against limits that were saved before: every point is judged.
    pub fn control_saved(&self, saved: &crate::held::Saved) -> Result<crate::control::Control, String> {
        self.only_readings()?;
        let limits = saved.limits(self)?;
        let mut c = self.said(crate::control::control_against(&self.values, self.groups(), self.words(), limits, 0)?);
        c.notes.extend(saved.note());
        Ok(self.held_note(c))
    }

    /// Limits that are held pass nothing over an empty cell without a reason, and the note of a few empty cells gives the rule of a
    /// study. So a held chart says what is needed.
    fn held_note(&self, mut c: crate::control::Control) -> crate::control::Control {
        if self.few && self.excused.is_none() {
            c.notes.push("Limits that are held need a reason for the empty cells too. Nothing is passed on them until a person says why those rows are left out (--leave-out REASON, or the box Rows left out).".into());
        }
        c
    }

    /// An Average under the readings lies near the centre line, so it was one more point that passed. It gives no limits either.
    pub fn only_readings(&self) -> Result<(), String> {
        self.summary.clone().map_or(Ok(()), Err)
    }

    /// A chart with the notes and the reason of these values, and with the rows of the file at its points.
    fn said(&self, mut c: crate::control::Control) -> crate::control::Control {
        c.notes.extend(self.notes());
        c.excused = self.excused.clone();
        if let Some(a) = &self.across {
            c.points.iter_mut().for_each(|p| p.row = a.place(p.row - 1).0 + 1);
        }
        c
    }

    /// The mean of the values with its interval, against a target. The subgroups do not count for it. Cells without a value follow the same rule
    /// as in the capability.
    pub fn mean(&self, target: Option<f64>) -> Result<crate::mean::Mean, String> {
        let mut m = crate::mean::mean(&self.values, target)?;
        m.notes.extend(self.left_words());
        m.excused = self.excuse();
        Ok(m)
    }

    /// Whether the values are normal, by the same rule for cells without a value.
    pub fn normality(&self) -> Result<crate::normality::Normality, String> {
        let mut n = crate::normality::normality(&self.values)?;
        n.notes.extend(self.left_words());
        n.excused = self.excuse();
        Ok(n)
    }

    /// The capability of the values against the limits.
    pub fn capability(&self, least: Option<f64>, most: Option<f64>) -> Result<crate::capability::Capability, String> {
        let mut c = crate::capability::capability_with(&self.values, self.groups(), least, most, self.within)?;
        c.notes.extend(self.notes());
        c.excused = self.excuse();
        Ok(c)
    }
}

/// Takes the column at `at` with its subgroups. With [`By::Row`] the columns that are named there are taken, and `at` is not.
pub fn take(s: &Sheet, at: usize, by: &By) -> Result<Taken, String> {
    if let By::Row(columns) = by {
        let a = across(s, columns)?;
        let left = crate::leftout::list(s, columns[0], &a.values, Some(&a.split), Some(&a));
        let few = crate::leftout::few(s, columns[0], &a.values, Some(&a.split), Some(&a));
        return Ok(Taken { summary: crate::summary::row(s, columns), left, few, excused: None, signed: None, within: Default::default(), name: a.name.clone(), unit: a.unit.clone(), rows_unit: a.rows_unit.clone(), values: a.values.clone(), split: Some(a.split.clone()), across: Some(a), columns: columns.clone() });
    }
    let c = s.columns.get(at).ok_or("There is no such column")?;
    let values = c.numbers().ok_or_else(|| format!("{} holds words, not numbers", c.name))?.to_vec();
    let mut columns = vec![at];
    let split = match by {
        By::Column(k) if *k == at => return Err(format!("{} is the measurement itself, so it cannot name the subgroups", c.name)),
        By::Column(k) => {
            columns.push(*k);
            Some(of_column(s, *k)?)
        }
        By::Size(n) => Some(of_size(s.rows, *n)?),
        By::Single | By::Row(_) => None,
    };
    let left = crate::leftout::list(s, at, &values, split.as_ref(), None);
    let few = crate::leftout::few(s, at, &values, split.as_ref(), None);
    Ok(Taken { summary: crate::summary::row(s, &[at]), name: c.name.clone(), unit: c.unit.clone(), rows_unit: s.row_units(c), values, split, across: None, columns, left, few, excused: None, signed: None, within: Default::default() })
}

/// The subgroups that a column names. Words are taken as they are. Numbers have to be whole and to repeat: a measurement
/// that is chosen by mistake is refused and is not cut into subgroups.
pub fn of_column(s: &Sheet, at: usize) -> Result<Split, String> {
    let c = s.columns.get(at).ok_or("There is no such column")?;
    let cats = crate::bars::categories(s, at, usize::MAX, "subgroup")?;
    if let Some(v) = c.numbers() {
        if let Some(why) = s.merged(c) {
            return Err(why);
        }
        if !c.dates && v.iter().any(|x| x.is_finite() && x.fract() != 0.) {
            return Err(format!("{} holds numbers with decimals, so it is a measurement and gives no subgroups. A column of subgroups holds words or whole numbers, such as 1, 1, 1, 2, 2, 2", c.name));
        }
        let (many, used) = (cats.names.len() - 1, cats.rows.iter().filter(|g| **g > 0).count());
        if many * 2 > used + 1 {
            return Err(format!("{} holds {many} different numbers in {used} rows, so they hardly repeat and give no subgroups. In a column of subgroups each number stands in at least two rows", c.name));
        }
    }
    // n/a in the place of a lot is no lot: its rows are in no subgroup, as those with an empty cell.
    let none: Vec<bool> = cats.names.iter().map(|w| crate::bars::means_none(w)).collect();
    let groups: Vec<u32> = cats.rows.iter().map(|g| if none[*g as usize] { 0 } else { *g }).collect();
    let mut notes = vec![];
    if let Some((name, first, again)) = comes_back(&groups, &cats.names) {
        notes.push(format!("The rows of subgroup {name} do not stand together: it is in row {first} and again in row {again}, after another one. All rows with one name in {} are taken as one subgroup. If the numbers start again for each batch, use a column that names each subgroup once.", c.name));
    }
    Ok(Split { groups, words: cats.names, notes })
}

/// The first subgroup that comes back after another one, with the last row of its first stretch and the row where it is back, from 1.
fn comes_back(groups: &[u32], words: &[String]) -> Option<(String, usize, usize)> {
    let mut last: Vec<Option<usize>> = vec![None; words.len()];
    let mut before = 0u32;
    for (i, g) in groups.iter().enumerate().filter(|x| *x.1 > 0) {
        let slot = last.get_mut(*g as usize)?;
        if let Some(row) = slot.filter(|_| before != *g) {
            return Some((words[*g as usize].clone(), row + 1, i + 1));
        }
        *slot = Some(i);
        before = *g;
    }
    None
}

/// Subgroups of `size` rows that follow each other. An empty cell keeps its place, so that its subgroup has a value less and
/// the ones after it stay as they were measured.
pub fn of_size(rows: usize, size: usize) -> Result<Split, String> {
    if size < 2 {
        return Err("A subgroup needs at least 2 rows".into());
    }
    if size >= rows {
        return Err(format!("There are {rows} rows, so subgroups of {size} give fewer than two of them"));
    }
    let many = rows.div_ceil(size);
    let mut notes = vec![format!("Subgroups: every {size} rows that follow each other, from the first row.")];
    let rest = rows % size;
    if rest > 0 {
        notes.push(format!("The last subgroup has {rest} of {size} rows, because the {rows} rows do not divide by {size}."));
    }
    let words = std::iter::once(String::new()).chain((1..=many).map(|i| i.to_string())).collect();
    Ok(Split { groups: (0..rows).map(|i| (i / size) as u32 + 1).collect(), words, notes })
}

/// The columns `at` with one subgroup in each row.
pub fn across(s: &Sheet, at: &[usize]) -> Result<Across, String> {
    if at.len() < 2 {
        return Err("Subgroups across a row need at least two columns".into());
    }
    let mut read: Vec<&[f64]> = vec![];
    for (i, k) in at.iter().enumerate() {
        let c = s.columns.get(*k).ok_or("There is no such column")?;
        if at[..i].contains(k) {
            return Err(format!("{} is named twice", c.name));
        }
        let (one, other) = (crate::mixed::in_brackets(&s.columns[at[0]]), crate::mixed::in_brackets(c));
        if one != other {
            let said = |u: &str| if u.is_empty() { "no unit".to_string() } else { u.to_string() };
            return Err(format!("{} is in {} and {} in {}, so they are not one measurement", s.columns[at[0]].name, said(one), c.name, said(other)));
        }
        if c.dates {
            return Err(format!("{} holds dates, not a measurement", c.name));
        }
        read.push(c.numbers().ok_or_else(|| format!("{} holds words, not numbers", c.name))?);
    }
    let names: Vec<&str> = at.iter().map(|k| s.columns[*k].name.as_str()).collect();
    // The headings say nothing where a column of units does: x1 with x1_unit in uA, and x2 with x2_unit in mA.
    if let Some(said) = s.columns_apart(at) {
        return Err(format!("the columns are not in one unit: {said}. So they are not one measurement. Convert them to one unit first"));
    }
    let rows_unit = at.iter().map(|k| s.row_units(&s.columns[*k])).find(|u| !u.is_empty()).unwrap_or_default();
    let mut values = Vec::with_capacity(s.rows * at.len());
    let mut groups = Vec::with_capacity(s.rows * at.len());
    for row in 0..s.rows {
        for v in &read {
            values.push(v.get(row).copied().unwrap_or(f64::NAN));
            groups.push(row as u32 + 1);
        }
    }
    let words = std::iter::once(String::new()).chain((1..=s.rows).map(|r| format!("row {r}"))).collect();
    let notes = vec![format!("Subgroups: each row is one, with its values in {}.", names.join(", "))];
    Ok(Across { name: names.join(", "), unit: s.columns[at[0]].unit.clone(), rows_unit, values, split: Split { groups, words, notes }, columns: at.to_vec(), odd: at.iter().map(|k| s.columns[*k].odd).sum() })
}

/// The columns that look like one measurement across a row with the column `at`: the same name but for the number at its end,
/// and the same unit (x1, x2, x3). Fewer than two is none.
pub fn alike(s: &Sheet, at: usize) -> Vec<usize> {
    let stem = |n: &str| n.trim_end_matches(|c: char| c.is_ascii_digit()).to_lowercase();
    let Some(c) = s.columns.get(at).filter(|c| c.numbers().is_some() && !c.dates && c.name.ends_with(|x: char| x.is_ascii_digit())) else { return vec![] };
    let all: Vec<usize> = (0..s.columns.len()).filter(|i| {
        let k = &s.columns[*i];
        k.numbers().is_some() && !k.dates && k.unit == c.unit && k.name.ends_with(|x: char| x.is_ascii_digit()) && stem(&k.name) == stem(&c.name)
    }).collect();
    if all.len() < 2 { vec![] } else { all }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(text: &str) -> Sheet {
        Sheet::read(text.as_bytes()).unwrap()
    }

    #[test]
    fn whole_numbers_that_repeat_are_subgroups() {
        let s = sheet("lot,x\n7,1.5\n7,2.5\n9,3.5\n9,4.5\n");
        let g = of_column(&s, 0).unwrap();
        assert_eq!((g.groups.as_slice(), g.words.len()), (&[1, 1, 2, 2][..], 3));
        assert_eq!((g.words[1].as_str(), g.words[2].as_str()), ("7", "9"));
        assert!(g.notes.is_empty(), "{:?}", g.notes);
    }

    #[test]
    fn a_measurement_is_no_column_of_subgroups() {
        let s = sheet("x,y\n1.5,1\n2.5,2\n1.5,3\n2.5,4\n1.5,5\n");
        assert!(of_column(&s, 0).unwrap_err().contains("decimals"));
        assert!(of_column(&s, 1).unwrap_err().contains("hardly repeat"));
    }

    #[test]
    fn a_number_that_comes_back_is_said() {
        let s = sheet("piece,x\n1,1.5\n2,2.5\n1,3.5\n2,4.5\n");
        let g = of_column(&s, 0).unwrap();
        assert_eq!(g.groups, [1, 2, 1, 2]);
        assert!(g.notes[0].contains("row 1 and again in row 3"), "{:?}", g.notes);
    }

    /// Two parts whose lot is n/a were not made together. They are in no subgroup, and that has to be excused.
    #[test]
    fn a_lot_that_is_not_known_is_no_subgroup() {
        let s = sheet("lot,x\nA,1.5\nA,2.5\nn/a,9.5\nB,3.5\nB,4.5\nn/a,0.5\n");
        assert_eq!(of_column(&s, 0).unwrap().groups, [1, 1, 0, 3, 3, 0]);
        let mut t = take(&s, 1, &By::Column(0)).unwrap();
        assert_eq!(t.left, "rows 3, 6 (in no subgroup)");
        assert!(t.left_words().unwrap().contains("2 rows have a value and no subgroup. Enter the subgroups in the file."), "{:?}", t.left_words());
        assert!(t.excused.is_none() && t.leave_out("lot was not written down").is_ok() && t.excused.is_some());
    }

    /// The window and the command line take their values here, so both know of an Average under them, also with subgroups across a row.
    #[test]
    fn a_summary_under_the_values_gives_and_meets_no_limits() {
        let text = |last: &str| (1..=12).fold("lot,x1,x2\n".to_string(), |s, i| s + &format!("L{i},{},{}\n", 10 + i % 2, 12 - i % 2)) + &format!("{last},10.5,11.5\n");
        for by in [By::Single, By::Row(vec![1, 2])] {
            let t = take(&sheet(&text("Mean")), 1, &by).unwrap();
            assert!(t.control_held(8, "the first 8 rows".into()).unwrap_err().starts_with("row 13 is named Mean in the column lot"), "{by:?}");
            assert!(t.only_readings().is_err() && t.control().is_ok());
            let t = take(&sheet(&text("L13")), 1, &by).unwrap();
            assert!(t.summary.is_none() && t.control_held(8, "the first 8 rows".into()).is_ok(), "{by:?}");
        }
    }

    #[test]
    fn a_fixed_size_keeps_the_place_of_every_row() {
        let g = of_size(7, 3).unwrap();
        assert_eq!(g.groups, [1, 1, 1, 2, 2, 2, 3]);
        assert!(g.notes[1].contains("1 of 3 rows"), "{:?}", g.notes);
        assert!(of_size(7, 1).is_err() && of_size(7, 7).is_err() && of_size(0, 5).is_err());
    }

    #[test]
    fn columns_are_read_row_by_row() {
        let s = sheet("part,x1,x2,note\n1,1.5,2.5,a\n2,3.5,,b\n");
        assert_eq!(alike(&s, 1), [1, 2]);
        assert!(alike(&s, 0).is_empty());
        let a = across(&s, &[1, 2]).unwrap();
        assert_eq!(a.split.groups, [1, 1, 2, 2]);
        assert_eq!(&a.values[..3], &[1.5, 2.5, 3.5]);
        assert!(a.values[3].is_nan());
        assert_eq!(a.place(3), (1, 2));
        assert!(across(&s, &[1]).is_err() && across(&s, &[1, 1]).is_err() && across(&s, &[1, 3]).is_err());
    }
}
