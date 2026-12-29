//! What a person types for the study of one dimension: the limits, the target and the index that is asked for. It is kept for each
//! file and column, so that it is typed once. The texts are kept as they were typed, with the unit that they were typed in, so
//! that no digit is lost.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::capability::REQUIRED;
use crate::points_stay::Signed;
use crate::sheet::{Sheet, short};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// The unit of the limits and the target.
    pub unit: String,
    pub least: String,
    pub most: String,
    pub target: String,
    /// Empty: 1.33.
    pub required: String,
    /// Why the rows without a value are left out, and the rows that this was said of. For other rows it does not count.
    pub left_out: String,
    /// How the spread within subgroups is worked out: empty for the pooled standard deviation, rbar or sbar.
    pub within: String,
    pub left_rows: String,
    /// The [`mark`] of the readings that the reason for those rows was given for. Another file can have the same rows left out.
    pub left_of: String,
    /// Why points beyond 3 sigma stay, and the name of the person who looked at them.
    pub points_why: String,
    pub points_who: String,
    /// The points that this was said of, with their values, and the day. For different points or values it does not count.
    pub points: Vec<String>,
    pub points_values: Vec<String>,
    pub points_date: String,
    /// The rows that give the control limits, as typed: a number of rows or a date. Empty: all of them.
    pub held: String,
    /// The file of saved control limits that is used in place of them. Empty: none.
    pub held_file: String,
    /// The curve for values that are not normal: empty for none, closest, or its name.
    pub curve: String,
    /// The method for Pp and Ppk of that curve: empty for percentile, or zscore.
    pub how: String,
}

/// A typed number, None for an empty box. What is no number is an error, and never no limit.
pub fn number(text: &str, what: &str) -> Result<Option<f64>, String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    match t.parse::<f64>() {
        Ok(v) if v.is_finite() => Ok(Some(v)),
        _ => Err(format!("the {what} \"{t}\" is not a number. Write it with a point, such as 9.95")),
    }
}

/// The lower limit, the upper limit and the target.
pub type Limits = (Option<f64>, Option<f64>, Option<f64>);

/// Limits that hold together: the lower one below the upper one, and the target between them.
pub fn sensible((least, most, target): Limits) -> Result<(), String> {
    if let (Some(l), Some(u)) = (least, most) && !(l < u) {
        return Err(format!("the lower limit {} is not below the upper limit {}", short(l), short(u)));
    }
    if let Some(t) = target && (least.is_some_and(|l| t < l) || most.is_some_and(|u| t > u)) {
        return Err(format!("the target {} is outside the limits", short(t)));
    }
    Ok(())
}

impl Kept {
    pub fn has_limits(&self) -> bool {
        ![&self.least, &self.most, &self.target].iter().all(|s| s.trim().is_empty())
    }

    pub fn is_empty(&self) -> bool {
        Kept { unit: String::new(), left_rows: String::new(), left_of: String::new(), points: vec![], points_values: vec![], points_date: String::new(), ..self.clone() } == Kept::default()
    }

    /// Without the reasons for rows and points, and without the rows that give the control limits: those were said of the values that were on
    /// screen then, and the limits are of the column.
    pub fn without_reasons(&self) -> Kept {
        let k = self.clone();
        Kept { unit: k.unit, least: k.least, most: k.most, target: k.target, required: k.required, within: k.within, curve: k.curve, how: k.how, ..Default::default() }
    }

    /// What was typed about the points beyond 3 sigma. None until there are a few words and a name.
    pub fn signed(&self) -> Option<Signed> {
        let s = Signed::new(self.points.clone(), &self.points_why, &self.points_who, self.points_date.clone()).ok()?;
        Some(Signed { values: self.points_values.clone(), ..s })
    }

    /// What was typed, times `factor` for a column that is shown in another unit.
    pub fn limits(&self, factor: f64) -> Result<Limits, String> {
        let one = |text: &str, what: &str| number(text, what).map(|v| v.map(|v| if factor == 1. { v } else { v * factor }));
        Ok((one(&self.least, "lower limit")?, one(&self.most, "upper limit")?, one(&self.target, "target")?))
    }

    /// The index that is asked for.
    pub fn required(&self) -> Result<f64, String> {
        match number(&self.required, "required index")? {
            None => Ok(REQUIRED),
            Some(v) if v > 0. => Ok(v),
            Some(_) => Err("the required index must be more than 0, such as 1.33".into()),
        }
    }
}

/// A short mark of the numbers in these columns, in their order. Other readings have another one, and the same readings always the same.
/// A cell that is no number counts by its place.
pub fn mark(s: &Sheet, columns: &[usize]) -> String {
    // The mixing step of SplitMix64: one other bit anywhere gives another mark.
    let mix = |h: u64, x: u64| {
        let z = (h ^ x).wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    let mut h = 0;
    for v in columns.iter().filter_map(|i| s.columns.get(*i)?.numbers()) {
        h = mix(h, v.len() as u64);
        for x in v {
            h = mix(h, if x.is_nan() { u64::MAX } else { (*x + 0.).to_bits() });
        }
    }
    format!("{h:016x}")
}

/// The name under which the study of a column is kept: the file, the sheet of it and the column.
pub fn key(file: &Path, table: &str, column: &str) -> String {
    format!("{}\n{table}\n{column}", file.display())
}

fn all(at: &Path) -> Result<BTreeMap<String, Kept>, String> {
    match std::fs::read_to_string(at) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{} cannot be read: {e}", at.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(format!("{} cannot be read: {e}", at.display())),
    }
}

