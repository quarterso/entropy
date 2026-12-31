//! The command line of the table tools of [`crate::tidy`] and [`crate::reshape`]: outliers, missing, dupes, types, roll, smooth,
//! pareto, drift, steps, pivot, unpivot, stack, columns, text, time, align, transform and convert. A table that comes out is always a new file (`--to NEW.csv`), never the one that was read, and a file that
//! already exists is never written over. Exit codes: 0 done, 1 something was found and nothing was changed (outliers, missing
//! values, repeated rows, a drift), 2 refused, 5 not everything could be judged or done, with the reason.

use std::path::Path;
use std::process::exit;

use crate::reshape::{self, Bin, FillHow, Side, Tf};
use crate::tidy::{self, Raw, Report};

fn fail(msg: &str) -> ! {
    eprintln!("entropy: {msg}");
    exit(2)
}

struct Args {
    vals: Vec<(String, String)>,
    on: Vec<String>,
    plain: Vec<String>,
}

impl Args {
    fn get(&self, k: &str) -> Option<&str> {
        self.vals.iter().find(|v| v.0 == k).map(|v| v.1.as_str())
    }
    fn all(&self, k: &str) -> Vec<&str> {
        self.vals.iter().filter(|v| v.0 == k).map(|v| v.1.as_str()).collect()
    }
    fn has(&self, k: &str) -> bool {
        self.on.iter().any(|o| o == k)
    }
    fn number(&self, k: &str) -> Option<f64> {
        self.get(k).map(|v| v.parse::<f64>().ok().filter(|x| x.is_finite()).unwrap_or_else(|| fail(&format!("{k} needs a number, not \"{v}\""))))
    }
    fn whole(&self, k: &str) -> Option<usize> {
        self.get(k).map(|v| v.parse::<usize>().unwrap_or_else(|_| fail(&format!("{k} needs a whole number, not \"{v}\""))))
    }
}

fn parse(args: &[String], valued: &[&str], bools: &[&str], usage: &str) -> Args {
    let mut a = Args { vals: vec![], on: vec![], plain: vec![] };
    let mut it = args.iter();
    while let Some(x) = it.next() {
        if valued.contains(&x.as_str()) {
            let v = it.next().unwrap_or_else(|| fail(&format!("{x} needs a value")));
            a.vals.push((x.clone(), v.clone()));
        } else if bools.contains(&x.as_str()) {
            a.on.push(x.clone());
        } else if x.starts_with("--") {
            fail(&format!("{x} is not known here. usage: {usage}"));
        } else {
            a.plain.push(x.clone());
        }
    }
    a
}

fn open(file: &str) -> Raw {
    let bytes = quarter_report::read_file(file, crate::LARGEST_FILE).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    Raw::read(&bytes).unwrap_or_else(|e| fail(&format!("{file}: {e}")))
}

pub(crate) fn base(file: &str) -> String {
    Path::new(file).file_name().map_or_else(|| file.to_string(), |n| n.to_string_lossy().into_owned())
}

/// Before the work, so that nobody waits for an answer that cannot be written.
pub(crate) fn free(to: Option<&str>, file: &str) {
    if let Some(t) = to {
        if Path::new(t).symlink_metadata().is_ok() {
            fail(&format!("{t}: the file already exists and is not overwritten. Enter a different name"));
        }
        if t == file {
            fail("the new file cannot be the file that was read");
        }
    }
}

