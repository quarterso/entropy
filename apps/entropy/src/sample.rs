//! Tables to begin with, made here, so they are the same every time.

pub struct Sample {
    pub id: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    pub file: &'static str,
    make: fn() -> String,
}

impl Sample {
    pub fn text(&self) -> String {
        (self.make)()
    }
}

pub const SAMPLES: &[Sample] = &[
    Sample { id: "motor", title: "Motor test stand", about: "Current, thrust and vibration over one minute. One sensor is stuck and the data has a gap. Find both.", file: "motor_test", make: motor },
    Sample { id: "cooling", title: "Cooling curve", about: "Temperature of a hot block in a cool room. Fit an exponential to get the time constant.", file: "cooling", make: cooling },
    Sample { id: "bore", title: "Bore diameter, 20 lots", about: "Five bores measured from each of 20 lots. Example data made by Entropy, not real parts. Choose diameter, Control chart, and lot under Compare groups.", file: "bore_diameter", make: bore },
    Sample { id: "spring", title: "Spring", about: "Force versus length, with a few reading errors. Fit a line to get the spring rate.", file: "spring", make: spring },
];

/// The example of a comparison: its title and one line about it.
pub const BOM: (&str, &str) = ("Two versions of a BOM", "Revision B changes a resistor value, adds one part and removes one. Example data, not a real product.");