/// What was kept, None when nothing was.
pub fn read(at: &Path, key: &str) -> Option<Kept> {
    all(at).ok()?.remove(key)
}

/// Keeps what was typed. A file of studies that cannot be read stays as it is, and that is an error.
pub fn write(at: &Path, key: &str, kept: &Kept) -> Result<(), String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = all(at)?;
    if kept.is_empty() {
        all.remove(key);
    } else {
        all.insert(key.to_string(), kept.clone());
    }
    let text = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    if let Some(dir) = at.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // Written beside it first, so that a stop in the middle leaves the old one.
    let new = at.with_extension("new");
    std::fs::write(&new, text).and_then(|()| std::fs::rename(&new, at)).map_err(|e| format!("{} could not be written: {e}", at.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(least: &str, most: &str, target: &str) -> Kept {
        Kept { least: least.into(), most: most.into(), target: target.into(), ..Default::default() }
    }

    #[test]
    fn a_text_that_is_no_number_is_never_no_limit() {
        assert_eq!(typed(" 9.9 ", "", "").limits(1.), Ok((Some(9.9), None, None)));
        for bad in ["9,9", "abc", "nan", "inf", "1e999"] {
            assert!(typed(bad, "", "").limits(1.).unwrap_err().contains("not a number"), "{bad}");
        }
    }

    #[test]
    fn limits_have_to_hold_together() {
        assert!(sensible((Some(1.), Some(2.), Some(1.5))).is_ok() && sensible((None, Some(2.), None)).is_ok());
        assert!(sensible((Some(2.), Some(2.), None)).is_err() && sensible((Some(3.), Some(2.), None)).is_err());
        assert!(sensible((Some(1.), Some(2.), Some(2.5))).unwrap_err().contains("outside"));
    }

    /// The reason needs a name, and it is kept with the points and the values that it was given for.
    #[test]
    fn a_reason_for_points_that_stay_needs_a_name() {
        let mut k = Kept { points_why: "part checked".into(), points: vec!["row 2".into()], points_values: vec!["12.17".into()], points_date: "2026-12-25".into(), ..Default::default() };
        assert!(k.signed().is_none() && !k.is_empty());
        k.points_who = "A. Smith".into();
        let s = k.signed().unwrap();
        assert_eq!((s.points, s.values, s.date.as_str()), (vec!["row 2".to_string()], vec!["12.17".to_string()], "2026-12-25"));
        // Emptied boxes keep nothing, also when the points are still there.
        (k.points_why, k.points_who) = (String::new(), String::new());
        assert!(k.is_empty());
        // A file of an earlier version has none of this.
        let old: Kept = serde_json::from_str("{\"unit\":\"mm\",\"least\":\"9.9\"}").unwrap();
        assert!(old.signed().is_none() && old.least == "9.9");
    }

    /// A reason for a row counts for the readings that it was typed over, and those have one mark, also after they were read again.
    #[test]
    fn other_readings_have_another_mark() {
        let of = |text: &str| mark(&Sheet::read(text.as_bytes()).unwrap(), &[1]);
        let was = of("id,x\n1,9.5\n2,\n3,10\n4,11\n");
        assert_eq!(was, of("id,x\n7,9.50\n8,\n9,10.0\n10,11\n"), "the same numbers, written in another way and beside other ones");
        for other in ["id,x\n1,9.6\n2,\n3,10\n4,11\n", "id,x\n1,10\n2,\n3,9.5\n4,11\n", "id,x\n1,9.5\n2,\n3,10\n4,11\n5,11\n", "id,x\n1,9.5\n2,10\n3,\n4,11\n"] {
            assert_ne!(was, of(other), "{other}");
        }
        // The mark alone keeps nothing, and it goes with its reason.
        assert!(Kept { left_of: was.clone(), left_rows: "row 2".into(), ..Default::default() }.is_empty());
        assert_eq!(Kept { left_of: was, left_out: "gauge off".into(), ..Default::default() }.without_reasons(), Kept::default());
    }

    #[test]
    fn the_required_index_is_1_33_until_another_is_typed() {
        let of = |r: &str| Kept { required: r.into(), ..Default::default() }.required();
        assert_eq!((of(""), of("1.67")), (Ok(1.33), Ok(1.67)));
        assert!(of("0").is_err() && of("-1").is_err() && of("x").is_err());
    }

    #[test]
    fn what_was_typed_is_kept_for_its_file_and_column() {
        let dir = std::env::temp_dir().join(format!("entropy-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let at = dir.join("studies.json");
        let (a, b) = (key(Path::new("/a.csv"), "", "x"), key(Path::new("/a.csv"), "", "y"));
        assert_eq!(read(&at, &a), None);
        let k = Kept { unit: "mm".into(), ..typed("9.90", "10.10", "") };
        write(&at, &a, &k).unwrap();
        assert_eq!((read(&at, &a), read(&at, &b)), (Some(k), None));
        // Emptied boxes are forgotten.
        write(&at, &a, &Kept { unit: "mm".into(), ..Default::default() }).unwrap();
        assert_eq!(read(&at, &a), None);
        // A file that cannot be read is not written over.
        std::fs::write(&at, "{ broken").unwrap();
        assert!(write(&at, &a, &typed("1", "2", "")).is_err());
        assert_eq!(std::fs::read_to_string(&at).unwrap(), "{ broken");
        let _ = std::fs::remove_dir_all(dir);
    }
}