fn done(rep: Result<Report, String>, to: Option<&str>) -> i32 {
    let rep = rep.unwrap_or_else(|e| fail(&e));
    rep.lines.iter().for_each(|l| println!("{l}"));
    if let (Some(o), Some(to)) = (&rep.out, to) {
        let text = o.raw.write(Some((&o.note, o.blocks)));
        crate::lists_out::write_new(Path::new(to), text.as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
        println!("Wrote {to}: {}. The file that was read is not changed.", o.said);
    }
    rep.code
}

pub fn run(cmd: &str, args: &[String]) -> i32 {
    match cmd {
        "outliers" => outliers(args),
        "missing" => missing(args),
        "dupes" => dupes(args),
        "types" => types(args),
        "roll" => roll(args),
        "smooth" => smooth(args),
        "pareto" => pareto(args),
        "drift" => drift(args),
        "pivot" => pivot(args),
        "unpivot" => unpivot(args),
        "stack" => stack(args),
        "columns" => columns(args),
        "text" => text(args),
        "time" => time(args),
        "align" => align(args),
        "transform" => transform(args),
        "convert" => convert(args),
        "steps" => steps(args),
        _ => fail("unknown command"),
    }
}

fn outliers(args: &[String]) -> i32 {
    const U: &str = "entropy outliers FILE COLUMN [--rule iqr|mad|z] [--k X] [--to NEW.csv [--keep]]";
    let a = parse(args, &["--rule", "--k", "--to"], &["--keep"], U);
    let [file, col] = a.plain.as_slice() else { fail(U) };
    let to = a.get("--to");
    if a.has("--keep") && to.is_none() {
        fail("--keep needs --to NEW.csv: it writes all rows, with the outliers flagged");
    }
    let rule = tidy::Rule::parse(a.get("--rule").unwrap_or("iqr"), a.number("--k")).unwrap_or_else(|e| fail(&e));
    free(to, file);
    let raw = open(file);
    done(tidy::outliers(&raw, col, &rule, a.has("--keep"), to.is_some(), &base(file)), to)
}

fn missing(args: &[String]) -> i32 {
    const U: &str = "entropy missing FILE [COLUMN[,COLUMN]] [--drop | --fill mean|median|previous|next|VALUE] [--flag] [--to NEW.csv]";
    let a = parse(args, &["--fill", "--to"], &["--drop", "--flag"], U);
    let (file, cols) = match a.plain.as_slice() {
        [f] => (f, String::new()),
        [f, c] => (f, c.clone()),
        _ => fail(U),
    };
    let to = a.get("--to");
    free(to, file);
    let raw = open(file);
    let fill = a.get("--fill").map(tidy::Fill::parse);
    done(tidy::missing(&raw, &cols, a.has("--drop"), fill.as_ref(), a.has("--flag"), to.is_some(), &base(file)), to)
}

fn dupes(args: &[String]) -> i32 {
    const U: &str = "entropy dupes FILE [--by COLUMN[,COLUMN]] [--keep first|last|none] [--to NEW.csv]";
    let a = parse(args, &["--by", "--keep", "--to"], &[], U);
    let [file] = a.plain.as_slice() else { fail(U) };
    let keep = match a.get("--keep").unwrap_or("first") {
        "first" => tidy::Keep::First,
        "last" => tidy::Keep::Last,
        "none" => tidy::Keep::None,
        o => fail(&format!("--keep is first, last or none, not \"{o}\"")),
    };
    let to = a.get("--to");
    free(to, file);
    let raw = open(file);
    done(tidy::dupes(&raw, a.get("--by").unwrap_or(""), keep, to.is_some(), &base(file)), to)
}

fn types(args: &[String]) -> i32 {
    const U: &str = "entropy types FILE [--day-first COLUMN] [--month-first COLUMN] [--decimal-comma COLUMN] [--decimal-point COLUMN] [--to NEW.csv]";
    let a = parse(args, &["--day-first", "--month-first", "--decimal-comma", "--decimal-point", "--to"], &[], U);
    let [file] = a.plain.as_slice() else { fail(U) };
    let to = a.get("--to");
    free(to, file);
    let raw = open(file);
    let col = |n: &str| raw.col(n).unwrap_or_else(|e| fail(&e));
    let mut day: Vec<(usize, bool)> = a.all("--day-first").into_iter().map(|c| (col(c), true)).collect();
    day.extend(a.all("--month-first").into_iter().map(|c| (col(c), false)));
    let mut dec: Vec<(usize, char)> = a.all("--decimal-comma").into_iter().map(|c| (col(c), ',')).collect();
    dec.extend(a.all("--decimal-point").into_iter().map(|c| (col(c), '.')));
    for (c, _) in &day {
        if day.iter().filter(|d| d.0 == *c).count() > 1 {
            fail(&format!("{} is said to be both day first and month first", raw.names[*c]));
        }
    }
    done(tidy::types(&raw, &day, &dec, to.is_some(), &base(file)), to)
}

fn roll(args: &[String]) -> i32 {
    const U: &str = "entropy roll FILE COLUMN [--window N [--stat mean|sum|min|max|median|std] [--min-periods M] [--center]] [--lag K[,K2]] [--diff K[,K2]] --to NEW.csv";
    let a = parse(args, &["--window", "--stat", "--min-periods", "--lag", "--diff", "--to"], &["--center"], U);
    let [file, col] = a.plain.as_slice() else { fail(U) };
    let Some(to) = a.get("--to") else { fail("--to NEW.csv names the new file with the new columns") };
    free(Some(to), file);
    let whole = |name: &str| -> Vec<usize> { a.get(name).map(|l| l.split(',').map(|k| k.trim().parse().unwrap_or_else(|_| fail(&format!("{name} needs whole numbers, like 1 or 1,2,3")))).collect()).unwrap_or_default() };
    let (lags, diffs) = (whole("--lag"), whole("--diff"));
    let stat = tidy::Stat::parse(a.get("--stat").unwrap_or("mean")).unwrap_or_else(|e| fail(&e));
    let raw = open(file);
    done(tidy::roll(&raw, col, a.whole("--window"), stat, a.whole("--min-periods"), a.has("--center"), &lags, &diffs, &base(file)), Some(to))
}

fn smooth(args: &[String]) -> i32 {
    const U: &str = "entropy smooth FILE COLUMN (--average N [--center] | --alpha A | --span N) --to NEW.csv";
    let a = parse(args, &["--average", "--alpha", "--span", "--to"], &["--center"], U);
    let [file, col] = a.plain.as_slice() else { fail(U) };
    let Some(to) = a.get("--to") else { fail("--to NEW.csv names the new file with the smoothed column") };
    free(Some(to), file);
    let raw = open(file);
    done(tidy::smooth(&raw, col, a.whole("--average"), a.number("--alpha"), a.number("--span"), a.has("--center"), &base(file)), Some(to))
}

fn pareto(args: &[String]) -> i32 {
    const U: &str = "entropy pareto FILE CAUSECOLUMN [--count COLUMN] [--top N] [--svg NEW.svg]";
    let a = parse(args, &["--count", "--top", "--svg"], &[], U);
    let [file, col] = a.plain.as_slice() else { fail(U) };
    let svg = a.get("--svg");
    free(svg, file);
    let raw = open(file);
    let p = tidy::pareto(&raw, col, a.get("--count"), a.whole("--top")).unwrap_or_else(|e| fail(&e));
    let unit = a.get("--count").map_or("rows".to_string(), |c| format!("the sum of {c}"));
    println!("{col}: {} causes, {} in all, counted as {unit}. Most first, equal counts in the order first seen.", p.bars.len(), tidy::num(p.total));
    let wide = p.bars.iter().map(|b| b.cause.chars().count()).max().unwrap_or(5).max(5);
    let top = p.bars.iter().map(|b| b.count).fold(0., f64::max).max(1e-9);
    for (i, b) in p.bars.iter().enumerate() {
        println!("  {:<wide$}  {:>8}  {:>6.1} %  cumulative {:>6.1} %  {}{}", b.cause, tidy::num(b.count), 100. * b.count / p.total, b.cum, "#".repeat(((b.count * 30. / top).ceil() as usize).max(1)), if i + 1 == p.few { "   <- 80 % is reached here" } else { "" });
    }
    println!("The first {} {} {:.1} % of {unit}; the rest is the trivial many.", p.few, if p.few == 1 { "cause makes" } else { "causes make" }, p.bars.get(p.few.saturating_sub(1)).map_or(0., |b| b.cum));
    p.lines.iter().for_each(|l| println!("{l}"));
    let mut code = p.code;
    if let Some(t) = raw.torn() {
        println!("Not checked: {t}.");
        code = 5;
    }
    if let Some(to) = svg {
        crate::lists_out::write_new(Path::new(to), tidy::pareto_svg(&p, &format!("Pareto of {col} ({})", base(file))).as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
        println!("Wrote {to}: the chart, bars by count and a line for the cumulative share.");
    }
    code
}

fn drift(args: &[String]) -> i32 {
    const U: &str = "entropy drift FILE COLUMN [--run N]";
    let a = parse(args, &["--run"], &[], U);
    let [file, col] = a.plain.as_slice() else { fail(U) };
    let raw = open(file);
    done(tidy::drift(&raw, col, a.whole("--run").unwrap_or(10)), None)
}

fn pivot(args: &[String]) -> i32 {
    const U: &str = "entropy pivot FILE --rows COLUMN[,COLUMN] --cols COLUMN [--values COLUMN [--agg sum|mean|count|min|max|first]] --to NEW.csv";
    let a = parse(args, &["--rows", "--cols", "--values", "--agg", "--to"], &[], U);
    let [file] = a.plain.as_slice() else { fail(U) };
    let (Some(rows), Some(cols)) = (a.get("--rows"), a.get("--cols")) else { fail(U) };
    let Some(to) = a.get("--to") else { fail("--to NEW.csv names the new table") };
    if a.get("--agg").is_some() && a.get("--values").is_none() {
        fail("--agg needs --values COLUMN: without values the table counts rows");
    }
    let agg = a.get("--agg").map(|g| tidy::Agg::parse(g).unwrap_or_else(|e| fail(&e)));
    free(Some(to), file);
    let raw = open(file);
    done(tidy::pivot(&raw, rows, cols, a.get("--values"), agg, &base(file)), Some(to))
}

fn unpivot(args: &[String]) -> i32 {
    const U: &str = "entropy unpivot FILE --keep COLUMN[,COLUMN] [--names NAME] [--values NAME] --to NEW.csv";
    let a = parse(args, &["--keep", "--names", "--values", "--to"], &[], U);
    let [file] = a.plain.as_slice() else { fail(U) };
    let Some(keep) = a.get("--keep") else { fail(U) };
    let Some(to) = a.get("--to") else { fail("--to NEW.csv names the new table") };
    free(Some(to), file);
    let raw = open(file);
    done(tidy::unpivot(&raw, keep, a.get("--names").unwrap_or("variable"), a.get("--values").unwrap_or("value"), &base(file)), Some(to))
}

fn to_file(a: &Args, what: &str) -> String {
    match a.get("--to") {
        Some(t) => t.to_string(),
        None => fail(&format!("--to NEW.csv names the new file {what}")),
    }
}

fn stack(args: &[String]) -> i32 {
    const U: &str = "entropy stack FILE FILE [FILE ...] (or a FOLDER of .csv and .tsv files) [--source-column NAME] --to NEW.csv";
    let a = parse(args, &["--source-column", "--to"], &[], U);
    let (mut files, mut unread, mut folders) = (Vec::<String>::new(), Vec::<String>::new(), false);
    for p in &a.plain {
        if Path::new(p).is_dir() {
            folders = true;
            folder(p, &mut files, &mut unread);
        } else {
            files.push(p.clone());
        }
    }
    if files.len() < 2 {
        fail(&if folders { format!("fewer than 2 .csv or .tsv files were found to stack. usage: {U}") } else { U.to_string() });
    }
    let to = to_file(&a, "with the stacked rows");
    for f in &files {
        free(Some(to.as_str()), f);
    }
    let bases: Vec<String> = files.iter().map(|f| base(f)).collect();
    let labels: Vec<String> = (0..bases.len()).map(|i| if bases.iter().filter(|b| **b == bases[i]).count() > 1 { files[i].clone() } else { bases[i].clone() }).collect();
    let parts: Vec<(String, Raw)> = labels.into_iter().zip(files.iter()).map(|(l, f)| (l, open(f))).collect();
    let mut rep = reshape::stack(&parts, a.get("--source-column").unwrap_or("source"));
    // A table that is short of some files of its folder is not judged as if it were all of them.
    if let (Ok(r), false) = (&mut rep, unread.is_empty()) {
        r.code = 5;
        r.lines.push(format!("Not checked: not read, so their rows are not in the table: {}. Only .csv and .tsv files of the folder itself are read.", unread.join(", ")));
        if let Some(o) = &mut r.out {
            o.note = format!("{} Not read from the folder: {}.", o.note, unread.join(" and "));
            o.blocks = true;
        }
    }
    done(rep, Some(to.as_str()))
}

/// The .csv and .tsv files of a folder, by name. Everything else that may hold rows (a workbook, an archive, a packed or unknown
/// file, a folder inside) goes to `unread`, to be said. Files whose names begin with a point, pictures and documents are passed
/// over.
fn folder(at: &str, files: &mut Vec<String>, unread: &mut Vec<String>) {
    let mut all: Vec<std::path::PathBuf> = std::fs::read_dir(at)
        .and_then(|d| d.map(|e| e.map(|e| e.path())).collect())
        .unwrap_or_else(|e| fail(&format!("{at}: {e}")));
    all.sort();
    for p in all {
        let Some(path) = p.to_str() else { fail(&format!("{at}: a file name in this folder cannot be read")) };
        let name = base(path);
        if name.starts_with('.') {
            continue;
        }
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if p.is_dir() {
            unread.push(format!("the folder {name}"));
        } else if matches!(ext.as_str(), "csv" | "tsv" | "tab") {
            if tidy::notes_raw(&p).iter().any(|l| l.contains("tables stacked on their column names")) {
                fail(&format!("{path} was made by stacking files, so its rows would be counted twice. Move it out of the folder"));
            }
            files.push(path.to_string());
        } else if !matches!(ext.as_str(), "md" | "pdf" | "png" | "jpg" | "jpeg" | "gif" | "bmp" | "svg" | "html" | "htm" | "docx" | "pptx") {
            unread.push(name);
        }
    }
}

fn columns(args: &[String]) -> i32 {
    const U: &str = "entropy columns FILE [--rename OLD=NEW]... [--order A,B,C] [--drop A,B] [--relabel] --to NEW.csv";
    let a = parse(args, &["--rename", "--order", "--drop", "--to"], &["--relabel"], U);
    let [file] = a.plain.as_slice() else { fail(U) };
    let to = to_file(&a, "with the new columns");
    let mut renames: Vec<(String, String)> = vec![];
    for r in a.all("--rename") {
        let Some((o, n)) = r.split_once('=') else { fail(&format!("--rename needs OLD=NEW, not \"{r}\"")) };
        renames.push((o.to_string(), n.to_string()));
    }
    free(Some(to.as_str()), file);
    let raw = open(file);
    done(reshape::columns(&raw, &renames, a.get("--order"), a.get("--drop"), a.has("--relabel"), &base(file)), Some(to.as_str()))
}

fn text(args: &[String]) -> i32 {
    const U: &str = "entropy text FILE COLUMN [--trim] [--case lower|upper|title] [--replace PATTERN [--with TEXT]] [--extract PATTERN] [--split SIGN --into A,B] --to NEW.csv";
    let a = parse(args, &["--case", "--replace", "--with", "--extract", "--split", "--into", "--to"], &["--trim"], U);
    let [file, col] = a.plain.as_slice() else { fail(U) };
    let to = to_file(&a, "with the cleaned column");
    if a.get("--with").is_some() && a.get("--replace").is_none() {
        fail("--with goes with --replace PATTERN");
    }
    let into: Vec<String> = a.get("--into").map(|l| l.split(',').map(|x| x.trim().to_string()).collect()).unwrap_or_default();
    free(Some(to.as_str()), file);
    let raw = open(file);
    done(reshape::text(&raw, col, a.has("--trim"), a.get("--case"), a.get("--replace"), a.get("--with").unwrap_or(""), a.get("--extract"), a.get("--split"), &into, &base(file)), Some(to.as_str()))
}

fn time(args: &[String]) -> i32 {
    const U: &str = "entropy time FILE COLUMN [--day-first | --month-first] [--cut minute|hour|day|month] [--parts year,month,day,hour,minute,second,weekday,dayofyear,week] --to NEW.csv";
    let a = parse(args, &["--cut", "--parts", "--to"], &["--day-first", "--month-first"], U);
    let [file, col] = a.plain.as_slice() else { fail(U) };
    let to = to_file(&a, "with the new columns");
    if a.has("--day-first") && a.has("--month-first") {
        fail("--day-first and --month-first cannot both be said");
    }
    let said = if a.has("--day-first") { Some(true) } else if a.has("--month-first") { Some(false) } else { None };
    let parts: Vec<String> = a.get("--parts").map(|l| l.split(',').map(|x| x.trim().to_string()).collect()).unwrap_or_default();
    free(Some(to.as_str()), file);
    let raw = open(file);
    done(reshape::time(&raw, col, said, a.get("--cut"), &parts, &base(file)), Some(to.as_str()))
}

fn align(args: &[String]) -> i32 {
    const U: &str = "entropy align FILE_A FILE_B --time COLUMN [--time-b COLUMN] [--every STEP [--bin mean|first|last]] [--fill previous|linear] --to NEW.csv";
    let a = parse(args, &["--time", "--time-b", "--every", "--bin", "--fill", "--to"], &[], U);
    let [fa, fb] = a.plain.as_slice() else { fail(U) };
    let Some(time) = a.get("--time") else { fail("--time COLUMN names the time column of the first file (and of the second, unless --time-b says another)") };
    let to = to_file(&a, "with the two series lined up");
    let bin = a.get("--bin").map(|b| Bin::parse(b).unwrap_or_else(|e| fail(&e)));
    let fill = a.get("--fill").map(|f| FillHow::parse(f).unwrap_or_else(|e| fail(&e)));
    free(Some(to.as_str()), fa);
    free(Some(to.as_str()), fb);
    if fa == fb {
        fail("the two files are the same file");
    }
    let (mut la, mut lb) = (base(fa), base(fb));
    if la == lb {
        (la, lb) = (fa.clone(), fb.clone());
    }
    let (ra, rb) = (open(fa), open(fb));
    let sa = Side { label: &la, raw: &ra, time };
    let sb = Side { label: &lb, raw: &rb, time: a.get("--time-b").unwrap_or(time) };
    done(reshape::align(&sa, &sb, a.get("--every"), bin, fill), Some(to.as_str()))
}

fn transform(args: &[String]) -> i32 {
    const U: &str = "entropy transform FILE COLUMN (--log e|10|2 | --power P | --boxcox [--lambda L] | --johnson) --to NEW.csv";
    let a = parse(args, &["--log", "--power", "--lambda", "--to"], &["--boxcox", "--johnson"], U);
    let [file, col] = a.plain.as_slice() else { fail(U) };
    let to = to_file(&a, "with the new column");
    let chosen = usize::from(a.get("--log").is_some()) + usize::from(a.get("--power").is_some()) + usize::from(a.has("--boxcox")) + usize::from(a.has("--johnson"));
    if chosen != 1 {
        fail(&format!("choose one of --log, --power, --boxcox and --johnson. usage: {U}"));
    }
    if a.get("--lambda").is_some() && !a.has("--boxcox") {
        fail("--lambda goes with --boxcox");
    }
    let tf = if let Some(l) = a.get("--log") {
        match l {
            "e" => Tf::Ln,
            "10" => Tf::Log10,
            "2" => Tf::Log2,
            _ => fail(&format!("--log is e, 10 or 2 (the base), not \"{l}\"")),
        }
    } else if a.get("--power").is_some() {
        Tf::Power(a.number("--power").unwrap_or(1.))
    } else if a.has("--boxcox") {
        Tf::BoxCox(a.number("--lambda"))
    } else {
        Tf::Johnson
    };
    free(Some(to.as_str()), file);
    let raw = open(file);
    done(reshape::transform(&raw, col, tf, &base(file)), Some(to.as_str()))
}

fn convert(args: &[String]) -> i32 {
    const U: &str = "entropy convert FILE COLUMN --unit UNIT [--from UNIT] --to NEW.csv";
    let a = parse(args, &["--unit", "--from", "--to"], &[], U);
    let [file, col] = a.plain.as_slice() else { fail(U) };
    let Some(unit) = a.get("--unit") else { fail("--unit UNIT names the unit to convert to, such as mV or kPa or degF") };
    let to = to_file(&a, "with the converted column");
    free(Some(to.as_str()), file);
    let raw = open(file);
    done(reshape::convert(&raw, col, unit, a.get("--from"), &base(file)), Some(to.as_str()))
}

fn steps(args: &[String]) -> i32 {
    const U: &str = "entropy steps FILE.steps DATA.csv [--to NEW.csv]";
    let a = parse(args, &["--to"], &[], U);
    let [list, file] = a.plain.as_slice() else { fail(U) };
    let to = a.get("--to");
    let folder = Path::new(file).is_dir();
    if !folder {
        free(to, file);
    }
    let text = quarter_report::read_file(list, crate::LARGEST_FILE).unwrap_or_else(|e| fail(&format!("{list}: {e}")));
    let lines = crate::steps::lines_of(&String::from_utf8_lossy(&text));
    if lines.is_empty() {
        fail(&format!("{list} holds no step"));
    }
    // The other table of a join is looked for beside the steps, then beside the data.
    let load = |name: &str| -> Result<Raw, String> {
        let dirs = [Path::new(list).parent(), if folder { Some(Path::new(file)) } else { Path::new(file).parent() }];
        let at = dirs.iter().flatten().map(|d| d.join(name)).find(|p| p.is_file()).ok_or("the file is not beside the steps or the data")?;
        Raw::read(&quarter_report::read_file(at, crate::LARGEST_FILE).map_err(|e| e.to_string())?)
    };
    if folder {
        let Some(to) = to else { fail("a folder of tables needs --to NEWFOLDER for the new ones") };
        let (said, all) = crate::steps::on_folder(&lines, Path::new(file), Path::new(to), &load).unwrap_or_else(|e| fail(&e));
        said.iter().for_each(|l| println!("{l}"));
        return if all { 0 } else { 5 };
    }
    let raw = open(file);
    let run = crate::steps::run(&raw, &lines, &load);
    for (i, d) in run.done.iter().enumerate() {
        println!("{}. {}   ({} rows before, {} after)", i + 1, d.line, d.before, d.after);
        d.said.iter().for_each(|s| println!("   {s}"));
    }
    if let Some(why) = &run.stopped {
        println!("{why}");
        if to.is_some() {
            println!("Nothing was written.");
        }
        return 5;
    }
    let mut code = 0;
    if let Some(t) = raw.torn() {
        println!("Not checked: {t}.");
        code = 5;
    }
    if let Some(to) = to {
        crate::lists_out::write_new(Path::new(to), run.table(&base(file), raw.rows.len()).as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
        println!("Wrote {to}: {} rows. The file that was read is not changed.", run.raw.rows.len());
    }
    code
}
