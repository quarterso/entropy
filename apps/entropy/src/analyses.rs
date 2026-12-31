//! Every analysis of the command line that answers for one table, described so that the window can offer it as a form: its
//! plain name, what has to be chosen, and an example that runs as it is. The window starts the same command a person would
//! type, so there is one engine and one answer.

/// The made-up table an example runs on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Data {
    /// Measured parts: 10 parts, 3 operators, 2 trials.
    Parts,
    /// A signal of 10 s at 20 samples a second.
    Signal,
    /// A two-level experiment, three times.
    Two,
    /// A three-level experiment, twice.
    Three,
    /// No table is read.
    None,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// One column of the table.
    Column,
    /// Columns, joined with commas into one word of the command.
    Columns,
    /// Columns, each a word of its own. Typed with commas between them.
    Each,
    /// A number or a word.
    Value,
    /// Words with spaces between them, each a word of the command.
    Words,
    /// One of these words. An empty one leaves the option out.
    Choice(&'static [&'static str]),
    /// An option that is there or not: "yes" or empty.
    Switch,
    /// A new file with this ending, named by the window.
    Out(&'static str),
}

#[derive(Debug, Clone, Copy)]
pub struct Field {
    /// "--least", or empty for a word without a name.
    pub flag: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    /// What the example enters.
    pub example: &'static str,
    pub needed: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Job {
    pub command: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub about: &'static str,
    pub data: Data,
    pub fields: &'static [Field],
}

const fn need(flag: &'static str, label: &'static str, kind: Kind, example: &'static str) -> Field {
    Field { flag, label, kind, example, needed: true }
}
const fn may(flag: &'static str, label: &'static str, kind: Kind, example: &'static str) -> Field {
    Field { flag, label, kind, example, needed: false }
}
const fn column(label: &'static str, example: &'static str) -> Field {
    need("", label, Kind::Column, example)
}
const fn job(command: &'static str, name: &'static str, group: &'static str, about: &'static str, data: Data, fields: &'static [Field]) -> Job {
    Job { command, name, group, about, data, fields }
}

const DIAMETER: Field = column("Column", "diameter");
const FORCE: Field = column("Column", "force (N)");
const SVG: Field = need("--svg", "Chart", Kind::Out("svg"), "");
const SVG_TOO: Field = may("--svg", "Chart", Kind::Out("svg"), "yes");
const NEW: Field = need("--to", "New table", Kind::Out("csv"), "");
const TITLE: Field = may("--title", "Title", Kind::Value, "");
const PNG: Field = need("--png", "PNG", Kind::Out("png"), "");

pub const JOBS: &[Job] = &[
    job("capability", "Capability (Cp, Cpk, Pp, Ppk)", "Quality", "Is the process good enough for its limits?", Data::Parts, &[DIAMETER, may("--least", "Lower limit", Kind::Value, "9.9"), may("--most", "Upper limit", Kind::Value, "10.1"), may("--required", "Required index", Kind::Value, "")]),
    job("control", "Control chart", "Quality", "Is the process stable? Run rules included.", Data::Parts, &[DIAMETER, may("--by", "Subgroup column", Kind::Column, "")]),
    job("chart", "EWMA, CUSUM and zone charts", "Quality", "Charts that see a small shift.", Data::Parts, &[DIAMETER, need("--type", "Chart type", Kind::Choice(&["ewma", "cusum", "zone"]), "ewma"), may("--target", "Target", Kind::Value, ""), SVG_TOO]),
    job("attribute", "Attribute chart (p, np, c, u)", "Quality", "Counts of defects over samples.", Data::Parts, &[need("--chart", "Chart", Kind::Choice(&["p", "np", "c", "u"]), "p"), need("--count", "Count column", Kind::Column, "defects"), may("--size", "Sample size column", Kind::Column, "inspected")]),
    job("runchart", "Run chart", "Quality", "Trends and runs about the median.", Data::Parts, &[DIAMETER, SVG_TOO]),
    job("machine", "Machine capability (Cm, Cmk)", "Quality", "A machine on a short run.", Data::Parts, &[DIAMETER, may("--least", "Lower limit", Kind::Value, "9.9"), may("--most", "Upper limit", Kind::Value, "10.1")]),
    job("nonnormal", "Capability, values not normal", "Quality", "By a fitted curve.", Data::Parts, &[column("Column", "hours"), may("--least", "Lower limit", Kind::Value, ""), may("--most", "Upper limit", Kind::Value, "2000")]),
    job("pareto", "Pareto of causes", "Quality", "The few causes that make 80 %.", Data::Parts, &[column("Cause column", "defect"), may("--count", "Count column", Kind::Column, ""), SVG_TOO]),
    job("grr", "Gauge R&R", "Gauge", "How much of the spread is the gauge?", Data::Parts, &[need("--part", "Part column", Kind::Column, "part"), need("--operator", "Operator column", Kind::Column, "operator"), need("--value", "Value column", Kind::Column, "diameter"), may("--tolerance", "Tolerance", Kind::Value, "0.2")]),
    job("gauge1", "Type 1 gauge study", "Gauge", "Bias, Cg and Cgk on one reference part.", Data::Parts, &[DIAMETER, need("--reference", "Reference value", Kind::Value, "10"), need("--tolerance", "Tolerance", Kind::Value, "0.2")]),
    job("stability", "Gauge stability", "Gauge", "One master part over time.", Data::Parts, &[DIAMETER, may("--reference", "Reference value", Kind::Value, "10"), SVG_TOO]),
    job("normality", "Normality test", "Compare and test", "Are the values normal?", Data::Parts, &[DIAMETER]),
    job("mean", "Mean with its interval", "Compare and test", "Held against a target.", Data::Parts, &[DIAMETER, may("--target", "Target", Kind::Value, "10")]),
    job("nominal", "Mean or spread against a nominal", "Compare and test", "t and chi-square tests.", Data::Parts, &[DIAMETER, may("--mean", "Nominal mean", Kind::Value, "10"), may("--sd", "Nominal standard deviation", Kind::Value, "")]),
    job("paired", "Before and after, paired", "Compare and test", "The same units twice.", Data::Parts, &[column("Before column", "before"), column("After column", "after")]),
    job("ranks", "Rank tests", "Compare and test", "Mann-Whitney and Kruskal-Wallis.", Data::Parts, &[column("Value column", "diameter"), need("--by", "Group column", Kind::Column, "operator")]),
    job("spreads", "Equal spreads", "Compare and test", "F, Bartlett and Levene.", Data::Parts, &[column("Value column", "diameter"), need("--by", "Group column", Kind::Column, "operator")]),
    job("equivalence", "Equivalence test", "Compare and test", "Two one-sided tests.", Data::Parts, &[DIAMETER, need("--margin", "Margin", Kind::Value, "0.05"), may("--by", "Group column", Kind::Column, "line"), may("--target", "Or a target", Kind::Value, "")]),
    job("anova2", "Two-way ANOVA", "Compare and test", "Two factors, balanced.", Data::Parts, &[column("Value column", "diameter"), need("--by", "Two factor columns", Kind::Columns, "part,operator")]),
    job("counts", "Chi-square and Fisher", "Compare and test", "Do two categories depend on each other?", Data::Parts, &[need("--row", "Row column", Kind::Column, "line"), need("--col", "Column column", Kind::Column, "result")]),
    job("rate", "Fraction defective", "Compare and test", "With exact intervals.", Data::Parts, &[need("--result", "Result column", Kind::Column, "result"), need("--event", "Word that counts", Kind::Value, "fail"), may("--target", "Target share", Kind::Value, "")]),
    job("ab", "A/B test of two rates", "Compare and test", "Two groups, pass or fail.", Data::Parts, &[need("--group", "Group column", Kind::Column, "line"), need("--result", "Result column", Kind::Column, "result"), need("--event", "Word that counts", Kind::Value, "fail")]),
    job("resample", "Bootstrap and randomisation", "Compare and test", "Without assuming a curve.", Data::Parts, &[DIAMETER, may("--by", "Group column", Kind::Column, "")]),
    job("tolerance", "Tolerance interval", "Compare and test", "Covers a share of all parts.", Data::Parts, &[DIAMETER, need("--coverage", "Share covered", Kind::Value, "95%"), need("--confidence", "Confidence", Kind::Value, "95%")]),
    job("power", "Sample size and power", "Plan", "How many are needed?", Data::None, &[need("", "Test", Kind::Choice(&["two", "one"]), "two"), need("--diff", "Difference to find", Kind::Value, "1"), need("--sd", "Standard deviation", Kind::Value, "2")]),
    job("sampling", "Acceptance sampling plan", "Plan", "Accept or reject a lot.", Data::None, &[need("--aql", "AQL", Kind::Value, "1%"), need("--ltpd", "LTPD", Kind::Value, "5%")]),
    job("design", "Design an experiment", "Plan", "Factors with low and high, and the run sheet.", Data::None, &[need("", "Factors", Kind::Words, "speed=100,200 feed=1,3"), need("--goal", "Goal", Kind::Choice(&["screen", "effects", "optimum"]), "effects"), need("--seed", "Seed for the order", Kind::Value, "1"), NEW]),
    job("runsheet", "Full factorial run sheet", "Plan", "Every combination in random order.", Data::None, &[need("", "Factors", Kind::Words, "speed=100,200 feed=1,3"), need("--seed", "Seed for the order", Kind::Value, "1"), may("--replicates", "Replicates", Kind::Value, "2"), NEW]),
    job("effects", "Effects of an experiment", "Model", "Main effects and interactions.", Data::Two, &[column("Result column", "strength"), need("--on", "Factor columns", Kind::Columns, "speed,feed")]),
    job("optimum", "Best settings", "Model", "From a quadratic model.", Data::Three, &[column("Result column", "strength"), need("--on", "Factor columns", Kind::Columns, "speed,feed"), need("--want", "Wanted", Kind::Choice(&["max", "min"]), "max")]),
    job("regress", "Regression", "Model", "One column explained by others.", Data::Three, &[column("Result column", "strength"), need("--on", "Explaining columns", Kind::Columns, "speed,feed")]),
    job("equation", "Fit your own equation", "Model", "Write the curve, such as a*exp(-x/b)+c.", Data::Signal, &[column("x column", "time (s)"), column("y column", "temp (degC)"), need("--equation", "Equation in x", Kind::Value, "a*x+b"), may("--start", "Start values, a=1,b=2", Kind::Value, ""), NEW]),
    job("predict", "Predict from a curve", "Model", "With its prediction interval, also backwards.", Data::Three, &[column("x column", "speed"), column("y column", "strength"), may("--at", "At x", Kind::Value, "160"), may("--reading", "Or read back from y", Kind::Value, "")]),
    job("fitcheck", "Check a fitted curve", "Model", "R squared and residuals against limits.", Data::Three, &[column("x column", "speed"), column("y column", "strength"), may("--model", "Model", Kind::Value, "Parabola")]),
    job("logistic", "Logistic regression", "Model", "Pass or fail from numbers.", Data::Parts, &[column("Result column", "result"), need("--event", "Word that counts", Kind::Value, "fail"), need("--on", "Explaining columns", Kind::Columns, "diameter")]),
    job("life", "Weibull life data", "Reliability", "With units still running.", Data::Parts, &[column("Time column", "hours"), may("--status", "Status column", Kind::Column, "status"), may("--failed", "Word for failed", Kind::Value, "failed"), may("--running", "Word for running", Kind::Value, "running")]),
    job("distfit", "Which distribution fits", "Reliability", "Normal, lognormal, exponential, Weibull.", Data::Parts, &[column("Column", "hours")]),
    job("pca", "Principal components", "Many columns", "Which columns move together.", Data::Parts, &[need("--on", "Columns", Kind::Columns, "diameter,length,before")]),
    job("cluster", "Clusters", "Many columns", "Groups of rows by k-means.", Data::Parts, &[need("--on", "Columns", Kind::Columns, "diameter,length"), may("--k", "Number of groups", Kind::Value, "")]),
    job("t2", "Multivariate control chart", "Many columns", "Several columns at once (T squared).", Data::Parts, &[need("--on", "Columns", Kind::Columns, "diameter,length"), SVG_TOO]),
    job("correlate", "Correlation matrix", "Many columns", "Pearson's r of each pair.", Data::Parts, &[need("", "Columns", Kind::Each, "diameter,length,before")]),
    job("matrix", "Scatter matrix and heat map", "Charts", "Every pair in one picture.", Data::Parts, &[need("--on", "Columns", Kind::Columns, "diameter,length,before"), SVG]),
    job("plot", "Scatter or line chart", "Charts", "One column over another.", Data::Signal, &[column("x column", "time (s)"), column("y column", "force (N)"), may("--line", "Joined by a line", Kind::Switch, "yes"), SVG]),
    job("figure", "Figure for a paper", "Charts", "Points or lines, a title, a second y axis. SVG and PNG.", Data::Signal, &[column("x column", "time (s)"), column("y column", "force (N)"), may("--line", "Joined by a line", Kind::Switch, "yes"), may("--right", "Second y axis, on the right", Kind::Column, "temp (degC)"), TITLE, need("--to", "SVG", Kind::Out("svg"), ""), PNG]),
    job("histchart", "Histogram chart", "Charts", "How the values are spread, with limits. SVG and PNG.", Data::Parts, &[DIAMETER, may("--bins", "Number of bins", Kind::Value, ""), may("--lsl", "Lower limit", Kind::Value, "9.9"), may("--usl", "Upper limit", Kind::Value, "10.1"), TITLE, need("--to", "SVG", Kind::Out("svg"), ""), PNG]),
    job("boxchart", "Box plot chart", "Charts", "One box for each group. SVG and PNG.", Data::Parts, &[DIAMETER, may("--by", "Group column", Kind::Column, "operator"), may("--lsl", "Lower limit", Kind::Value, ""), may("--usl", "Upper limit", Kind::Value, ""), TITLE, need("--to", "SVG", Kind::Out("svg"), ""), PNG]),
    job("multiples", "Small charts by group", "Charts", "The same axes for every group.", Data::Parts, &[column("x column", "length"), column("y column", "diameter"), need("--by", "Group column", Kind::Column, "operator"), SVG]),
    job("probplot", "Normal probability plot", "Charts", "Points on a line are normal.", Data::Parts, &[DIAMETER, SVG]),
    job("acf", "Lag plot and autocorrelation", "Signals", "Does a value follow the one before?", Data::Signal, &[FORCE, SVG]),
    job("xcorr", "Delay between two signals", "Signals", "Cross-correlation.", Data::Signal, &[column("First signal", "force (N)"), column("Second signal", "response (N)")]),
    job("filter", "Filter a signal", "Signals", "Without delay.", Data::Signal, &[FORCE, need("--time", "Time column", Kind::Column, "time (s)"), may("--low-pass", "Low pass, Hz", Kind::Value, "3"), may("--high-pass", "High pass, Hz", Kind::Value, ""), NEW]),
    job("forecast", "Trend, season and forecast", "Signals", "With prediction intervals.", Data::Signal, &[FORCE, need("--season", "Rows in one season", Kind::Value, "20"), need("--ahead", "Rows ahead", Kind::Value, "20"), SVG_TOO]),
    job("drift", "Drift and stuck sensor", "Signals", "Does the reading move or stand?", Data::Signal, &[FORCE, may("--run", "Equal readings that count", Kind::Value, "")]),
    job("smooth", "Smooth a signal", "Signals", "A moving average.", Data::Signal, &[FORCE, need("--average", "Window in rows", Kind::Value, "5"), NEW]),
    job("roll", "Rolling window", "Signals", "Mean, max or spread of the last N rows.", Data::Signal, &[FORCE, need("--window", "Window in rows", Kind::Value, "20"), may("--stat", "Value", Kind::Choice(&["mean", "sum", "min", "max", "median", "std"]), "mean"), NEW]),
    job("peaks", "Peaks: height, width, area", "Signals", "As the peak analyzer of Origin.", Data::Signal, &[column("x column", "time (s)"), column("y column", "force (N)"), may("--min-prominence", "Smallest prominence", Kind::Value, "20"), may("--min-gap", "Smallest distance in x", Kind::Value, ""), may("--valleys", "Valleys instead", Kind::Switch, ""), NEW]),
    job("survival", "Survival (Kaplan-Meier)", "Reliability", "With units still running, two groups compared.", Data::Parts, &[column("Time column", "hours"), may("--status", "Status column", Kind::Column, "status"), may("--failed", "Word for failed", Kind::Value, "failed"), may("--running", "Word for running", Kind::Value, "running"), may("--by", "Group column", Kind::Column, "line")]),
    job("percentile", "Percentiles", "Look", "As Excel's PERCENTILE.INC.", Data::Parts, &[DIAMETER, may("--p", "Percentiles", Kind::Value, "5,50,95")]),
    job("hist", "Histogram with limits", "Look", "Bins and counts outside.", Data::Parts, &[DIAMETER, may("--lsl", "Lower limit", Kind::Value, "9.9"), may("--usl", "Upper limit", Kind::Value, "10.1")]),
    job("box", "Box plot numbers", "Look", "Quartiles and outliers by group.", Data::Parts, &[DIAMETER, may("--by", "Group column", Kind::Column, "operator")]),
    job("outliers", "Outliers", "Clean", "By a named rule.", Data::Parts, &[DIAMETER, may("--rule", "Rule", Kind::Choice(&["iqr", "mad", "z"]), "iqr")]),
    job("missing", "Missing values", "Clean", "Counted and listed.", Data::Parts, &[may("", "Column", Kind::Column, "")]),
    job("dupes", "Repeated rows", "Clean", "Listed.", Data::Parts, &[may("--by", "Columns that make a row the same", Kind::Columns, "part,operator")]),
    job("dictionary", "Data dictionary", "Look", "Every column with unit, range and gaps.", Data::Parts, &[]),
    job("transform", "Transform a skewed column", "Clean", "Box-Cox or Johnson.", Data::Parts, &[column("Column", "hours"), may("--boxcox", "Box-Cox", Kind::Switch, "yes"), may("--johnson", "Johnson", Kind::Switch, ""), NEW]),
    job("pivot", "Pivot table", "Clean", "Long to wide, or a cross table of counts.", Data::Parts, &[need("--rows", "Row columns", Kind::Columns, "part"), need("--cols", "Column column", Kind::Column, "operator"), may("--values", "Value column", Kind::Column, "diameter"), may("--agg", "Value", Kind::Choice(&["", "mean", "sum", "count", "min", "max", "first"]), "mean"), NEW]),
    job("unpivot", "Unpivot", "Clean", "Wide to long.", Data::Parts, &[need("--keep", "Columns to keep", Kind::Columns, "part,operator,trial,serial,line,result,defect,status"), may("--names", "Name of the name column", Kind::Value, ""), NEW]),
];

/// The words of the command for what was entered, `values` in the order of the fields. `out` gives the path of a new file.
pub fn words(job: &Job, file: Option<&str>, values: &[String], out: &dyn Fn(&str) -> String) -> Result<Vec<String>, String> {
    let mut w = vec![job.command.to_string()];
    if job.data != Data::None {
        w.push(file.ok_or("Open a file first, or press Use example")?.to_string());
    }
    for (i, f) in job.fields.iter().enumerate() {
        let v = values.get(i).map_or("", |v| v.trim());
        if let Kind::Out(ending) = f.kind {
            // A chart that is not needed is made as well: it costs nothing to have it.
            w.push(f.flag.to_string());
            w.push(out(ending));
            continue;
        }
        if v.is_empty() {
            if f.needed {
                return Err(format!("Enter {}", f.label));
            }
            continue;
        }
        if f.kind == Kind::Switch {
            w.push(f.flag.to_string());
            continue;
        }
        if !f.flag.is_empty() {
            w.push(f.flag.to_string());
        }
        match f.kind {
            Kind::Each => w.extend(v.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty())),
            Kind::Words => w.extend(v.split_whitespace().map(String::from)),
            _ => w.push(v.to_string()),
        }
    }
    Ok(w)
}