/// The two files, the old one first. Their first line says what they are, and a moved row is no change.
pub const BOMS: [(&str, &str); 2] = [
    ("example-bom-rev-A.csv", "Example BOM, not a real product
Part number,Designators,Qty,Value,Description
EX-1001,R1,1,10k,Resistor 0603 1 %
EX-1002,\"C1, C2\",2,100n,Capacitor 0603 16 V
EX-1003,C3,1,10u,Capacitor 0805 10 V
EX-1004,U1,1,3.3 V,Voltage regulator
EX-1005,D1,1,green,LED 0603
EX-1006,J1,1,2 pin,Connector 2.54 mm
"),
    ("example-bom-rev-B.csv", "Example BOM, not a real product
Part number,Designators,Qty,Value,Description
EX-1001,R1,1,12k,Resistor 0603 1 %
EX-1002,\"C1, C2\",2,100n,Capacitor 0603 16 V
EX-1003,C3,1,10u,Capacitor 0805 10 V
EX-1006,J1,1,2 pin,Connector 2.54 mm
EX-1004,U1,1,3.3 V,Voltage regulator
EX-1007,F1,1,500 mA,Fuse 1206
"),
];

/// Writes both into a new folder in this place. A folder that is there already is never written into.
pub fn boms(place: &std::path::Path) -> Result<[std::path::PathBuf; 2], String> {
    let folder = (1..100).map(|n| place.join(if n == 1 { "entropy-bom-example".to_string() } else { format!("entropy-bom-example-{n}") })).find(|f| !f.exists()).ok_or_else(|| format!("{} already has 99 examples. Select a different folder", place.display()))?;
    let failed = |e: std::io::Error| format!("Could not write the example to {}: {e}", folder.display());
    std::fs::create_dir(&folder).map_err(failed)?;
    for (name, text) in BOMS {
        std::fs::write(folder.join(name), text).map_err(failed)?;
    }
    Ok(BOMS.map(|b| folder.join(b.0)))
}

/// Noise that comes out the same each time (a linear congruential generator, made bell-shaped by adding up).
struct Noise(u64);

impl Noise {
    fn next(&mut self) -> f64 {
        (0..12).map(|_| { self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407); (self.0 >> 33) as f64 / (1u64 << 31) as f64 }).sum::<f64>() - 6.
    }
}

fn motor() -> String {
    let mut n = Noise(7);
    let mut s = String::from("Test stand 2, motor 4\nAir temperature 21 °C\n\ntime,throttle,current,thrust,vibration,temperature\ns,%,A,N,g,°C\n");
    let mut hot = 21.;
    for i in 0..12_000 {
        let mut t = f64::from(i) * 0.005;
        // Somebody stopped the recorder for two seconds.
        if t > 41. { t += 2. }
        let throttle = (t / 8.).floor().min(6.) * 12. + 10.;
        let current = 0.004 * throttle * throttle + 0.05 * throttle + n.next() * 0.15;
        let thrust = 0.0011 * throttle * throttle + 0.09 * throttle + n.next() * 0.04;
        let turns = 22. + throttle * 1.1;
        let shake = (throttle / 60.) * (std::f64::consts::TAU * turns * t).sin() * 0.4 + n.next() * 0.05;
        hot += (current * current * 0.0016 - (hot - 21.) * 0.02) * 0.005;
        // The temperature sensor hangs for a while.
        let shown = if (24.0..30.0).contains(&t) { 24.1 } else { hot + n.next() * 0.02 };
        s += &format!("{t:.3},{throttle:.0},{current:.3},{thrust:.3},{shake:.4},{shown:.2}\n");
    }
    s
}

fn cooling() -> String {
    let mut n = Noise(3);
    (0..120).fold("time (min),temperature (°C)\n".to_string(), |s, i| { let t = f64::from(i) * 0.5; s + &format!("{t},{:.2}\n", 21.5 + 68. * (-t / 14.2).exp() + n.next() * 0.35) })
}

/// Twenty lots of five bores around 25 mm, a lot that is far out, and a mean that moves up from lot 13.
fn bore() -> String {
    let mut n = Noise(5);
    let mut s = String::from("lot,diameter (mm)\n");
    for lot in 1..=20 {
        for _ in 0..5 {
            let shift = if lot >= 13 { 0.012 } else { 0. } + if lot == 7 { 0.05 } else { 0. };
            s += &format!("L{lot:02},{:.3}\n", 25. + shift + n.next() * 0.012);
        }
    }
    s
}

fn spring() -> String {
    let mut n = Noise(11);
    (0..25).fold("length (mm),force (N)\n".to_string(), |s, i| { let x = f64::from(i) * 2.; s + &format!("{x},{:.3}\n", 0.412 * x + 1.1 + n.next() * 0.12) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{fit, sheet::Sheet, stats};

    #[test]
    fn the_two_boms_differ_as_the_tile_says() {
        use crate::{lists::{VERSIONS, Work, older_first}, lists_out, workbook::Book};
        let dir = std::env::temp_dir().join(format!("entropy-bom-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files = boms(&dir).unwrap();
        let w = Work::new([0, 1].map(|s| std::sync::Arc::new(Book::open(&files[s]).unwrap())));
        // One value changed, one part is new, one is gone, the row that moved is no change, and everything was checked.
        let s = lists_out::sum(&w);
        assert_eq!(s.line(), "By designator: 1 changed, 1 added, 1 removed. By row: 1 cell changed in 1 row, 1 row added, 1 row removed.");
        assert_eq!((s.exit_code(), s.whole()), (1, true));
        for part in ["a resistor value", "adds one part", "removes one", "not a real product"] {
            assert!(BOM.1.contains(part), "{part}");
        }
        let page = quarter_report::page::page(&lists_out::report(&w, ""));
        assert!(page.contains("10k") && page.contains("12k") && page.contains("EX-1007") && page.contains("EX-1005"));
        assert!(page.contains("Example data made by Entropy, not a real product."));
        // The files say themselves that they are no real product, and their names say which one is old.
        assert!(BOMS.iter().all(|b| b.1.starts_with("Example BOM, not a real product")));
        assert_eq!(older_first([BOMS[0].0, BOMS[1].0], [None, None]), (false, VERSIONS));
        // The next one gets its own folder, and nothing is written over.
        std::fs::write(&files[0], "mine").unwrap();
        assert_ne!(boms(&dir).unwrap()[0], files[0]);
        assert_eq!(std::fs::read_to_string(&files[0]).unwrap(), "mine");
        assert!(boms(&dir.join("nowhere")).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The bore example says it is made here, has 20 lots of 5, and its control chart finds the lot that is far out
    /// and the move of the mean, and says which rules were checked.
    #[test]
    fn the_bore_example_has_something_for_a_control_chart_to_find() {
        let x = SAMPLES.iter().find(|s| s.id == "bore").unwrap();
        assert!(x.about.contains("made by Entropy, not real parts"));
        let s = Sheet::read(x.text().as_bytes()).unwrap();
        assert_eq!((s.rows, s.columns.len(), s.columns[1].unit.as_str()), (100, 2, "mm"));
        let crate::sheet::Cells::Words { rows, words } = &s.columns[0].cells else { panic!("lot is words") };
        let c = crate::control::control(s.columns[1].numbers().unwrap(), Some(rows), words).unwrap();
        assert_eq!(c.points.len(), 20);
        assert!(c.hits.iter().any(|h| h.panel == 0 && c.points[h.point].label == "subgroup L07" && h.rules.contains(&1)), "{:?}", c.hits);
        assert!(c.hits.iter().any(|h| c.points[h.point].row > 60 && h.panel == 0), "the move from lot 13 is seen: {:?}", c.hits);
        assert!(c.first_line().contains("break a run rule. First: subgroup L0"), "{}", c.first_line());
    }

    #[test]
    fn the_samples_hold_what_they_promise() {
        let get = |id: &str| Sheet::read(SAMPLES.iter().find(|s| s.id == id).unwrap().text().as_bytes()).unwrap();
        let m = get("motor");
        assert_eq!((m.rows, m.columns.len(), m.columns[3].unit.as_str()), (12_000, 6, "N"));
        // What the tile names is the name of a column in the table behind it.
        let told = SAMPLES.iter().find(|s| s.id == "motor").unwrap().about.to_lowercase();
        assert!(["current", "thrust", "vibration"].iter().all(|n| told.contains(n) && m.columns.iter().any(|c| c.name == *n)), "{told}");
        let odd: Vec<String> = m.columns.iter().flat_map(|c| stats::summary(c).odd).collect();
        assert!(odd.iter().any(|o| o.contains("did not change from 24.1")), "{odd:?}");
        assert!(stats::steps(m.columns[0].numbers().unwrap())[0].contains("1 gap"));
        let c = get("cooling");
        let f = fit::fit(fit::MODELS.iter().find(|m| m.name == "Exponential").unwrap(), c.columns[0].numbers().unwrap(), c.columns[1].numbers().unwrap(), None).unwrap();
        assert!((-1. / f.numbers[1] - 14.2).abs() < 0.5 && (f.numbers[2] - 21.5).abs() < 0.5 && f.doubts.is_empty(), "{f:?}");
        let s = get("spring");
        let f = fit::fit(&fit::MODELS[0], s.columns[0].numbers().unwrap(), s.columns[1].numbers().unwrap(), None).unwrap();
        assert!((f.numbers[1] - 0.412).abs() < f.within[1] * 1.5, "{f:?}");
    }
}