/// What the exit code of the command says.
pub fn said(code: Option<i32>) -> &'static str {
    match code {
        Some(0) => "Done.",
        Some(1) => "Done. Something was found: read the lines below.",
        Some(2) => "Not run.",
        Some(3) => "A limit is crossed.",
        Some(5) => "Not everything was checked.",
        _ => "The command ended early.",
    }
}

/// A spread of numbers from -0.5 to 0.5 that is the same every time.
fn noise(i: usize) -> f64 {
    let n = |a: usize, b: usize| ((i * a + b) % 101) as f64 / 101. - 0.5;
    (n(37, 11) + n(53, 29) + n(71, 5)) / 3.
}

/// The made-up table of an example, as CSV. Empty for a job that reads none.
pub fn example(data: Data) -> String {
    let mut s = String::new();
    match data {
        Data::Parts => {
            s += "part,operator,trial,serial,line,result,defect,status,diameter,length,before,after,hours,defects,inspected\n";
            for i in 0..60usize {
                let (part, operator, trial) = (i / 6, ["Ann", "Bo", "Cy"][(i / 2) % 3], i % 2 + 1);
                let diameter = 10. + (part as f64 - 4.5) * 0.008 + ((i / 2) % 3) as f64 * 0.003 + noise(i) * 0.03;
                let before = diameter + noise(i + 7) * 0.02;
                let wait = (i * 53 + 17) % 97;
                s += &format!("P{:02},{operator},{trial},S{:03},{},{},{},{},{diameter:.4},{:.3},{before:.4},{:.4},{:.1},{},100\n", part + 1, i + 1, if i % 2 == 0 { "A" } else { "B" }, if i % 11 == 3 { "fail" } else { "pass" }, ["scratch", "scratch", "scratch", "dent", "burr", "dent", "crack"][i % 7], if i % 7 == 6 { "running" } else { "failed" }, 50. + diameter * 0.5 + noise(i + 3) * 0.1, before - 0.01 + noise(i + 19) * 0.01, 100. + (wait * wait) as f64 / 8., (i * 7) % 5);
            }
        }
        Data::Signal => {
            s += "time (s),force (N),response (N),temp (degC)\n";
            let force = |i: usize| 100. + 20. * (std::f64::consts::TAU * i as f64 / 20.).sin() + noise(i) * 8.;
            for i in 0..200usize {
                s += &format!("{:.2},{:.3},{:.3},{:.3}\n", i as f64 * 0.05, force(i), force(i.saturating_sub(3)) * 0.8, 20. + 1.5 * i as f64 * 0.05 + noise(i + 41) * 0.2);
            }
        }
        Data::Two => {
            s += "speed,feed,strength\n";
            for i in 0..12usize {
                let (speed, feed) = ([100., 200.][i % 2], [1., 3.][(i / 2) % 2]);
                s += &format!("{speed},{feed},{:.2}\n", 50. + 0.1 * speed + 5. * feed + noise(i) * 4.);
            }
        }
        Data::Three => {
            s += "speed,feed,strength\n";
            for i in 0..18usize {
                let (speed, feed) = ([100., 150., 200.][i % 3], [1., 2., 3.][(i / 3) % 3]);
                let (a, b): (f64, f64) = ((speed - 160.) / 20., feed - 2.);
                s += &format!("{speed},{feed},{:.2}\n", 80. - a * a - 3. * b * b + noise(i) * 2.);
            }
        }
        Data::None => {}
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_job_has_its_words_and_each_command_is_listed_once() {
        for (i, j) in JOBS.iter().enumerate() {
            assert!(JOBS[..i].iter().all(|k| k.command != j.command), "{}", j.command);
            let values: Vec<String> = j.fields.iter().map(|f| f.example.to_string()).collect();
            let w = words(j, Some("t.csv"), &values, &|e| format!("out.{e}")).unwrap_or_else(|e| panic!("{}: {e}", j.command));
            assert_eq!(w[0], j.command);
        }
    }

    /// Each example is read by its command: none is refused. A verdict against the made-up data is fine.
    #[cfg(feature = "sql")]
    #[test]
    fn the_examples_have_their_columns() {
        for j in JOBS.iter().filter(|j| j.data != Data::None) {
            let text = example(j.data);
            let names: Vec<&str> = text.lines().next().unwrap_or_default().split(',').collect();
            for f in j.fields {
                let used: Vec<&str> = match f.kind {
                    Kind::Column | Kind::Columns | Kind::Each => f.example.split(',').filter(|x| !x.is_empty()).collect(),
                    _ => vec![],
                };
                for u in used {
                    assert!(names.contains(&u), "{}: {u} is not a column of the example", j.command);
                }
            }
        }
    }
}
