//! Entropy by Quarter, the command line. With no arguments it prints its name and palette.
//!
//! ```text
//! entropy lists OLD NEW [--key NAME[,NAME2]] [--capitals] [--zeros] [--json] [--excel OUT.xlsx] [--page OUT.html]
//! entropy tables A B --key id[,col2] [--json]
//! entropy runs --a run12/metrics.json [--a ...] --b run14/metrics.csv [--b ...] [--abs-tol X] [--rel-tol X] [--json]   --abs-tol is in the units the values are written in: 5 with values written as % is 5 points, 0.05 with fractions; --rel-tol is a fraction of the value
//! entropy sql "select ..." FILE [FILE ...] [--to OUT.csv|OUT.parquet|OUT.xlsx]
//! entropy flow FILE.flow [--watch] [--history] [--json] [--trust]
//! entropy check FILE [FILE ...] [--sheet NAME] [--allow-changed REASON] [--json]
//! entropy check --learn FILE
//! entropy learn FILE --tell COLUMN [--from A,B] [--test mixed|later|COLUMN] [--kind KIND] [--save X.model] [--c X.h] [--json]
//! entropy tell X.model FILE
//! entropy units FILE.quarter.txt... [--json] [--page OUT.html]
//! entropy control FILE COLUMN [--by COLUMN | --size N] [--json]
//! entropy hist FILE COLUMN [--bins N] [--lsl X] [--usl Y] [--leave-out REASON] [--json]
//! ```
//! The exit code follows the shared table: 0 same, 1 differs, 2 refused, 3 limit crossed, 5 not checked.

use std::path::Path;
use std::process::exit;

use crate::runs::{compare_runs, RunMetrics, RunsOptions};
use crate::tables::TableCompare;
use quarter_engine::process::ProcessRunner;
use quarter_report::usage;
use quarter_shell::describe;

const USAGE: &str = "usage:\n  entropy lists OLD NEW [--key NAME[,NAME2]] [--capitals] [--zeros] [--json] [--excel OUT.xlsx] [--page OUT.html]   compare two Excel or CSV lists. Exit code 0: no difference, 1: differences, 5: no difference, but not everything was compared\n  entropy tables A B --key K[,K2] [--json]\n  entropy runs --a FILE [--a FILE ...] --b FILE [--b FILE ...] [--abs-tol X] [--rel-tol X] [--json]\n  entropy sql \"select ...\" FILE [FILE ...] [--to OUT.csv|OUT.parquet|OUT.xlsx]\n  entropy flow FILE.flow [--watch] [--history] [--json] [--trust]   a pipeline runs commands, or writes over a file that it did not make, only after you said yes in Entropy, or with --trust\n  entropy check FILE [FILE ...] [--sheet NAME] [--allow-changed REASON] [--json]   checks a table against checks.toml in its folder. --sheet reads that sheet of a workbook, or that table of a SQLite file, and not the first one; so do the other commands that answer for one table, such as capability, percentile, hist, grr and report. With --sheet the result and the exit code are for that sheet only, and the result names the sheets that were not checked. With part = \"serial\" in checks.toml the result also lists which parts are good, bad and not checked by that column, with value, limit, how far past it, and that as percent of the band. With part, a part that is not checked, or a missing part column, gives exit code 5 when nothing failed. --allow-changed judges a table that Entropy changed, and the result shows the reason that you type. Exit code 0: passed, 1: failed, 2: could not be read, 5: something was not checked\n  entropy check --learn FILE [--sheet NAME]   creates checks from a good table. It writes learned = true into them, and check says so until you take that line out\n  entropy learn FILE --tell COLUMN [--from A,B] [--test mixed|later|COLUMN] [--kind KIND] [--save X.model] [--c X.h] [--json]\n  entropy tell X.model FILE                predictions for each row, as CSV\n  entropy units FILE.quarter.txt... [--json] [--page OUT.html]   measurements of several units from Voltage: worst unit, spread, capability, yield. Exit code 0: every unit passed, 3: a unit crossed a limit, 5: something was not checked\n  entropy capability FILE COLUMN [--least X] [--most Y] [--by COLUMN | --size N] [--within pooled|rbar|sbar] [--required 1.33] [--index smaller|cpk|ppk] [--leave-out REASON] [--points-stay ROWS --because REASON --who NAME]   Cp, Cpk, Pp, Ppk and PASS, FAIL or Not checked. The smaller of Cpk and Ppk is judged, or with --index the one that the requirement names. Subgroups: a column of words or whole numbers with --by, every N rows with --size, or the columns of a row with --across A,B,C in place of COLUMN. The spread within them is the pooled standard deviation, or with --within the average range (rbar) or the average standard deviation (sbar). Up to 1 empty or n/a cell in 20 readings is counted and named, and the result stays. More of them, or a word such as OVER, NaN, NA, null, None or a dash, are Not checked until --leave-out says why they are left out. Limits not given come from checks.toml. A point beyond 3 sigma on the control chart gives no PASS until a named person says why it stays: --points-stay names exactly these rows or subgroups, such as \"2, 41\", --because says what was checked, and --who says who looked. This is not accepted when a point is too far out, when there are too many, or when the mean or the spread changes during the study. A FAIL stays. Exit code 0: pass, 1: fail, 5: not checked\n  entropy normality FILE COLUMN [--leave-out REASON]   are the values normal (Jarque-Bera): PASS, FAIL or Not checked, with the margin. A cell without a value counts as in capability. Exit code 0: pass, 1: fail, 5: not checked\n  entropy mean FILE COLUMN [--target X] [--leave-out REASON]   mean with its 95 % interval (Student's t), held against a target: PASS when the target is inside, FAIL with how far outside, or Not checked. A cell without a value counts as in capability. The target not given comes from `target =` in checks.toml. Exit code 0: pass, 1: fail, 5: not checked\n  entropy fitcheck FILE XCOLUMN YCOLUMN [--model NAME] [--r2 X] [--residual Y] [--keep]   a curve fitted to y over x (Line unless --model; points far from it are left out unless --keep), held against R² at least X and a residual standard deviation at most Y: PASS, FAIL with how far, or Not checked. Limits not given come from `fit_r2` and `fit_residual` in checks.toml. Exit code 0: pass, 1: fail, 5: not checked\n  entropy study FILE COLUMN --least X --most Y [--target T] [--required 1.33] [--by COLUMN | --size N] [--within pooled|rbar|sbar] [--leave-out REASON] [--points-stay ROWS --because REASON --who NAME] [--curve closest|lognormal|exponential|weibull [--method percentile|zscore]] [--to NEW.html] [--part NAME] [--gauge NAME] [--who NAME] [--json]   the whole capability study of one dimension: is the process stable, are the values normal (Anderson-Darling), Cp, Cpk, Pp and Ppk with 95 % limits, and parts per million seen and expected. --to writes the page with the control charts, the probability plot and the histogram. On paper the charts are side by side. An unstable process gets no PASS. A point beyond 3 sigma that chance can explain gives none until a named person says why it stays, with --points-stay, --because and --who as in capability. Limits not given come from checks.toml. Exit code 0: pass, 1: fail, 5: not checked\n  entropy control FILE COLUMN [--by COLUMN | --size N] [--within pooled|rbar|sbar] [--leave-out REASON] [--first N | --before DATE [--dates COLUMN] | --limits LIMITS.json] [--save-limits NEW.json] [--json]   control chart with run rules: individuals and moving range, or X-bar and range with subgroups (--by, --size, or --across A,B,C in place of COLUMN). With --first, --before or --limits the limits are held: they come from the first N rows, from the rows before a date, or from a file that --save-limits wrote, and the later readings get PASS, FAIL or Not checked. Exit code 0: no point breaks a run rule, 1: some do, 5: not checked\n  entropy hist FILE COLUMN [--bins N] [--lsl X] [--usl Y] [--leave-out REASON] [--json]   histogram of one column of numbers: Freedman-Diaconis bins unless --bins is given, counts outside the limits, Cp and Cpk with both. With a limit, a cell without a value counts as in capability. Exit code 0: nothing outside a limit, 3: values outside a limit, 5: cells were not read\n  entropy box FILE COLUMN [--by COLUMN] [--json]   box plot of one column of numbers, one box for each group of --by: median, quartiles (type 7), whiskers to 1.5 x IQR (Tukey's fences), outliers and n. Exit code 0: every cell is in a box, 5: cells were left out or the file was not read whole\n  entropy bars FILE CATEGORY [--mean COLUMN] [--sort largest|smallest|name|file] [--json]   bar chart of the rows of each category, or of the mean of a column of numbers in each with its count. Exit code 0: every row is in a bar, 5: rows were left out or the file was not read whole\n  entropy yield FILE --serial COLUMN --result COLUMN [--reason COLUMN] [--by COLUMN | --week DATECOLUMN] [--time COLUMN] [--other PERCENT]   first pass and final yield, a retest counts once; --by is a station or shift, --week the ISO week (2026-W51) of the first test, from dates written year first. Exit code 5: some rows were not counted\n  entropy percentile FILE COLUMN [--p 5,25,50,75,95]   percentiles of one column by type 7 (linear interpolation between the closest ranks, as R, NumPy and Excel's PERCENTILE.INC), with the definition. Exit code 0: the whole column was read, 5: cells were left out or not read\n  entropy correlate FILE COLUMN COLUMN [COLUMN ...]   sample covariance and Pearson's r of the columns as matrices, from the rows where every column has a number. Exit code 0: every row used, 5: rows were left out, a column does not vary, or the file was not read whole\n  entropy outliers FILE COLUMN [--rule iqr|mad|z] [--k X] [--to NEW.csv [--keep]]   outliers of a column by a named rule (IQR fences by default); --to writes a new table without them, with --keep all rows with a flag column. Exit code 0: none, or the new table was written; 1: some, nothing changed; 5: not everything was judged\n  entropy missing FILE [COLUMN[,COLUMN]] [--drop | --fill mean|median|previous|next|VALUE] [--flag] [--to NEW.csv]   missing values: counted and listed; dropped, filled or flagged into a new table\n  entropy dupes FILE [--by COLUMN[,COLUMN]] [--keep first|last|none] [--to NEW.csv]   repeated rows, listed; a new table without them\n  entropy types FILE [--day-first COLUMN] [--month-first COLUMN] [--decimal-comma COLUMN] [--decimal-point COLUMN] [--to NEW.csv]   each column read as numbers, dates or text and written plainly; a day or month order, or a decimal sign, that cannot be told is asked, never guessed\n  entropy roll FILE COLUMN [--window N [--stat mean|sum|min|max|median|std] [--min-periods M] [--center]] [--lag K[,K2]] [--diff K[,K2]] --to NEW.csv   rolling windows and lagged columns as new columns (pandas definitions)\n  entropy smooth FILE COLUMN (--average N [--center] | --alpha A | --span N) --to NEW.csv   a moving average or an exponential smoothing as a new column\n  entropy pareto FILE CAUSECOLUMN [--count COLUMN] [--top N] [--svg NEW.svg]   causes by count with the cumulative share and the few that make 80 %; --svg draws the chart\n  entropy drift FILE COLUMN [--run N]   a drift (a straight line that moves more than twice the noise, p under 0.01) or a stuck sensor (N equal readings in a row, 10 by default). Exit code 0: neither, 1: found, 5: not judged\n  entropy pivot FILE --rows COLUMN[,COLUMN] --cols COLUMN [--values COLUMN [--agg sum|mean|count|min|max|first]] --to NEW.csv   long to wide, or a cross-tab of counts; a cell such as null or a dash is written in its place, and a count says how many it did not count\n  entropy steps FILE.steps DATA.csv|FOLDER [--to NEW.csv|NEWFOLDER]   runs saved cleaning steps on a table: keep or drop rows, drop and rename columns, convert, add a column, join, group. Says what each step did with how many rows. A step that no longer applies stops the run and nothing is written (exit code 5)\n  entropy peaks FILE XCOLUMN YCOLUMN [--min-prominence P] [--min-gap D] [--valleys] [--to NEW.csv]   peaks of a signal with prominence, width at half height and area\n  entropy survival FILE TIMECOLUMN [--status COLUMN --failed WORD --running WORD] [--by GROUP]   Kaplan-Meier survival with intervals, median life, and the log-rank test of two groups\n  entropy equation FILE XCOLUMN YCOLUMN --equation \"a*exp(-x/b)+c\" [--start a=1,b=2,c=0] [--to NEW.csv]   fits an equation that you write, with the 95 % interval of each number\n  entropy unpivot FILE --keep COLUMN[,COLUMN] [--names NAME] [--values NAME] --to NEW.csv   wide to long; an empty cell gives no row, a cell such as null or a dash does\n  entropy stack FILE FILE [FILE ...] (or a FOLDER) [--source-column NAME] --to NEW.csv   tables with the same columns, one below the other; columns matched by name, a missing, extra or differently typed column is said, a column says which file each row came from. Exit code 5: the tables were not alike\n  entropy columns FILE [--rename OLD=NEW]... [--order A,B,C] [--drop A,B] [--relabel] --to NEW.csv   rename, reorder and drop columns; a unit at the end of a name stays with it\n  entropy text FILE COLUMN [--trim] [--case lower|upper|title] [--replace PATTERN [--with TEXT]] [--extract PATTERN] [--split SIGN --into A,B] --to NEW.csv   clean a text column: trim, case, a pattern replaced, a part extracted or split into columns\n  entropy time FILE COLUMN [--day-first | --month-first] [--cut minute|hour|day|month] [--parts year,month,day,hour,minute,second,weekday,dayofyear,week] --to NEW.csv   dates and times read, cut and taken apart as new columns; no time zone or daylight saving is assumed unless the times carry a zone\n  entropy align FILE_A FILE_B --time COLUMN [--time-b COLUMN] [--every STEP [--bin mean|first|last]] [--fill previous|linear] --to NEW.csv   two series lined up in time; gaps stay blank unless --fill; says how many rows had no partner\n  entropy transform FILE COLUMN (--log e|10|2 | --power P | --boxcox [--lambda L] | --johnson) --to NEW.csv   a skewed column as a new column; Box-Cox with the exponent by maximum likelihood, Johnson with the curve that is the most normal; zero and negative values are refused by Box-Cox and the logarithm\n  entropy convert FILE COLUMN --unit UNIT [--from UNIT] --to NEW.csv   a column in another unit (the unit is the one at the end of its name); the name gets the new unit\n  entropy paired FILE BEFORE AFTER [--level 0.95]   or: entropy paired FILE --unit COLUMN --when COLUMN --value COLUMN [--before NAME --after NAME]   paired comparison (same unit before and after): mean difference (after minus before), confidence interval, t, p, number of pairs; a row with one side missing is not a pair, and is counted. Exit code 0: answered, 5: not checked or rows left out\n  entropy spreads FILE VALUECOLUMN --by COLUMN   test that spreads are equal: F (two groups only), Bartlett and Levene (median version). Exit code 0: Levene finds no difference, 1: spreads differ, 5: not checked\n  entropy tolerance FILE COLUMN --coverage P --confidence C [--side two|upper|lower]   normal tolerance interval; says its method. Exit code 0, 5: not checked\n  entropy gauge1 FILE COLUMN --reference X --tolerance T [--share 20] [--sigmas 6] [--limit 1.33] [--resolution R]   type 1 gauge study: bias with its t test, Cg and Cgk. Exit code 0: pass, 1: fail, 5: not checked\n  entropy attribute FILE --chart p|np|c|u --count COLUMN [--size COLUMN | --n N]   attribute control chart with 3-sigma limits. Exit code 0: no point outside, 1: points outside, 2: bad input, 5: not checked\n  entropy grr FILE --part COLUMN --operator COLUMN --value COLUMN [--tolerance T] [--sigmas 6] [--judge larger|tolerance|study] [--operators-min N] [--parts-min N] [--trials-min N] [--to NEW.html|NEW.xlsx] | FILE --part COLUMN [--readings A1,A2,B1,B2] with one column for each operator and trial   gauge R&R (crossed, ANOVA, balanced), as text, a page or a workbook, with a verdict on the larger of the two percentages, or on the one that --judge names. With fewer operators, parts or trials than asked for: Not checked. Exit code 0: pass, 1: fail, 5: not decided or not checked\n  entropy chart FILE COLUMN --type s --by GROUP   or   --type ewma|cusum|zone [--target X] [--sigma S] [--lambda 0.2] [--l 3] [--k 0.5] [--h 5] [--svg NEW.svg]   S chart of subgroup standard deviations (B3, B4 limits), EWMA, tabular CUSUM, and Jaehn's zone chart (0, 2, 4, 8); target and sigma not given are taken from the values and said so. Exit code 0: no signal, 1: signals, 5: not checked\n  entropy counts FILE --row COLUMN --col COLUMN [--count COLUMN]   chi-square test of a table of counts; when an expected count is small it says that chi-square does not hold and gives Fisher's exact test. Exit code 0: no dependence shown, 1: shown, 5: not checked\n  entropy rate FILE (--result COLUMN --event WORD | --defects COLUMN --size COLUMN) [--target P] [--level 0.95]   a fraction defective with its Wilson and exact intervals, and an exact test against a target share\n  entropy ab FILE --group COLUMN (--result COLUMN --event WORD | --defects COLUMN --size COLUMN) [--level 0.95]   A/B test of two rates: the difference with its interval (Newcombe), the z test or Fisher's exact test, and what would be missed. No difference shown is not the same as the same\n  entropy nominal FILE COLUMN [--mean X] [--sd S] [--level 0.95]   one process against a nominal mean (t test and interval) or spread (chi-square test and interval)\n  entropy linearity FILE --reference COLUMN --value COLUMN [--variation V]   bias at each reference value with its t test, and the line of bias over the reference (linearity) with its slope test\n  entropy stability FILE COLUMN [--time COLUMN] [--reference X] [--svg NEW.svg]   readings of one master part over time: control chart with run rules, trend, runs about the median, and bias against a reference. Exit code 0: stable, 1: not stable, 5: not checked\n  entropy agreement FILE --item COLUMN --appraiser COLUMN --rating COLUMN [--standard COLUMN]   attribute agreement within each appraiser, between them and against a known standard, with kappa. Without a standard, agreement is not correctness, and it says so\n  entropy uncertainty BUDGET.csv [--level 0.95] [--readings FILE --column COLUMN [--sensitivity C]]   measurement uncertainty: type A and B sources (columns source, type, value, distribution, n, sensitivity, df, k), combined with their sensitivity coefficients, effective degrees of freedom, coverage factor, expanded uncertainty and the share of each source\n  entropy rty FILE --step COLUMN --serial COLUMN --result COLUMN   rolled throughput yield: the first pass yields of the steps multiplied. The rows must be in the order of testing (not checked)\n  entropy runsheet NAME=LEVEL,LEVEL [NAME=..] --seed N [--replicates N] --to NEW.csv   full factorial run sheet in random order\n  entropy sample FILE --n N --seed N --to NEW.csv   random sample of rows without replacement\n  entropy equivalence FILE COLUMN --margin D (--by GROUP | --target X)   two one-sided t tests at 5 %. Exit code 0: equivalent, 1: not shown, 5: not checked\n  entropy xcorr FILE XCOLUMN YCOLUMN [--max-lag K]   cross-correlation of two signals and the delay\n  entropy acf FILE COLUMN --svg NEW.svg [--max-lag K]   lag plot and autocorrelation plot\n  entropy probplot FILE COLUMN --svg NEW.svg   normal probability plot\n  entropy ranks FILE VALUECOLUMN --by GROUP | FILE --friedman A,B,C | FILE --sign BEFORE,AFTER   rank tests: Mann-Whitney for two groups (exact for fewer than 50 values each without equal ones), Kruskal-Wallis for more. Exit code 0: no difference shown, 1: shown, 5: not checked\n  entropy runchart FILE COLUMN [--time COLUMN] [--svg NEW.svg]   run chart with runs tests. Exit code 0: no pattern, 1: pattern, 5: not checked\n  entropy levels FILE COLUMN [--merge-under N [--into NAME]] [--order A,B,C] [--to NEW.csv]   levels of a category column: counted, ordered, rare ones merged\n  entropy sampling --aql 1% --ltpd 5% [--alpha 5%] [--beta 10%] [--inspected N --found D]   single sampling plan, accept or reject\n  entropy regress FILE YCOLUMN --on X1[,X2,...]   regression on several columns: coefficients, standard errors, t, p, 95 % intervals, R squared, F. Exit code 0: fitted, 5: not checked\n  entropy predict FILE XCOLUMN YCOLUMN [--model line|parabola|cubic|log] (--at X | --reading Y)   a value from a fitted curve, or the curve run backwards, with its 95 % prediction interval. Exit code 0: both ends known, 5: not checked\n  entropy plot FILE [XCOLUMN] YCOLUMN --svg NEW.svg [--line]   scatter or line picture of a column over another, or over the row number. Exit code 0: every row drawn, 5: not every row\n  entropy dictionary FILE [--keep OLD.csv] [--to NEW.csv]   data dictionary: each column with its unit, kind, gaps, range, examples and your description\n  entropy power (one|two) --diff D --sd S | proportions --p1 P --p2 P [--alpha 5%] [--power 80%] [--n N]   sample size for a two-sided test, or the power of n. Exit code 0: answered, 5: more than 10 million needed\n  entropy anova2 FILE VALUECOLUMN --by A,B   two-way ANOVA of a balanced table with variance components. Exit code 0: no difference shown, 1: shown, 5: not checked\n  entropy life FILE TIMECOLUMN [--status COLUMN --failed WORD --running WORD] [--b 10] [--at TIME]   Weibull life data with units still running. Exit code 0: fitted, 5: not checked\n  entropy logistic FILE RESULTCOLUMN --event WORD --on X1[,X2,...] [--at V1[,V2,...]]   logistic regression for pass or fail: coefficients, odds ratios, p values, chance at a point. Exit code 0: fitted, 5: not checked\n  entropy distfit FILE COLUMN [--seed N]   which distribution fits: normal, lognormal, exponential, Weibull by AIC, with a bootstrap test. Exit code 0: one is not rejected, 1: none fits, 5: not checked\n  entropy resample FILE COLUMN [--stat mean|median|sd] [--level 95%] [--by GROUP] [--seed N]   bootstrap interval, or with --by a randomisation test of two groups. Exit code 0: answered or no difference shown, 1: difference shown, 5: not checked\n  entropy t2 FILE --on A,B[,C...] [--by SUBGROUP] [--alpha 0.27%] [--svg NEW.svg]   multivariate control chart (T squared). Exit code 0: no point above the limit, 1: some are, 5: not checked\n  entropy nonnormal FILE COLUMN [--least X] [--most Y] [--dist normal|lognormal|exponential|weibull] [--method percentile|zscore] [--required 1.33] [--seed N]   capability by the percentiles or the Z-scores of a fitted curve. Exit code 0: pass, 1: fail, 5: not checked\n  entropy plans single N,C | double N1,C1,R1,N2,C2 | multiple N,A,R/N,A,R | skiplot N,C,I,F | (double|sequential) --aql 1% --ltpd 5% [--at 1%,2%] [--svg NEW.svg] [--found D[,D2] [--inspected N [--which I,J]]]   sampling plans and their OC curve. Exit code 0: answered or accept, 1: reject, 5: no decision or not checked\n  entropy design NAME=LOW,HIGH NAME=LOW,HIGH [...] --goal screen|effects|optimum [--type factorial|fraction|composite|box-behnken] [--center N] [--replicates N] --seed N --to NEW.csv   choose a designed experiment and write its run sheet\n  entropy effects FILE YCOLUMN --on A,B[,C...] [--confirm NEWRUNS.csv]   effects and interactions of a two-level experiment, and new runs against the model. Exit code 0: answered, 1: a new run is outside, 5: not checked\n  entropy optimum FILE YCOLUMN --on A[,B...] --want max|min   best settings from a quadratic model. Exit code 0: answered, 5: not checked\n  entropy filter FILE COLUMN (--time COLUMN | --rate R) (--low-pass F | --high-pass F | --band-pass F1,F2) --to NEW.csv   filter a signal without delay. Exit code 0: written, 5: not checked\n  entropy pca FILE --on A,B[,C...] [--raw] [--to NEW.csv]   principal components\n  entropy cluster FILE --on A,B[,C...] [--k N] [--raw] [--seed N] [--to NEW.csv]   groups of rows by k-means with their silhouette. Exit code 0: answered, 5: not checked\n  entropy forecast FILE COLUMN --season N --ahead N [--time COLUMN] [--svg NEW.svg]   trend, season and forecast with 95 % prediction intervals. Exit code 0: answered, 5: not checked\n  entropy multiples FILE [XCOLUMN] YCOLUMN --by GROUP --svg NEW.svg [--line]   one small chart for each group, all with the same axes. Exit code 0: every row drawn, 5: not every row\n  entropy matrix FILE --on A,B[,C...] --svg NEW.svg   scatter matrix and heat map of correlations. Exit code 0: every row drawn, 5: not every row\n  entropy machine FILE COLUMN [--least X] [--most Y] [--by STATE] [--required 1.67]   machine performance Cm and Cmk, for each state of the machine and all together. Exit code 0: pass, 1: fail, 5: not checked\n  entropy subsets FILE YCOLUMN --on X1,X2[,...]   best subsets for a regression: which columns to keep, by adjusted and predicted R squared, Cp and BIC. Exit code 0: answered, 5: not checked\n  entropy grrx FILE --value COLUMN --part COLUMN --by OPERATOR[,GAUGE[,LAB]] [--nested] [--tolerance T] [--sigmas 6]   gauge R&R with more factors, or nested for destructive tests, with shares of the variance that add up to 100 %. Exit code 0: pass, 1: fail, 5: your decision or not checked\n  entropy emp FILE --value COLUMN --part COLUMN --operator COLUMN [--tolerance T] [--increment X]   the gauge as a monitor of the process (Wheeler): probable error, intraclass correlation and class. Exit code 0: answered, 5: not checked\n  entropy checkstd RECORD.csv --add VALUE --standard NAME --at DATE --by WHO | --baseline N [--standard NAME] [--svg NEW.svg]   record of a check standard, and its chart: jumps by 3 sigma and drift by EWMA against the first N readings. Exit code 0: added or in control, 1: out of control, 5: not checked\n  entropy caldue REGISTER.csv [--on DATE] [--soon 30]   gauges overdue and due for calibration, from the columns gauge, last and every (12 months, 90 days). Exit code 0: none overdue, 1: some are, 5: not checked\n  entropy calimpact LOG.csv --gauge NAME --good DATE --found DATE --error E   the readings that a gauge found out of tolerance may have decided wrongly. Exit code 0: no accepted part changes, 1: some may, 5: not checked\n  entropy multivari FILE VALUECOLUMN --by PIECE,TIME[,MACHINE] --svg NEW.svg   multi-vari chart: does the variation lie inside the pieces, between them or between the times. Exit code 0: every row drawn, 5: not every row, or one reading a piece\n  entropy fishbone CAUSES.csv --effect WORDS --svg NEW.svg   cause-and-effect diagram from the columns category, cause and why. Exit code 0: drawn, 5: not checked\n  entropy track RUNS.jsonl --add [--name WORDS] [--set NAME=VALUE ...] [--result NAME=NUMBER ...] [--file FILE ...] [--note WORDS] | [--where NAME<VALUE ...] [--sort NAME [--down]] [--to NEW.csv] | --files RUN   record of runs: add one, search and sort them, or see whether the files of a run are still the same. Exit code 0: answered, 1: a file changed, 5: not checked\n  entropy sweep RUNS.jsonl NAME=V1,V2[,...] [NAME=...] [--name WORDS] [--to NEW.csv] -- PROGRAM ARGUMENT ...   runs a program for every combination of settings ({NAME} in an argument is replaced), and puts the results it prints as NAME=NUMBER into the record and one table. Exit code 0: every run gave its results, 5: not every one\n  entropy flatten FILE.json|FILE.jsonl|FILE.xml [--rows PATH] [--join PATH[,PATH]] --to NEW.csv   nested JSON or XML as a flat table: an object in an object becomes a column a.b, each entry of a list a row; null in the file is written as null\n  entropy fetch URL [--rows PATH] [--join PATH] [--table N] [--token-env NAME] --to NEW.csv   JSON, XML or CSV of a public API, or a table of a web page, as a table. Exit code 0: whole, 5: there are more pages, or it may be cut\n  entropy testfile FILE.tdms|FILE.stdf [--group NAME] --to NEW.csv   a file of a test system as a table: TDMS (LabVIEW) and STDF V4 (chip testers). A reading that went wrong is written as null. Exit code 0: read whole, 5: something is missing or was not read\n  entropy ask NAME [--to NEW.csv] | --save NAME \"select ...\" FILE [FILE ...] [--about WORDS] | --list | --drop NAME [--book questions.toml]   questions that are kept in a text file and asked again\n  entropy put \"select ...\" FILE [FILE ...] --into BASE.sqlite|postgres://you@host/database --table NAME [--append | --replace]   writes an answer into a table of a SQLite file or a Postgres server, all rows or none\n  entropy models FILE --tell COLUMN [--from A,B] [--test mixed|later|COLUMN] [--to PREDICTIONS.csv]   every kind of model in one table: correct, precision, recall and F1, or mean error, RMSE, largest error and R squared, all on rows that the model never saw\n  entropy tune FILE --tell COLUMN --kind line|tree|forest|boosted SETTING=V1,V2 [...] [--from A,B] [--test mixed|COLUMN] [--save X.model]   settings of a model tried on five folds, with a score on rows that the choice was not made on\n  entropy picture CHART.svg --to NEW.png [--width MM] [--dpi 300]   a chart that was written as SVG, as a PNG in its real size for a document\n  entropy figure FILE X Y[,Y2] --to NEW.svg|NEW.pdf|NEW.png [--error COLUMN | --mean sd|se|ci] [--line] [--fit] [--right COLUMN] [--png NEW.png] [--title WORDS] [--xlabel WORDS] [--ylabel WORDS] [--width 85] [--height 60] [--dpi 300]   a figure for a paper: axes with ticks, error bars, a second y axis, a size in millimetres. Exit code 0: every row drawn, 5: not every row\n  entropy histchart FILE COLUMN --to NEW.svg|NEW.pdf|NEW.png [--png NEW.png] [--bins N] [--lsl X] [--usl Y] [--title WORDS] [--xlabel WORDS] [--ylabel WORDS] [--width 85] [--height 60] [--dpi 300]   a histogram as a chart, with the bins of entropy hist and the limits as dashed lines. Exit code 0: every cell drawn, 5: not every cell\n  entropy boxchart FILE COLUMN --to NEW.svg|NEW.pdf|NEW.png [--png NEW.png] [--by GROUPCOLUMN] [--lsl X] [--usl Y] [--title WORDS] [--xlabel WORDS] [--ylabel WORDS] [--width 85] [--height 60] [--dpi 300]   box plots as a chart, one for each group. Exit code 0: every row drawn, 5: not every row\n  entropy dashboard DASH.toml --to PAGE.html [--watch]   numbers, tables and charts from questions over files, as one page that others open; with --watch it is written again when a file changes. Exit code 0: every tile is fine, 5: one is outside of its limits or not checked\n  entropy serve DASH.toml [--lan] [--port N]   the same dashboard live in a browser, for you or with --lan for colleagues in your network, who need the address with its key and can only read\n  entropy write TEXT.md --to REPORT.html|REPORT.md [--watch]   a report whose sentences are made from the data: questions, ifs, tables and charts stand in the text, and the report is made again when the data change\n  entropy assume FILE Y --for mean | --for groups --by COLUMN | --for regression --on X1[,X2]   whether what a method takes for granted holds: normal, equal spread, straight, rows that do not follow one another, no row that carries the answer. Exit code 0: no sign against any, 1: one does not hold, 5: not checked\n  entropy arima FILE COLUMN (--order P,D,Q | --difference D) [--ahead N] [--time COLUMN] [--svg NEW.svg]   an ARIMA model by exact maximum likelihood with autocorrelations, partial autocorrelations and a forecast. Exit code 0: answered, 5: the model does not describe the series, or not checked\n  entropy capa RECORD.toml [--on DATE] [--to PAGE.html] | --new RECORD.toml   a complaint through its 8D or CAPA steps: what is done, open or late, with the proof of the fix asked of the data. Exit code 0: every step is done, 1: something is late or wrong, 5: something is open\n  entropy testplan PLAN.toml [--to PAGE.html] | --revise WHY --by WHO | --new PLAN.toml   a test plan, protocol or work instruction: every requirement tested, no limit looser than its requirement, and revisions with what changed. Exit code 0: whole, 1: against itself, 5: something is open\n  entropy testruns FOLDER --to PAGE.html [--columns A,B] [--least X] [--most Y] [--order name|changed]   a folder of test runs (tables, TDMS, STDF) on one page: the spread of each run, limits, and whether the runs drift. Exit code 0: neither, 1: a drift or a run outside of the limits, 5: not checked\n  entropy notebook FILE.ipynb (--to NEW.ipynb | --check) [--python PROGRAM] [--limit SECONDS]   runs a notebook from top to bottom in a new Python, with your rights; --check holds what it shows against the outputs in the file. Exit code 0: it ran (and shows the same), 1: a cell failed or shows something else, 5: nothing to hold it against\n  entropy pins --write NEW.txt | --check PINS.txt [--python PROGRAM]   the versions of Python and of every package, kept so that a result can be repeated, and held against what is here. Exit code 0: the same, 1: something differs, 5: not checked\n  entropy versions FILE | FILE --save WORDS | FILE --back N | FILE --copy N --to NEW   versions of an analysis file: saved, listed, copied out or put back. What stands there now is saved first\n  entropy report FILE --to NEW.html|NEW.xlsx [--columns A,B] [--fit X,Y [--model Line]] [--title WORDS]   a report of a table: what each column holds, a fit, the checks of the file, how each number was made, the SHA-256 and the command that makes it again. Exit code 0: made, 1: a check does not hold, 5: something was not checked\n  entropy papers LIBRARY.bib [--find WORDS] | --add NEW.bib | --cite TEXT.md --to NEW.md [--style number|name]   a library of papers in BibTeX: searched, added to without doubles, and cited in a text ([@key]) with the list of references. Exit code 0: answered, 5: an entry is not whole\n  entropy derive \"select ...\" FILE [FILE ...] --to NEW.csv   an answer as a table, with the question and the SHA-256 of its files beside it\n  entropy origin TABLE.csv [--row N --column NAME]   where a number came from: every question and file down to those that nobody made here, each held against its SHA-256 and asked again. Exit code 0: all of it comes out again, 1: something changed, 5: nothing says where it came from\n  entropy catalog CATALOG.toml [--find WORDS] | --add FILE --name NAME --about WORDS --owner WHO [--tags A,B] | --check | --renew NAME | --drop NAME   the data sets of a team in one text file: what each is, whose, its columns, and whether it is still as it was entered. Exit code 0: answered, 1: a data set changed or is gone, 5: not checked";

/// What Entropy changed in a table that is read here, said before the answer. In JSON it goes to the second output, so that the
/// answer stays JSON.
fn say_notes(file: &str, json: bool) {
    for l in crate::tidy::notes_raw(Path::new(file)) {
        let line = format!("note: {file} was changed or made by Entropy: {}", crate::tidy::note_words(&l));
        if json { eprintln!("{line}") } else { println!("{line}") }
    }
}

/// Says which sheet of a workbook or table of a database an answer is of, when the file has more. On stderr, so that JSON and
/// tables stay whole.
pub(crate) fn say_table(file: &str, s: &crate::sheet::Sheet) {
    if let Some(w) = s.table_words() {
        eprintln!("note: {file}: {w}.");
    }
    // What a workbook shows in Excel in another way than it is counted here.
    for n in s.notes.iter().filter(|n| n.contains(crate::lists::HIDDEN) || n.ends_with(crate::lists::IN_PERCENT)) {
        eprintln!("note: {file}: {n}");
    }
}

/// [`crate::rules::read`] for a command that reads one table: of a file with several, it says which.
pub(crate) fn read_said(file: &str, at: &Path) -> Result<crate::sheet::Sheet, String> {
    crate::rules::read_table(at, sheet_asked()).map(chosen).inspect(|s| say_table(file, s))
}

/// [`read_said`] for a command that judges a column or describes it. None: the file may not be whole, or Entropy changed it, and that was
/// said (exit 5).
pub(crate) fn read_judged(file: &str, at: &Path) -> Option<crate::sheet::Sheet> {
    match read_said(file, at) {
        Ok(s) => Some(s),
        // A table of mostly words (a unit name, a before/after word and a number) is not one that the reader of measurements
        // takes. The reader of lists does, and it does not see a file that was cut inside its last cell: so the end is held here.
        Err(e) if e.contains("no table with numbers") && !matches!(at.extension().and_then(|x| x.to_str()).map(str::to_lowercase).as_deref(), Some("xlsx" | "xlsm" | "xls" | "ods" | "parquet" | "db" | "sqlite")) => {
            let bytes = quarter_report::read_file(at, crate::LARGEST_FILE).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
            let s = crate::lists::read_any(file, &bytes).unwrap_or_else(|_| fail(&format!("{file}: {e}")));
            if bytes.starts_with(b"#") {
                println!("Not checked: this table starts with a note, and may have been changed by Entropy. Judge the original file.");
                return None;
            }
            if !quarter_report::ends_its_line(&bytes) {
                println!("Not checked: the file ends without a line end, so its last cell may be cut. To fix it, add a line end at the end of the file, or export it again.");
                return None;
            }
            Some(s)
        }
        Err(e) => fail(&format!("{file}: {e}")),
    }
}

/// The name after --sheet, for the command that runs.
static SHEET: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// The commands that open a table through [`read_said`], or as `check` and `report` do. The others refuse --sheet.
const WITH_SHEET: [&str; 71] = [
    "check", "learn", "tell", "capability", "normality", "mean", "fitcheck", "study", "control", "hist", "box", "bars", "yield", "percentile", "correlate", "paired", "spreads", "tolerance", "gauge1", "attribute",
    "grr", "chart", "counts", "rate", "ab", "nominal", "linearity", "stability", "agreement", "uncertainty", "acf", "equivalence", "probplot", "ranks", "runchart", "regress", "predict", "plot", "dictionary", "anova2",
    "life", "logistic", "distfit", "resample", "t2", "nonnormal", "effects", "optimum", "filter", "pca", "cluster", "forecast", "multiples", "matrix", "machine", "subsets", "grrx", "emp", "multivari", "models", "tune",
    "figure", "histchart", "boxchart", "assume", "arima", "report", "xcorr", "peaks", "survival", "equation",
];

/// The sheet of a workbook or table of a database that a person asked for. Empty: the first one.
pub(crate) fn sheet_asked() -> &'static str {
    SHEET.get().map_or("", String::as_str)
}

/// A table that was read by the name after --sheet says so.
pub(crate) fn chosen(mut s: crate::sheet::Sheet) -> crate::sheet::Sheet {
    s.chosen = !sheet_asked().is_empty();
    s
}

/// Takes --sheet NAME out of the arguments of a command that opens a table.
fn take_sheet(mut args: Vec<String>) -> Vec<String> {
    if !args.first().is_some_and(|c| WITH_SHEET.contains(&c.as_str())) {
        return args;
    }
    while let Some(i) = args.iter().position(|a| a == "--sheet") {
        let name = args.get(i + 1).filter(|n| !n.is_empty() && !n.starts_with("--")).cloned().unwrap_or_else(|| fail("--sheet needs the name of a sheet"));
        if SHEET.set(name).is_err() {
            fail("--sheet was given twice, and a command reads one sheet");
        }
        args.drain(i..i + 2);
    }
    args
}

/// A column that is not in the table that was read, and the sheets of the file that have it.
pub(crate) fn no_column(s: &crate::sheet::Sheet, file: &str, want: &str) -> ! {
    let mut say = format!("{file} has no column {want}");
    if !s.others.is_empty() {
        say += &format!(" in \"{}\"", s.table);
        let on = crate::rules::sheets_with(Path::new(file), s, want);
        if let Some(first) = on.first() {
            say += &format!(". It is in {}: add --sheet \"{first}\"", on.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", "));
            fail(&say);
        }
    }
    let heads: Vec<String> = s.columns.iter().take(20).map(|c| s.heading(c)).collect();
    fail(&format!("{say}.{} The columns are: {}{}", crate::rules::like(s, want), heads.join(", "), if s.columns.len() > heads.len() { " and more" } else { "" }))
}

/// The compare engine reads one sheet of a workbook and does not say which.
fn say_sheets(file: &str) {
    let ext = Path::new(file).extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if !matches!(ext.as_str(), "xlsx" | "xlsm") {
        return;
    }
    // A workbook that cannot be read here is for the engine to refuse.
    let Ok(b) = crate::workbook::Book::open(Path::new(file)) else { return };
    let all = crate::rules::other_sheets(&b, "");
    if all.len() > 1 {
        eprintln!("note: {file} has {} sheets, and this compares only one of them. entropy lists compares every sheet.", all.len());
    }
}

/// The words of this run, for the line that says which of them is wrong.
static ASKED: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();

fn typed() -> &'static [String] {
    ASKED.get().map_or(&[], Vec::as_slice)
}

pub(crate) fn fail(msg: &str) -> ! {
    // A usage alone does not say what is wrong, so that comes before it.
    if msg.starts_with("usage: entropy ") {
        eprintln!("{}\n{msg}", usage::reason(msg, "entropy", typed()));
    } else {
        eprintln!("entropy: {msg}");
    }
    exit(2)
}

/// A wrong or a missing argument: one line that says which, and the usage of that command. The whole help pushed that line out of the terminal.
fn wrong() -> ! {
    eprint!("{}", usage::wrong(USAGE, "entropy", typed()));
    exit(2)
}

/// The place of a column by its heading or its name, in any case, for every command that takes a column name: see `Sheet::column`. A name
/// that fits two columns is refused with both. A name that stands twice in the
/// table is refused, with the reason: the reader renames the later column (`x` becomes `x 2`), and a command that used the first
/// in silence would answer for a column that nobody chose. A table with a repeated name that nobody asks for stays readable.
pub(crate) fn column_at(s: &crate::sheet::Sheet, file: &str, want: &str) -> usize {
    let i = s.column(want).unwrap_or_else(|why| fail(&format!("{file}: {why}"))).unwrap_or_else(|| no_column(s, file, want));
    if let Some(why) = s.clash(i) {
        fail(&format!("{file}: {why}"));
    }
    i
}

fn tables(args: &[String]) -> i32 {
    let mut files = Vec::new();
    let mut key = Vec::new();
    let mut json = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--key" => key = it.next().unwrap_or_else(|| fail("--key needs a value")).split(',').map(str::to_string).collect(),
            "--json" => json = true,
            "--values" => {}
            _ => files.push(a.clone()),
        }
    }
    let [a, b] = files.as_slice() else { wrong() };
    say_notes(a, json);
    say_notes(b, json);
    say_sheets(a);
    say_sheets(b);
    let mut req = TableCompare::new(a.clone(), b.clone(), &[]);
    req.key = key;
    req.show_values = args.iter().any(|a| a == "--values");
    if req.show_values {
        let word = |s: &str| if s.chars().all(|c| c.is_alphanumeric() || "._-/\\:,".contains(c)) { s.to_string() } else { format!("\"{s}\"") };
        let by = if req.key.is_empty() { String::new() } else { format!(" --key {}", word(&req.key.join(","))) };
        eprintln!("entropy: this counts the changed cells and shows no values. quarter diff {} {}{by} --format json shows them.", word(a), word(b));
    }
    match req.run_process(ProcessRunner::default()) {
        Ok(s) => {
            if json {
                println!("{}", serde_json::to_string_pretty(&s).expect("serializes"));
            } else {
                print!("{}", s.render_text());
            }
            s.exit
        }
        Err(e) => fail(&e.to_string()),
    }
}

/// What changed between two versions of a list. A key that is named holds for every sheet that has its columns.
fn lists(args: &[String]) -> i32 {
    use crate::{lists::{Choice, Work}, lists_out, workbook::Book};
    let (mut files, mut key, mut excel, mut page, mut json, mut ch) = (vec![], None, None, None, false, Choice::default());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut word = || Some(it.next().cloned().unwrap_or_else(|| fail(&format!("{a} needs a value"))));
        match a.as_str() {
            "--key" => key = word(),
            "--excel" => excel = word(),
            "--page" => page = word(),
            "--json" => json = true,
            "--capitals" => ch.any_capitals = true,
            "--zeros" => ch.any_zeros = true,
            x if x.starts_with("--") => wrong(),
            _ => files.push(a),
        }
    }
    let [a, b] = files.as_slice() else { wrong() };
    say_notes(a, json);
    say_notes(b, json);
    // Before the work, so that nobody waits for an answer that cannot be written.
    for to in excel.iter().chain(&page) {
        if Path::new(to).symlink_metadata().is_ok() {
            fail(&format!("{to}: the file already exists and is not overwritten. Enter a different name"));
        }
    }
    if excel.is_some() && excel == page {
        fail("--excel and --page need different names");
    }
    let book = |f: &String| std::sync::Arc::new(Book::open(Path::new(f)).unwrap_or_else(|e| fail(&format!("{f}: {e}"))));
    let mut w = Work::new([book(a), book(b)]);
    if key.is_some() || ch != Choice::default() {
        let mut used = key.is_none();
        for i in 0..w.pairs.len() {
            let mut c = ch.clone();
            if let (Some(k), Ok(f)) = (&key, &w.pairs[i].found) {
                let l = &f.lists[0];
                c.key = k.split(',').map(|n| l.names.iter().position(|x| x.trim().eq_ignore_ascii_case(n.trim())).map(|i| l.cols[i])).collect();
                used |= c.key.is_some();
            }
            w.pairs[i] = w.run(w.pairs[i].at, c);
        }
        if !used {
            fail(&format!("no sheet has the columns {}", key.unwrap_or_default()));
        }
    }
    let r = lists_out::report(&w, "");
    let write = |to: &String, bytes: Vec<u8>| lists_out::write_new(Path::new(to), &bytes).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    if let Some(to) = &excel {
        write(to, quarter_report::book::book(&r).unwrap_or_else(|e| fail(&e)));
    }
    if let Some(to) = &page {
        write(to, quarter_report::page::page(&r).into_bytes());
    }
    if json { println!("{}", serde_json::to_string_pretty(&lists_out::json(&w)).expect("serializes")) } else { print!("{}", lists_out::words(&w)) }
    lists_out::sum(&w).exit_code()
}

fn runs(args: &[String]) -> i32 {
    let (mut a, mut b) = (Vec::new(), Vec::new());
    let mut opts = RunsOptions::default();
    let mut json = false;
    let mut it = args.iter();
    // A tolerance of inf would call every change the same.
    let num = |v: Option<&String>, flag: &str| -> f64 {
        v.and_then(|s| s.parse().ok()).filter(|x: &f64| x.is_finite() && *x >= 0.).unwrap_or_else(|| fail(&format!("{flag} needs a number, 0 or more")))
    };
    let mut given: Vec<std::path::PathBuf> = vec![];
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--a" | "--b" => {
                let p = it.next().unwrap_or_else(|| fail(&format!("{arg} needs a file")));
                let real = std::fs::canonicalize(p).unwrap_or_else(|_| p.into());
                if given.contains(&real) {
                    fail(&format!("{p} is given twice. A run held against itself, or counted as two runs, shows nothing"));
                }
                given.push(real);
                let m = RunMetrics::read(Path::new(p)).unwrap_or_else(|e| fail(&e.to_string()));
                if arg == "--a" { a.push(m) } else { b.push(m) }
            }
            "--abs-tol" => opts.abs_tol = num(it.next(), "--abs-tol"),
            "--rel-tol" => {
                // A fraction of the value, as metrics in percent are read as fractions: 0.05 is 5 %. A 5 would allow a change of 500 %.
                let t = num(it.next(), "--rel-tol");
                if !(0. ..=1.).contains(&t) {
                    fail(&format!("--rel-tol is a fraction of the value from 0 to 1, not {t}: write 0.05 for 5 %, and a tolerance over 100 % would call a change of {} % the same", t * 100.));
                }
                opts.rel_tol = t;
            }
            "--json" => json = true,
            _ => wrong(),
        }
    }
    let r = compare_runs(&a, &b, opts);
    if json {
        println!("{}", serde_json::to_string_pretty(&r).expect("serializes"));
    } else {
        print!("{}", r.render_text());
    }
    r.exit
}

/// Asks files. Their names without the ending are the tables.
fn sql(args: &[String]) -> i32 {
    let (mut plain, mut to) = (vec![], None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--to" { to = Some(it.next().unwrap_or_else(|| fail("--to needs a file"))) } else { plain.push(a) }
    }
    let [q, files @ ..] = plain.as_slice() else { wrong() };
    let files: Vec<String> = files.iter().map(|f| f.to_string()).collect();
    let lake = quarter_query::Lake::new().unwrap_or_else(|e| fail(&e));
    asked(lake, quarter_query::db::Named::ByPerson, q, &files, to.map(String::as_str))
}

/// Opens the files as tables, with what Entropy changed in them said. `into` is the question whose answer is written to a file: a table that
/// it names and that has a mark such as NaN says so, see [`crate::xlsx_out::MARKED`].
pub(crate) fn opened(lake: &quarter_query::Lake, named: quarter_query::db::Named, files: &[String], into: Option<&str>) {
    for f in files {
        let made = crate::flow::open_as_read(lake, Path::new(f), named).unwrap_or_else(|e| fail(&format!("{}: {e}", if quarter_query::db::is_server(f) { quarter_query::db::without_password(f) } else { f.clone() })));
        if let Some(q) = into {
            crate::flow::tell_marks(lake, Path::new(f), q, &made);
        }
        say_notes(f, false);
    }
}

/// The answer to one question over files, printed or written to a new file.
pub(crate) fn asked(lake: quarter_query::Lake, named: quarter_query::db::Named, q: &str, files: &[String], to: Option<&str>) -> i32 {
    // A file that is there, the one that is asked too, is never written over.
    crate::tidy_cli::free(to, "");
    opened(&lake, named, files, to.map(|_| q));
    if let Some(to) = to {
        let (n, notes) = crate::xlsx_out::answer(&lake, q, Path::new(to)).unwrap_or_else(|e| fail(&e));
        println!("{n} rows in {to}");
        // What was changed in the tables that were read stays said in the table that is written.
        let from: Vec<std::path::PathBuf> = files.iter().map(std::path::PathBuf::from).collect();
        match crate::tidy::carry(&from, Path::new(to)) {
            Ok(Some(lost)) => println!("{lost}"),
            Ok(None) => {}
            Err(e) => fail(&format!("{to}: {e}")),
        }
        notes.iter().chain(&crate::blanks::blanks(&lake, q)).for_each(|n| eprintln!("entropy: {n}."));
        return 0;
    }
    const MOST: usize = 1000;
    let a = lake.ask(q, MOST).unwrap_or_else(|e| fail(&e));
    let cell = |c: &quarter_query::Column, r: usize| match &c.cells {
        quarter_query::Cells::Numbers(v) => if v[r].is_nan() { String::new() } else { v[r].to_string() },
        quarter_query::Cells::Words(v) => v[r].clone(),
    };
    let table: Vec<(bool, Vec<String>)> = a.columns.iter().map(|c| (matches!(c.cells, quarter_query::Cells::Numbers(_)), std::iter::once(c.name.clone()).chain((0..a.rows).map(|r| cell(c, r))).collect())).collect();
    let wide: Vec<usize> = table.iter().map(|c| c.1.iter().map(|s| s.chars().count()).max().unwrap_or(0)).collect();
    for r in 0..=a.rows {
        let line: Vec<String> = table.iter().zip(&wide).map(|((number, c), w)| if *number { format!("{:>w$}", c[r]) } else { format!("{:<w$}", c[r]) }).collect();
        println!("{}", line.join("  ").trim_end());
    }
    if a.more {
        println!("... the first {MOST} rows. --to FILE writes all of them.");
    }
    // An answer is no verdict, so blank cells that it left out are said and the code stays.
    a.notes.iter().chain(&a.remarks).chain(&crate::blanks::blanks(&lake, q)).for_each(|n| eprintln!("entropy: {n}."));
    0
}

/// Builds models from a table and says which is the best on rows that it never saw.
fn learn(args: &[String]) -> i32 {
    use crate::learn::{self, Kind, Split};
    let of = |k: &str| args.iter().position(|a| a == k).map(|i| args.get(i + 1).cloned().unwrap_or_else(|| fail(&format!("{k} needs a value"))));
    let (Some(file), Some(target)) = (args.first().filter(|a| !a.starts_with("--")), of("--tell")) else { wrong() };
    // Said before anything is worked out: a model is never saved over a file that is there.
    for to in [of("--save"), of("--c")] {
        crate::tidy_cli::free(to.as_deref(), file);
    }
    say_notes(file, false);
    let s = read_said(file, std::path::Path::new(file)).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let t = column_at(&s, file, &target);
    if stopped_by_gap(&s, &[]) {
        return 5;
    }
    say_doubt(&s, &[]);
    let from: Vec<String> = of("--from").map_or_else(|| learn::useful(&s, t).into_iter().map(|i| s.columns[i].name.clone()).collect(), |f| f.split(',').map(|x| x.trim().to_string()).collect());
    let split = match of("--test").as_deref() { None | Some("mixed") => Split::Mixed, Some("later") => Split::Later, Some(c) => Split::Together(c.into()) };
    let (all, stop) = (learn::columns(&s), std::sync::atomic::AtomicBool::new(false));
    let c = learn::contest(&all, &target, &from, &split, &stop, &|_| {}).unwrap_or_else(|e| fail(&format!("{e}."))).unwrap_or_else(|| fail("stopped"));
    let (classes, unit) = (!c.classes.is_empty(), &s.columns[t].unit);
    if args.iter().any(|a| a == "--json") {
        let trials: Vec<_> = c.trials.iter().map(|x| serde_json::json!({ "kind": x.kind.word(), "score": x.score, "spread": x.spread })).collect();
        println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "target": target, "from": from, "rows": c.rows, "trials": trials, "doubts": c.doubts, "weights": c.weights })).expect("serializes"));
    } else {
        println!("{target} from {}, {} rows. Scores on rows that were not used for training:", from.join(", "), c.rows);
        c.trials.iter().for_each(|x| println!("  {:<17} {}", x.kind.name(), learn::say(&x.score, classes, unit)));
        println!("Importance of each column: {}", c.weights.iter().take(6).map(|w| w.0.as_str()).collect::<Vec<_>>().join(", "));
        c.doubts.iter().for_each(|d| println!("  careful: {d}"));
    }
    let kind = of("--kind").map_or(c.trials[1].kind, |k| Kind::of(&k).unwrap_or_else(|| fail("--kind is one of plain, line, tree, forest, boosted and net")));
    if of("--save").is_some() || of("--c").is_some() {
        let m = learn::build(&all, &c, kind, &stop).unwrap_or_else(|e| fail(&e)).unwrap_or_else(|| fail("stopped"));
        for (to, text) in [(of("--save"), m.text()), (of("--c"), m.c(&of("--c").map(|p| std::path::Path::new(&p).file_stem().unwrap_or_default().to_string_lossy().into_owned()).unwrap_or_default()))] {
            if let Some(to) = to {
                quarter_link::whole(std::path::Path::new(&to), text).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
                println!("{} is in {to}", kind.name());
            }
        }
    }
    0
}

/// The flags of a command that each take a value, and what is left.
pub(crate) fn flags<'a>(args: &'a [String], known: &[&str]) -> (std::collections::HashMap<&'a str, &'a str>, Vec<&'a String>) {
    let (mut set, mut plain) = (std::collections::HashMap::new(), vec![]);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if known.contains(&a.as_str()) {
            set.insert(a.as_str(), it.next().map(String::as_str).unwrap_or_else(|| fail(&format!("{a} needs a value"))));
        } else if a.starts_with("--") {
            wrong()
        } else {
            plain.push(a)
        }
    }
    (set, plain)
}

/// Stops a command that would answer for a table that was not read whole: Not checked, exit 5, with the row or line named.
pub(crate) fn stopped_by_gap(s: &crate::sheet::Sheet, cols: &[&str]) -> bool {
    match s.gap_words(cols) {
        Some(w) => {
            println!("Not checked: {w}.");
            true
        }
        None => false,
    }
}

/// Stops a command that judges numbers which may be a thousand times too small or too large (1,250): Not checked, exit 5.
pub(crate) fn stopped_by_doubt(s: &crate::sheet::Sheet, cols: &[&str]) -> bool {
    match s.doubt_words(cols) {
        Some(w) => {
            println!("Not checked: {w}.");
            true
        }
        None => false,
    }
}

/// Says the same beside a result that is not judged. On stderr, so that JSON and tables stay whole.
pub(crate) fn say_doubt(s: &crate::sheet::Sheet, cols: &[&str]) {
    for w in s.columns.iter().filter(|c| cols.is_empty() || cols.contains(&c.name.as_str())).filter_map(|c| s.doubts.get(&c.name)) {
        eprintln!("note: {w}");
    }
}

/// Stops a command that judges a limit on a table that Entropy changed (rows left out, values filled in): Not checked, exit 5.
pub(crate) fn stopped_by_cleaning(s: &crate::sheet::Sheet) -> bool {
    match s.changed_words() {
        Some(w) => {
            println!("Not checked: {w}.");
            true
        }
        None => false,
    }
}

/// Stops a command that judges a limit on numbers that are not all in one unit: Not checked, exit 5.
pub(crate) fn stopped_by_units(s: &crate::sheet::Sheet, cols: &[&str]) -> bool {
    match s.columns.iter().filter(|c| cols.contains(&c.name.as_str())).find_map(|c| s.mixed_units(c)) {
        Some(w) => {
            println!("Not checked: {w}.");
            true
        }
        None => false,
    }
}

/// The answer of a command that cannot judge: Not checked with the reason, exit 5.
fn not_checked(why: &str) -> i32 {
    println!("Not checked: {why}.");
    5
}

/// Is the process good enough for its limits? 0 when the smaller of Cpk and Ppk, or the one that --index names, is at least 1.33, 1 when
/// it is less or a value lies beyond a limit, 5 when it could not be judged. A point beyond 3 sigma on the control chart makes a PASS Not
/// checked until a named person says why it stays, as in `study`, and a FAIL stays a FAIL. The two differ in this: `study` always judges the
/// smaller index, and it also gives no PASS with fewer than 10 points on the chart, with subgroups too large for a chart of their ranges, or
/// when Anderson and Darling's test says that the values are not normal. Here the PASS stays for these three, and a note says that the study
/// would hold it back. With a point that stays nothing passes here that the study holds back.
fn capability(args: &[String]) -> i32 {
    use crate::points_stay::{self, Marked};
    use crate::{capability, capstudy, rules};
    let (set, plain) = flags(args, &[&["--least", "--most", "--required", "--index", "--who"][..], &crate::taken::FLAGS, &crate::taken::STAY].concat());
    if set.contains_key("--who") && !set.contains_key("--points-stay") {
        fail("--who goes with --points-stay, which names the rows or subgroups beyond 3 sigma that stay");
    }
    let (file, column) = match plain.as_slice() {
        [file, column] => (*file, Some(column.as_str())),
        [file] => (*file, None),
        _ => wrong(),
    };
    let index = set.get("--index").map_or(capability::Index::default(), |x| capability::Index::named(x).unwrap_or_else(|| fail(&format!("--index is smaller, cpk or ppk, not {x}"))));
    let num = |k: &str| set.get(k).map(|v| v.parse::<f64>().ok().filter(|x| x.is_finite()).unwrap_or_else(|| fail(&format!("{k} needs a number"))));
    let at = std::path::absolute(file).unwrap_or_else(|e| fail(&e.to_string()));
    let Some(s) = read_judged(file, &at) else { return 5 };
    let mut t = crate::taken::take(&s, file, column, &set);
    crate::taken::sign(&mut t, &set);
    let names = t.names(&s);
    if stopped_by_gap(&s, &names) || stopped_by_doubt(&s, &names) || stopped_by_cleaning(&s) || stopped_by_units(&s, &names) {
        return 5;
    }
    // Each limit that is not given comes from the checks of the file, and the page says so. Several columns can have several
    // limits there, so for them the limits are typed.
    let (least, most, from) = if t.across.is_some() {
        println!("note: with --across the limits are the ones that you type, and checks.toml is not used.");
        (num("--least"), num("--most"), None)
    } else {
        match rules::limits(Some(&at), &s, &s.columns[t.columns[0]], num("--least"), num("--most")) {
            Ok(l) => l,
            Err(why) => return not_checked(&why),
        }
    };
    if let Err(why) = t.only_readings() {
        return not_checked(&why);
    }
    let r = t.capability(least, most).unwrap_or_else(|e| fail(&e));
    if let Some(p) = from {
        println!("Limits from {}", p.display());
    }
    println!("{}{}", t.name, if t.unit.is_empty() { String::new() } else { format!(" ({})", t.unit) });
    r.facts().iter().for_each(|(k, v)| println!("  {k:<11} {v}"));
    r.notes.iter().for_each(|n| println!("note: {n}"));
    // 1.33 is the usual least for a process that is good enough. Without --index the smaller of Cpk and Ppk is held against it.
    let required = num("--required").unwrap_or(capability::REQUIRED);
    let (mut judged, mut said) = (r.judge_by(required, index), r.judged_words(required, index));
    // The index alone does not see a process that jumps, so the control chart is asked before a PASS is given.
    let (chart, used) = (t.control().unwrap_or_else(|e| fail(&e)), capstudy::used(&t));
    let passed = matches!(judged, capability::Judgement::Pass { .. });
    let signed = t.signed.as_ref();
    // Why a chart with points beyond 3 sigma gives no PASS. None when there are none, or when a named person said why they stay and nothing
    // else holds the study back.
    let held = match (points_stay::marked(&chart, signed), signed) {
        (Marked::None, _) => {
            if signed.is_some() {
                println!("note: {}", points_stay::UNUSED);
            }
            None
        }
        (Marked::Open, _) => {
            println!("note: {}", points_stay::open_note(&chart));
            Some(points_stay::open_words(&chart))
        }
        (Marked::Stay, Some(s)) => {
            // Such a chart gave no PASS before, and the reason speaks of the point only. So what else holds the study back, such as values
            // that are not normal, holds this PASS back too.
            let why = capstudy::held_back(&chart, signed, crate::johnson::anderson_darling(&used), &used);
            // With a PASS it is in the answer itself.
            if passed && why.is_none() { said = format!("{said} {}", points_stay::stay_words(&chart, s)) } else { println!("note: {}", points_stay::stay_words(&chart, s)) }
            why
        }
        _ => {
            let why = capstudy::unstable(&chart, signed);
            why.iter().for_each(|why| println!("note: {why}. There is no PASS then, here or in the study (entropy study)."));
            why
        }
    };
    if passed && let Some(why) = held {
        judged = capability::Judgement::NotChecked(why);
        said = judged.words(required);
    } else if passed && let Some(why) = capstudy::held_back(&chart, signed, crate::johnson::anderson_darling(&used), &used) {
        println!("note: {why}. The study (entropy study) gives no PASS for this reason. This command does not hold the PASS back for it.");
    }
    let shown = |v: Option<f64>| v.map_or("none".to_string(), |v| format!("{v:.2}"));
    println!("  {:<11} {} (Cpk {}, Ppk {})", "Judged by", index.words(), shown(r.cpk), shown(r.ppk));
    println!("{said}");
    match judged { capability::Judgement::Pass { .. } => 0, capability::Judgement::Fail { .. } => 1, capability::Judgement::NotChecked(_) => 5 }
}

/// Are the values of one column normal? 0 when there is no sign they are not, 1 when they are not, 5 when it could not be judged.
fn normality(args: &[String]) -> i32 {
    use crate::normality;
    let (set, plain) = flags(args, &["--leave-out"]);
    let [file, column] = plain.as_slice() else { wrong() };
    let at = std::path::absolute(file).unwrap_or_else(|e| fail(&e.to_string()));
    let Some(s) = read_judged(file, &at) else { return 5 };
    let c = &s.columns[column_at(&s, file, column)];
    let t = crate::taken::take(&s, file, Some(column.as_str()), &set);
    if stopped_by_gap(&s, &[&c.name]) || stopped_by_doubt(&s, &[&c.name]) || stopped_by_cleaning(&s) || stopped_by_units(&s, &[&c.name]) {
        return 5;
    }
    println!("{}{}", c.name, if c.unit.is_empty() { String::new() } else { format!(" ({})", c.unit) });
    let r = match t.normality() {
        Ok(r) => r,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    r.facts().iter().for_each(|(k, v)| println!("  {k:<16} {v}"));
    r.notes.iter().for_each(|n| println!("note: {n}"));
    println!("{}", r.words());
    match r.judge() { normality::Judgement::Pass { .. } => 0, normality::Judgement::Fail { .. } => 1, normality::Judgement::NotChecked(_) => 5 }
}

/// Is the mean of one column on target? 0 when the target is inside its 95 % interval, 1 when it is outside, 5 when it could not be judged.
fn mean(args: &[String]) -> i32 {
    use crate::{mean, rules};
    let (set, plain) = flags(args, &["--target", "--leave-out"]);
    let [file, column] = plain.as_slice() else { wrong() };
    let at = std::path::absolute(file).unwrap_or_else(|e| fail(&e.to_string()));
    let Some(s) = read_judged(file, &at) else { return 5 };
    let c = &s.columns[column_at(&s, file, column)];
    let t = crate::taken::take(&s, file, Some(column.as_str()), &set);
    if stopped_by_gap(&s, &[&c.name]) || stopped_by_doubt(&s, &[&c.name]) || stopped_by_cleaning(&s) || stopped_by_units(&s, &[&c.name]) {
        return 5;
    }
    let (mut target, mut from) = (set.get("--target").map(|v| v.parse::<f64>().ok().filter(|x| x.is_finite()).unwrap_or_else(|| fail("--target needs a number"))), None);
    if target.is_none() {
        match rules::rule_of(&at, &s.table, &c.name) {
            Err(why) => return not_checked(&why),
            Ok(Some((path, r))) if r.target.is_some() => {
                if let Some(why) = rules::other_unit(&r, c).or_else(|| rules::percent_unsaid(&s, &r, c)) {
                    return not_checked(&why);
                }
                (target, from) = (r.target, Some(path));
            }
            Ok(_) => {}
        }
    }
    if let Some(p) = from {
        println!("Target from {}", p.display());
    }
    println!("{}{}", c.name, if c.unit.is_empty() { String::new() } else { format!(" ({})", c.unit) });
    let r = match t.mean(target) {
        Ok(r) => r,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    r.facts().iter().for_each(|(k, v)| println!("  {k:<19} {v}"));
    r.notes.iter().for_each(|n| println!("note: {n}"));
    println!("{}", r.words());
    match r.judge() { mean::Judgement::Pass { .. } => 0, mean::Judgement::Fail { .. } => 1, mean::Judgement::NotChecked(_) => 5 }
}

/// Is the fit of a curve good enough? 0 when every limit holds, 1 when one is missed, 5 when something could not be judged.
fn fitcheck(args: &[String]) -> i32 {
    use crate::{fit, fitcheck, rules};
    let keep = args.iter().any(|a| a == "--keep");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--keep").cloned().collect();
    let (set, plain) = flags(&rest, &["--model", "--r2", "--residual"]);
    let [file, xc, yc] = plain.as_slice() else { wrong() };
    let at = std::path::absolute(file).unwrap_or_else(|e| fail(&e.to_string()));
    let s = read_said(file, &at).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let col = |n: &String| &s.columns[column_at(&s, file, n)];
    let (x, y) = (col(xc), col(yc));
    let (xv, yv) = (x.numbers().unwrap_or_else(|| fail(&format!("{xc} holds no numbers"))), y.numbers().unwrap_or_else(|| fail(&format!("{yc} holds no numbers"))));
    if stopped_by_gap(&s, &[&x.name, &y.name]) || stopped_by_doubt(&s, &[&x.name, &y.name]) || stopped_by_cleaning(&s) || stopped_by_units(&s, &[&x.name, &y.name]) {
        return 5;
    }
    let name = set.get("--model").copied().unwrap_or("Line");
    let model = fit::MODELS.iter().find(|m| m.name.eq_ignore_ascii_case(name)).unwrap_or_else(|| fail(&format!("no model {name}. The models are {}", fit::MODELS.iter().map(|m| m.name).collect::<Vec<_>>().join(", "))));
    let num = |k: &str| set.get(k).map(|v| v.parse::<f64>().ok().filter(|x| x.is_finite()).unwrap_or_else(|| fail(&format!("{k} needs a number"))));
    let mut lim = fitcheck::Limits { r2: num("--r2"), residual: num("--residual") };
    // A residual limit of the checks in another unit than y is not compared. R² has no unit.
    let mut clash = None;
    if lim.r2.is_none() || lim.residual.is_none() {
        match rules::rule_of(&at, &s.table, &y.name) {
            Err(why) => return not_checked(&why),
            Ok(Some((path, r))) => {
                if lim.residual.is_none() && r.fit_residual.is_some() {
                    clash = rules::other_unit(&r, y).or_else(|| rules::percent_unsaid(&s, &r, y));
                }
                let before = lim;
                lim.r2 = lim.r2.or(r.fit_r2);
                lim.residual = lim.residual.or(r.fit_residual);
                if lim != before {
                    println!("Limits from {}", path.display());
                }
            }
            Ok(None) => {}
        }
    }
    let found = crate::robust::without_outliers(model, xv, yv);
    let out = if keep { fit::fit(model, xv, yv, None).map(|f| (f, vec![])) } else { found.clone().map(|r| (r.fit, r.left_out)) };
    let (f, rows) = match out {
        Ok(r) => r,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    let left_out = rows.len();
    // Which points, by what rule, and what puts them back: said, so nobody has to guess what the fit did not see.
    let says = |rows: &[usize]| rows.iter().take(10).map(|i| format!("row {} ({} {})", i + 1, y.name, crate::sheet::short(yv[*i]))).collect::<Vec<_>>().join(", ") + if rows.len() > 10 { " and more" } else { "" };
    if !rows.is_empty() {
        println!("Left out of the fit: {}. {} Add --keep to put them back.", says(&rows), crate::robust::RULE);
    } else if keep && let Ok(r) = &found && !r.left_out.is_empty() {
        println!("Kept in the fit because of --keep: {}. Without it they are left out by this rule: {}", says(&r.left_out), crate::robust::RULE);
    }
    println!("{} fitted to {} over {}: {} = {}", model.name, y.name, x.name, y.name, model.formula);
    for (n, (v, w)) in model.numbers.iter().zip(f.numbers.iter().zip(&f.within)) {
        println!("  {n:<19} {} ± {}", crate::sheet::short(*v), crate::sheet::short(*w));
    }
    println!("  {:<19} {}", "R²", f.r_squared());
    println!("  {:<19} {}", "Residual deviation", crate::sheet::short(f.off));
    println!("  {:<19} {}{}", "Points", f.points, if left_out > 0 { format!(" ({left_out} left out as far from the curve)") } else { String::new() });
    let unread = fitcheck::unread(Some(xv), yv);
    if !unread.is_empty() {
        println!("note: {}.", fitcheck::unread_words(&unread));
    }
    let mut lines = fitcheck::judge(&f, left_out, &lim);
    fitcheck::hold_unread(&mut lines, &unread);
    if let Some(why) = clash {
        fitcheck::hold_residual(&mut lines, &why);
    }
    lines.iter().for_each(|l| println!("{}", l.words()));
    match fitcheck::overall(&lines) { "PASS" => 0, "FAIL" => 1, _ => 5 }
}

/// A control chart of one column, with the run rules. 0 when no point breaks a rule, 1 when some do, 5 when rows were left out
/// and none of the others does. With --first, --before or --limits the limits are held, and the later readings pass or fail.
fn control(args: &[String]) -> i32 {
    let json = args.iter().any(|a| a == "--json");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--json").cloned().collect();
    let (set, plain) = flags(&rest, &[&["--first", "--before", "--dates", "--limits", "--save-limits"][..], &crate::taken::FLAGS].concat());
    let (file, column) = match plain.as_slice() {
        [file, column] => (*file, Some(column.as_str())),
        [file] => (*file, None),
        _ => wrong(),
    };
    if ["--first", "--before", "--limits"].iter().filter(|k| set.contains_key(**k)).count() > 1 {
        fail("use one of --first, --before and --limits: each of them says where the limits come from");
    }
    if set.contains_key("--dates") && !set.contains_key("--before") {
        fail("--dates names the column of dates for --before");
    }
    if set.contains_key("--limits") && ["--save-limits", "--within"].iter().any(|k| set.contains_key(k)) {
        fail("--limits takes limits that were saved, with their own spread, so --within and --save-limits do not go with it");
    }
    let first = set.get("--first").map(|n| n.parse::<usize>().ok().filter(|n| *n > 0).unwrap_or_else(|| fail("--first needs a whole number of rows, such as 25")));
    crate::tidy_cli::free(set.get("--save-limits").copied(), file);
    say_notes(file, json);
    let at = std::path::absolute(file).unwrap_or_else(|e| fail(&e.to_string()));
    let sum = set.get("--save-limits").map(|_| quarter_report::sha256_file(&at).unwrap_or_else(|e| fail(&format!("{file}: {e}"))));
    let Some(s) = read_judged(file, &at) else { return 5 };
    let t = crate::taken::take(&s, file, column, &set);
    let dates = set.get("--dates").map(|n| column_at(&s, file, n));
    let mut names = t.names(&s);
    names.extend(dates.map(|i| s.columns[i].name.as_str()));
    if stopped_by_gap(&s, &names) || stopped_by_doubt(&s, &names) || stopped_by_cleaning(&s) || stopped_by_units(&s, &names) {
        return 5;
    }
    // Limits that cannot be held are no reason to take others: the answer is Not checked.
    let made = match (first.map(|n| n.to_string()), set.get("--before"), set.get("--limits")) {
        (Some(n), _, _) => crate::held::first_rows(&s, &n, None).and_then(|(n, from)| t.control_held(n, from)),
        (_, Some(when), _) if when.trim().parse::<usize>().is_ok() => fail("--before needs a date, such as 2026-12-14. For a number of rows use --first"),
        (_, Some(when), _) => crate::held::first_rows(&s, when, dates).and_then(|(n, from)| t.control_held(n, from)),
        (_, _, Some(saved)) => crate::held::Saved::read(Path::new(saved)).and_then(|l| t.control_saved(&l)),
        _ => Ok(t.control().unwrap_or_else(|e| fail(&e))),
    };
    let r = match made {
        Ok(r) => r,
        Err(why) => return not_checked(&why),
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&r.to_json()).expect("serializes"));
    } else {
        println!("{}", r.first_line());
        println!("{}{}", t.name, if t.unit.is_empty() { String::new() } else { format!(" ({})", t.unit) });
        r.limits().iter().for_each(|(k, v)| println!("  {k:<26} {v}"));
        for h in &r.hits {
            println!("  break: {}", r.where_is(h));
        }
        println!("{}", r.checked());
        r.notes.iter().for_each(|n| println!("note: {n}"));
    }
    if let (Some(to), Some(sum)) = (set.get("--save-limits"), sum) {
        // The file that was summed is the file that was read.
        if quarter_report::sha256_file(&at).ok().as_ref() != Some(&sum) {
            fail(&format!("{file} changed while it was read. No limits were saved"));
        }
        let say = |w: String| if json { eprintln!("{w}") } else { println!("{w}") };
        match t.only_readings().and_then(|()| crate::held::Saved::of(&r, &t, &crate::tidy_cli::base(file), &sum, &quarter_report::today())) {
            Ok(l) => {
                crate::lists_out::write_new(Path::new(to), l.text().as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
                say(format!("Limits saved in {to}. Judge new readings with: entropy control NEW.csv {} --limits {to}", if t.across.is_some() { "--across ..." } else { &t.name }));
            }
            Err(why) => {
                say(format!("The limits were not saved: {why}."));
                return if r.exit() == 1 { 1 } else { 5 };
            }
        }
    }
    r.exit()
}

/// A histogram of one column. 0 when nothing is outside a limit, 3 when values are, 5 when cells were not read.
fn hist(args: &[String]) -> i32 {
    let json = args.iter().any(|a| a == "--json");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--json").cloned().collect();
    let (set, plain) = flags(&rest, &["--bins", "--lsl", "--usl", "--leave-out"]);
    let [file, column] = plain.as_slice() else { wrong() };
    say_notes(file, json);
    let num = |k: &str| set.get(k).map(|v| v.parse::<f64>().ok().filter(|x| x.is_finite()).unwrap_or_else(|| fail(&format!("{k} needs a number"))));
    let bins = set.get("--bins").map(|v| v.parse::<usize>().unwrap_or_else(|_| fail("--bins needs a whole number")));
    let at = std::path::absolute(file).unwrap_or_else(|e| fail(&e.to_string()));
    let Some(s) = read_judged(file, &at) else { return 5 };
    let c = &s.columns[column_at(&s, file, column)];
    if c.numbers().is_none() {
        fail(&format!("{column} holds words, so it is not binned"));
    }
    // Limits that are not given come from the checks of the file, as for capability, and the output says so.
    let (least, most, from) = match crate::rules::limits(Some(&at), &s, c, num("--lsl"), num("--usl")) {
        Ok(l) => l,
        Err(why) => return not_checked(&why),
    };
    if (least.is_some() || most.is_some()) && (stopped_by_cleaning(&s) || stopped_by_units(&s, &[&c.name])) {
        return 5;
    }
    let mut h = crate::histogram::of_sheet(&s, c, bins, least, most).unwrap_or_else(|e| fail(&e));
    h.leave_out(&crate::taken::take(&s, file, Some(column.as_str()), &set));
    if json {
        println!("{}", serde_json::to_string_pretty(&h.to_json(&c.name)).expect("serializes"));
    } else {
        if let Some(p) = from {
            println!("Limits from {}", p.display());
        }
        println!("{}{}", c.name, if c.unit.is_empty() { String::new() } else { format!(" ({})", c.unit) });
        println!("{}.", h.rule);
        println!("Bins are left-closed and right-open; the last one also holds the maximum.");
        let top = h.counts.iter().copied().max().unwrap_or(1).max(1);
        for (i, n) in h.counts.iter().enumerate() {
            println!("  {:<28} {n:>7}  {}", h.bin_label(i), "#".repeat((n * 40).div_ceil(top)));
        }
        println!("{}", h.summary_line());
        if let Some(w) = h.limits_words() {
            println!("{w}");
        }
        if let (Some(cp), Some(cpk)) = (h.cp, h.cpk) {
            println!("Cp {cp:.3}, Cpk {cpk:.3}");
        }
        h.notes.iter().for_each(|n| println!("note: {n}"));
        h.gaps.iter().for_each(|n| println!("note: {n}"));
    }
    h.exit()
}

/// The table of a box plot or a bar chart, read as the window reads it. A table of mostly words (serial, station, operator,
/// result, value) is not one the reader of measurements takes, so the reader of lists reads it.
fn chart_table(file: &str, at: &std::path::Path) -> crate::sheet::Sheet {
    read_said(file, at)
        .or_else(|e| if e.contains("no table with numbers") { quarter_report::read_file(at, crate::LARGEST_FILE).map_err(|e| e.to_string()).and_then(|b| crate::lists::read_any(file, &b)) } else { Err(e) })
        .unwrap_or_else(|e| fail(&format!("{file}: {e}")))
}

/// A box plot of one column, one box for each group of `--by`. 0 when every cell is in a box, 5 when cells were left out.
fn boxes(args: &[String]) -> i32 {
    let json = args.iter().any(|a| a == "--json");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--json").cloned().collect();
    let (set, plain) = flags(&rest, &["--by"]);
    let [file, column] = plain.as_slice() else { wrong() };
    say_notes(file, json);
    let at = std::path::absolute(file).unwrap_or_else(|e| fail(&e.to_string()));
    let s = chart_table(file, &at);
    let c = column_at(&s, file, column);
    let by = set.get("--by").map(|b| column_at(&s, file, b));
    say_doubt(&s, &[&s.columns[c].name]);
    let p = crate::boxplot::boxplot(&s, c, by).unwrap_or_else(|e| fail(&e));
    if json {
        println!("{}", serde_json::to_string_pretty(&p.to_json()).expect("serializes"));
    } else {
        println!("{}", p.text());
    }
    p.exit()
}

/// A bar chart of the rows of each category, or of the mean of a column in each. 0 when every row is in a bar, 5 when rows were left out.
fn bar_chart(args: &[String]) -> i32 {
    let json = args.iter().any(|a| a == "--json");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--json").cloned().collect();
    let (set, plain) = flags(&rest, &["--mean", "--sort"]);
    let [file, category] = plain.as_slice() else { wrong() };
    let order = set.get("--sort").map_or(Ok(crate::bars::Order::Largest), |o| crate::bars::Order::parse(o)).unwrap_or_else(|e| fail(&e));
    say_notes(file, json);
    let at = std::path::absolute(file).unwrap_or_else(|e| fail(&e.to_string()));
    let s = chart_table(file, &at);
    let c = column_at(&s, file, category);
    let mean = set.get("--mean").map(|m| column_at(&s, file, m));
    if let Some(m) = mean {
        say_doubt(&s, &[&s.columns[m].name]);
    }
    let b = crate::bars::bars(&s, c, mean, order).unwrap_or_else(|e| fail(&e));
    if json {
        println!("{}", serde_json::to_string_pretty(&b.to_json()).expect("serializes"));
    } else {
        println!("{}", b.text());
    }
    b.exit()
}

/// How many passed, and what failed most.
fn yields(args: &[String]) -> i32 {
    use crate::yields::{Ask, of_sheet};
    let (set, plain) = flags(args, &["--serial", "--result", "--reason", "--by", "--week", "--time", "--other"]);
    let [file] = plain.as_slice() else { wrong() };
    say_notes(file, false);
    let (Some(serial), Some(result)) = (set.get("--serial"), set.get("--result")) else { wrong() };
    let other_below = set.get("--other").map_or(0., |v| v.parse().unwrap_or_else(|_| fail("--other needs a number")));
    // A tester file is mostly words (serial, station, result): the reader of measurements wants numbers, the one of any table does not.
    let mut s = read_said(file, Path::new(file)).or_else(|e| if e.contains("no table with numbers") { quarter_report::read_file(file, crate::LARGEST_FILE).map_err(|e| e.to_string()).and_then(|b| crate::lists::read_any(file, &b)) } else { Err(e) }).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    // A damaged list does not stop a yield: the count names the rows it cannot use, and the damage is said with them.
    let damage = std::mem::take(&mut s.damage);
    if stopped_by_gap(&s, &[]) {
        return 5;
    }
    let mut y = of_sheet(&s, &Ask { serial: *serial, result: *result, reason: set.get("--reason").copied(), by: set.get("--by").copied(), week: set.get("--week").copied(), time: set.get("--time").copied(), other_below }).unwrap_or_else(|e| fail(&e));
    if !damage.is_empty() {
        y.not_checked.push(format!("the file may not be whole. {}", damage.join(" ")));
    }
    let pc = |r: f64| format!("{:.1} %", r * 100.);
    if y.all.units == 0 {
        println!("Not checked: no row could be counted as a test, so there is no yield.");
        y.not_checked.iter().for_each(|n| println!("not checked: {n}"));
        return 5;
    }
    println!("{} units. First pass yield {} ({} of {}). Final yield {} ({}).", y.all.units, pc(y.all.first_rate()), y.all.first_pass, y.all.units, pc(y.all.final_rate()), y.all.final_pass);
    for p in &y.by {
        println!("  {:<16} {} units, first pass {}, final {}", if p.name.is_empty() { "(none)" } else { &p.name }, p.units, pc(p.first_rate()), pc(p.final_rate()));
    }
    if !y.pareto.is_empty() {
        println!("Failures, most first:");
        y.pareto.iter().for_each(|(r, n, cum)| println!("  {n:>5}  {:>5.1} %  {r}", cum));
    }
    y.how.iter().for_each(|h| println!("how: {h}"));
    y.not_checked.iter().for_each(|n| println!("not checked: {n}"));
    let n = y.not_checked.len();
    if n > 0 {
        println!("Not checked: {n} {} above {}, so these yields are not the whole answer.", if n == 1 { "line" } else { "lines" }, if n == 1 { "says why" } else { "say why" });
    }
    if n == 0 { 0 } else { 5 }
}

/// Percentiles of one column, with the definition. 0 when the whole column was read, 5 when it was not.
fn percentile(args: &[String]) -> i32 {
    use crate::{quantiles, sheet::short};
    let (set, plain) = flags(args, &["--p"]);
    let [file, column] = plain.as_slice() else { wrong() };
    say_notes(file, false);
    let ps: Vec<f64> = set.get("--p").copied().unwrap_or("5,25,50,75,95").split(',').map(|p| p.trim().parse::<f64>().ok().filter(|p| (0. ..=100.).contains(p)).unwrap_or_else(|| fail(&format!("--p needs percentages from 0 to 100 separated by commas, not \"{}\"", p.trim())))).collect();
    let at = std::path::absolute(file).unwrap_or_else(|e| fail(&e.to_string()));
    let s = read_said(file, &at).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let c = &s.columns[column_at(&s, file, column)];
    let Some(v) = c.numbers() else {
        // A column with a few words among its numbers is words to the reader: say how many cells are no number, and which.
        let (mut numbers, mut blank, mut odd) = (0usize, 0usize, std::collections::BTreeMap::<String, Vec<usize>>::new());
        for r in 0..s.rows {
            let t = c.text(r);
            match crate::tidy::cell(&t) {
                crate::tidy::Cell::Number(_) => numbers += 1,
                crate::tidy::Cell::Missing => blank += 1,
                _ => odd.entry(t).or_default().push(r + 1),
            }
        }
        if numbers == 0 {
            fail(&format!("{column} holds no numbers"));
        }
        let n: usize = odd.values().map(Vec::len).sum();
        let which: Vec<String> = odd.iter().take(5).map(|(w, rows)| format!("\"{w}\" ({} {})", if rows.len() == 1 { "row" } else { "rows" }, rows.iter().take(5).map(usize::to_string).collect::<Vec<_>>().join(", "))).collect();
        println!("Not checked: in {} {} {} no number: {}{}. {numbers} {} hold numbers and {blank} {} blank or nan. Percentiles need numbers, so none was worked out. Correct or blank those cells in the file.", c.name, n, if n == 1 { "cell is" } else { "cells are" }, which.join(", "), if odd.len() > 5 { " and more" } else { "" }, if numbers == 1 { "cell" } else { "cells" }, if blank == 1 { "is" } else { "are" });
        return 5;
    };
    if stopped_by_gap(&s, &[&c.name]) {
        return 5;
    }
    let (sorted, left) = quantiles::sorted(v);
    println!("{}{}: {} values", c.name, if c.unit.is_empty() { String::new() } else { format!(" ({})", c.unit) }, sorted.len());
    for p in &ps {
        match quantiles::percentile(&sorted, *p) {
            Some(x) => println!("  P{:<6} {}", short(*p), short(x)),
            None => {
                println!("Not checked: the column has no numbers.");
                return 5;
            }
        }
    }
    println!("note: {}", quantiles::DEFINITION);
    if left > 0 {
        println!("Not checked: {left} {} of {} {} blank or no number, so they are left out and these are the percentiles of the other {} values only.", if left == 1 { "cell" } else { "cells" }, c.name, if left == 1 { "is" } else { "are" }, sorted.len());
        return 5;
    }
    if stopped_by_doubt(&s, &[&c.name]) { 5 } else { 0 }
}

/// Covariance and correlation of two or more columns. 0 when every row was used and every column varies, 5 when not.
fn correlate(args: &[String]) -> i32 {
    use crate::{correlation, sheet::short};
    let [file, names @ ..] = args else { wrong() };
    say_notes(file, false);
    if names.len() < 2 || names.iter().any(|n| n.starts_with("--")) {
        wrong();
    }
    let at = std::path::absolute(file).unwrap_or_else(|e| fail(&e.to_string()));
    let s = read_said(file, &at).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    let cols: Vec<&crate::sheet::Column> = names.iter().map(|n| &s.columns[column_at(&s, file, n)]).collect();
    let nums: Vec<&[f64]> = cols.iter().map(|c| c.numbers().unwrap_or_else(|| fail(&format!("{} holds no numbers", c.name)))).collect();
    let words: Vec<&str> = cols.iter().map(|c| c.name.as_str()).collect();
    if stopped_by_gap(&s, &words) {
        return 5;
    }
    let m = match correlation::matrix(&words.iter().map(|w| w.to_string()).collect::<Vec<_>>(), &nums) {
        Ok(m) => m,
        Err(e) => {
            println!("Not checked: {e}.");
            return 5;
        }
    };
    println!("{} over {} rows (the rows where every one of them has a number)", words.join(", "), m.rows);
    let wide = words.iter().map(|w| w.chars().count()).max().unwrap_or(0).max(8);
    let table = |title: &str, cell: &dyn Fn(usize, usize) -> String| {
        println!("{title}");
        println!("  {:<wide$}  {}", "", words.iter().map(|w| format!("{w:>wide$}")).collect::<Vec<_>>().join("  "));
        for (a, w) in words.iter().enumerate() {
            println!("  {w:<wide$}  {}", (0..words.len()).map(|b| format!("{:>wide$}", cell(a, b))).collect::<Vec<_>>().join("  "));
        }
    };
    table("Covariance (sample, divided by n - 1)", &|a, b| short(m.cov[a][b]));
    table("Correlation (Pearson's r)", &|a, b| m.r[a][b].map_or("-".to_string(), |r| format!("{r:.4}")));
    let mut open = stopped_by_doubt(&s, &words);
    if m.left_out > 0 {
        open = true;
        println!("Not checked: {} {} of the table {} left out because a named column has no number there, so these are the values of the other rows only.", m.left_out, if m.left_out == 1 { "row" } else { "rows" }, if m.left_out == 1 { "was" } else { "were" });
    }
    for (a, w) in words.iter().enumerate().filter(|(a, _)| m.cov[*a][*a] == 0.) {
        open = true;
        let _ = a;
        println!("Not checked: {w} has the same value in every row, so it has no correlation with anything.");
    }
    i32::from(open) * 5
}

/// What a model says of the rows of a file.
fn tell(args: &[String]) -> i32 {
    use crate::learn::{self, Model};
    let [model, file] = args else { wrong() };
    let m = quarter_report::read_text(model, crate::LARGEST_FILE).map_err(|e| e.to_string()).and_then(|t| Model::read(&t)).unwrap_or_else(|e| fail(&format!("{model}: {e}")));
    let s = read_said(file, std::path::Path::new(file)).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    if stopped_by_gap(&s, &[]) {
        return 5;
    }
    let t = m.tell(&learn::columns(&s)).unwrap_or_else(|e| fail(&format!("{file}: {e}")));
    t.doubts.iter().for_each(|d| eprintln!("careful: {d}"));
    println!("\"{}, predicted\"", m.target.replace('"', "\"\""));
    // 1,250 may be a thousand times as large, and then the model was asked for another row.
    let unsure: Vec<&String> = m.inputs.iter().filter_map(|i| s.doubts.get(i.name())).collect();
    unsure.iter().for_each(|w| eprintln!("careful: {w}"));
    let open = !t.doubts.is_empty() || !unsure.is_empty();
    t.values.iter().for_each(|v| if m.classes.is_empty() { println!("{v}") } else { println!("\"{}\"", m.classes[*v as usize].replace('"', "\"\"")) });
    if open {
        eprintln!("Not checked: some rows are not like those that the model was trained on, or their numbers can be read in two ways, so its predictions for them are not known to hold.");
        return 5;
    }
    0
}

/// Holds files against their checks, or writes checks to begin with.
fn check(args: &[String]) -> i32 {
    use crate::rules;
    let (json, learn) = (args.iter().any(|a| a == "--json"), args.iter().any(|a| a == "--learn"));
    let rest: Vec<String> = args.iter().filter(|a| !matches!(a.as_str(), "--json" | "--learn")).cloned().collect();
    let (set, files) = flags(&rest, &["--allow-changed"]);
    if files.is_empty() || learn && (files.len() != 1 || !set.is_empty()) {
        wrong();
    }
    // A table that Entropy changed is judged only for a reason that a person typed, and the result shows it.
    // With the reason forgotten, the first file would be taken for it and never checked.
    if set.get("--allow-changed").is_some_and(|v| Path::new(*v).is_file()) {
        fail("--allow-changed: this is a file, and a reason is needed before it, such as: row 12 was a wrong probe contact");
    }
    let allowed =set.get("--allow-changed").map(|v| crate::leftout::reason(v).unwrap_or_else(|_| fail("--allow-changed: say in a few words why the changed table is the one to judge, such as: row 12 was a wrong probe contact"))).unwrap_or_default();
    if learn {
        let f = std::path::absolute(files[0]).unwrap_or_else(|e| fail(&e.to_string()));
        let (to, name) = (f.with_file_name(rules::FILE), f.file_name().unwrap_or_default().to_string_lossy().into_owned());
        let s = rules::read_table(&f, sheet_asked()).unwrap_or_else(|e| fail(&format!("{}: {e}", f.display())));
        say_doubt(&s, &[]);
        let text = rules::learn(&name, &chosen(s));
        // One that a person wrote is added to by hand, and never written over.
        if let Some(why) = rules::not_to_write(&f) {
            print!("{text}");
            eprintln!("entropy: {why}. These are the checks for it.");
            return 0;
        }
        // Never through a link: a checks.toml that points at nothing does not "exist", and a plain write would follow it.
        crate::lists_out::write_new(&to, text.as_bytes()).unwrap_or_else(|e| fail(&format!("{}: {e}", to.display())));
        println!("{}", to.display());
        return 0;
    }
    let (mut failed, mut open, mut refused, mut out) = (false, false, false, vec![]);
    for f in files {
        let at = std::path::absolute(f).unwrap_or_else(|e| fail(&e.to_string()));
        // Only a text file can say that Entropy changed it, and a text file has no sheets.
        let read = |f: &Path| rules::read_words(f).map(|s| crate::sheet::Sheet { allowed: allowed.clone(), ..s });
        let looked = if sheet_asked().is_empty() { rules::file_looked(&at, read) } else { rules::sheet_looked(&at, sheet_asked()) };
        match looked {
            Ok(rules::Looked { findings: all, notes: mut said, parts, .. }) => {
                let changed = all.iter().any(|x| x.rule == rules::CHANGED_RULE);
                if !allowed.is_empty() && !changed {
                    // Only a text file keeps the note, so its absence in another file says nothing.
                    let ext = at.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                    let lost = if matches!(ext.as_str(), "" | "csv" | "tsv" | "txt") { String::new() } else { format!(" A .{ext} file cannot hold one, so check whether it was made from a changed table.") };
                    said.push(format!("--allow-changed was typed, but this file has no note that Entropy changed it.{lost}"));
                }
                if all.iter().any(|x| x.not_checked && x.detail.starts_with("this table was changed by Entropy")) {
                    said.push("To judge the changed table all the same, type why: --allow-changed \"REASON\".".into());
                }
                // One sheet that passed is not the workbook that passed: the first line says so.
                let of = if all.iter().any(|x| x.rule == rules::ONE_RULE) { format!("{f}, only \"{}\"", sheet_asked()) } else { f.to_string() };
                failed |= all.iter().any(|x| !x.holds && !x.not_checked);
                // A part that is not checked, or a list that could not be made, is no pass either. Only checks with `part` have parts.
                open |= all.iter().any(|x| x.not_checked) || parts.iter().any(|(_, p)| p.open());
                if json {
                    let mut one = serde_json::json!({ "file": f, "sheet": Some(sheet_asked()).filter(|n| !n.is_empty()), "holds": all.iter().all(|x| x.holds), "checks": all, "notes": said });
                    // Only for checks that name a part column: every other answer stays as it was.
                    if !parts.is_empty() {
                        one["parts"] = parts.iter().map(|(table, p)| p.json(table)).collect();
                    }
                    out.push(one);
                } else {
                    println!("{of}: {}", rules::sum(&all));
                    all.iter().filter(|x| rules::note(x)).for_each(|x| println!("  note   {}. {}", x.rule, x.detail));
                    all.iter().filter(|x| !x.holds).for_each(|x| println!("  {}   {}. {}", if x.not_checked { "not checked" } else { "no" }, x.rule, x.detail));
                    said.iter().for_each(|h| println!("  note   {h}"));
                    for (table, p) in &parts {
                        // A file with several tables says which one it is.
                        let of = if !table.is_empty() { format!("{table}: ") } else { String::new() };
                        println!("{of}{}", p.printed().join("\n"));
                    }
                }
            }
            Err(e) => {
                refused = true;
                if json { out.push(serde_json::json!({ "file": f, "error": e })) } else { eprintln!("entropy: {e}") }
            }
        }
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&out).expect("serializes"));
    }
    // What was not checked never passes: 5 when nothing failed, and a file that could not be read stays 2.
    if refused { 2 } else if failed { 1 } else if open { 5 } else { 0 }
}

/// Runs a pipeline. 0 when every step got done, 1 when one did not.
fn flow(args: &[String]) -> i32 {
    use crate::flow::{self, State};
    use std::sync::Arc;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    let has = |f: &str| args.iter().any(|a| a == f);
    let Some(file) = args.iter().find(|a| !a.starts_with("--")) else { wrong() };
    let file = std::path::absolute(file).unwrap_or_else(|e| fail(&e.to_string()));
    let moment = |s: u64| { use chrono::TimeZone; chrono::Local.timestamp_opt(s as i64, 0).single().map_or(String::new(), |t| t.format("%Y-%m-%d %H:%M:%S").to_string()) };
    if has("--history") {
        let all = flow::history(&file, 50);
        if has("--json") {
            println!("{}", serde_json::to_string_pretty(&all).expect("serializes"));
        }
        for r in all.iter().filter(|_| !has("--json")) {
            let bad: Vec<&str> = r.steps.iter().filter(|s| s.state == State::Failed).map(|s| s.name.as_str()).collect();
            println!("{}  {:>7.1} s  {}", moment(r.began), r.seconds, if r.ok { "done".into() } else { format!("not done: {}", bad.join(", ")) });
        }
        return 0;
    }
    // The text goes with what was read from it: a yes is for this text.
    let read = || quarter_report::read_text(&file, crate::LARGEST_FILE).map_err(|e| e.to_string()).and_then(|t| flow::Flow::read_text(&t).map(|f| (f, t)));
    let ask: flow::Ask = Arc::new(flow::ask_files);
    let dir = file.parent().unwrap_or(Path::new("."));
    // Asked before the wait, so that it is not first heard at night, and before each run: the folder can be another by then.
    let kept = flow::Kept::mine();
    let allowed = |f: &flow::Flow, text: &str| {
        if !has("--trust") && !flow::may_run(f, &file, text) {
            fail(&format!("nothing was run. This pipeline runs commands with your rights, and you have not trusted it, or it changed since. If you trust it, open it in Entropy and press Run, or add --trust for this run only.\n{}", flow::trust_words(&file)));
        }
        let leave = flow::Leave::all(f, &file);
        let open = leave.open(&file, kept.as_ref());
        if !has("--trust") && !open.is_empty() {
            fail(&format!("nothing was run. {} If that is right, open the pipeline in Entropy and press Run, or add --trust for this run only.", open.words()));
        }
        leave
    };
    loop {
        let (mut f, mut text) = read().unwrap_or_else(|e| fail(&format!("{}: {e}", file.display())));
        let mut leave = allowed(&f, &text);
        if has("--watch") {
            let now = || SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let next = |every: &str| {
                if every.is_empty() {
                    fail("--watch needs a time in the file, like every = \"day 06:30\"");
                }
                let at = flow::next(every, flow::history(&file, 1).first().map(|r| r.began), now(), i64::from(chrono::Local::now().offset().local_minus_utc() / 60)).unwrap_or_else(|| fail("the schedule is not recognized"));
                println!("next at {}", moment(at));
                at
            };
            let mut at = next(&f.every);
            loop {
                let left = at.saturating_sub(now());
                if left > 0 {
                    std::thread::sleep(Duration::from_secs(left.clamp(1, 30)));
                }
                // The file as it is now: somebody may have corrected a step, or the time, since it was read. One that is
                // just being changed, and makes no sense yet, waits until it does.
                match read() {
                    Ok((n, now_text)) => {
                        text = now_text;
                        if n.every != f.every {
                            at = next(&n.every);
                        }
                        f = n;
                        if now() >= at {
                            break;
                        }
                    }
                    Err(e) if now() >= at => {
                        eprintln!("entropy: a scheduled run is due, but the file cannot be used: {e}");
                        std::thread::sleep(Duration::from_secs(30));
                    }
                    Err(_) => {}
                }
            }
        }
        if has("--watch") {
            leave = allowed(&f, &text);
        }
        let mut before = vec![State::Waiting; f.steps.len()];
        let quiet = has("--json");
        let r = flow::run_with(&f, dir, &ask, &Arc::default(), &leave, &mut |all| {
            for (s, b) in all.iter().zip(&mut before).filter(|x| x.0.state != *x.1) {
                *b = s.state;
                match s.state {
                    _ if quiet => {}
                    State::Done => println!("done     {}  {:.1} s{}", s.name, s.seconds, if s.tries > 1 { format!(", {} tries", s.tries) } else { String::new() }),
                    State::Failed => println!("failed   {}\n{}", s.name, s.said.lines().map(|l| format!("         {l}")).collect::<Vec<_>>().join("\n")),
                    State::Skipped => println!("skipped  {}  {}", s.name, s.said),
                    _ => {}
                }
            }
        });
        if let Err(e) = flow::keep(&file, &r) {
            eprintln!("entropy: the record of this run was not saved: {e}");
        }
        if let Some(Err(e)) = kept.as_ref().map(|k| k.note(&file, &f, &r)) {
            eprintln!("entropy: which files this pipeline made was not saved, so the next run asks before it writes over them: {e}");
        }
        if quiet {
            println!("{}", serde_json::to_string_pretty(&r).expect("serializes"));
        }
        if !has("--watch") {
            return i32::from(!r.ok);
        }
    }
}

/// Measurements of several units, as Voltage handed them over.
fn units(args: &[String]) -> i32 {
    let (mut files, mut page, mut json) = (vec![], None, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--page" => page = Some(it.next().cloned().unwrap_or_else(|| fail("--page needs a file name"))),
            "--json" => json = true,
            x if x.starts_with("--") => wrong(),
            _ => files.push(std::path::PathBuf::from(a)),
        }
    }
    if files.is_empty() {
        fail("units needs one or more .quarter.txt files that Voltage wrote");
    }
    if let Some(to) = &page {
        if Path::new(to).symlink_metadata().is_ok() {
            fail(&format!("{to}: the file already exists and is not overwritten. Enter a different name"));
        }
    }
    let u = crate::units::pool(&files);
    if let Some(to) = &page {
        let html = quarter_report::page::page(&crate::units_out::report(&u));
        crate::lists_out::write_new(Path::new(to), html.as_bytes()).unwrap_or_else(|e| fail(&format!("{to}: {e}")));
    }
    if json { println!("{}", serde_json::to_string_pretty(&crate::units_out::json(&u)).expect("serializes")) } else { print!("{}", crate::units_out::words(&u)) }
    u.exit()
}

/// The whole command line of Entropy, with the words after the program's name. It ends the program with its exit code.
/// `entropy` is this and nothing more, and so is `Entropy.exe --cli`: the window's program holds the one copy of the
/// engine, and the small `cli\entropy.exe` beside it only passes its words on.
pub fn run(args: Vec<String>) -> ! {
    // `entropy help COMMAND` is `entropy COMMAND --help`.
    let args = match &args[..] {
        [h, c] if h == "help" && !c.starts_with('-') => vec![c.clone(), "--help".into()],
        _ => args,
    };
    let _ = ASKED.set(args.clone());
    if matches!(args.first().map(String::as_str), Some("help" | "--help" | "-h")) {
        println!("{USAGE}\n\nHelp for one command: entropy COMMAND --help");
        exit(0)
    }
    if args.len() > 1 && usage::asks(&args[1..]) {
        let Some(text) = usage::of(USAGE, "entropy", &args[0]) else { wrong() };
        print!("{text}");
        exit(0)
    }
    let args = take_sheet(args);
    let code = match args.first().map(String::as_str) {
        None => {
            print!("{}", describe(&crate::app(), &crate::palette()));
            0
        }
        Some("lists") => lists(&args[1..]),
        Some("tables") => tables(&args[1..]),
        Some("runs") => runs(&args[1..]),
        Some("sql") => sql(&args[1..]),
        Some("flow") => flow(&args[1..]),
        Some("check") => check(&args[1..]),
        Some("learn") => learn(&args[1..]),
        Some("tell") => tell(&args[1..]),
        Some("units") => units(&args[1..]),
        Some("--version") => {
            println!("entropy {} ({})", env!("CARGO_PKG_VERSION"), option_env!("QUARTER_COMMIT").unwrap_or("unknown"));
            0
        }
        Some("capability") => capability(&args[1..]),
        Some("normality") => normality(&args[1..]),
        Some("mean") => mean(&args[1..]),
        Some("fitcheck") => fitcheck(&args[1..]),
        Some("study") => crate::capstudy_cli::run(&args[1..]),
        Some("control") => control(&args[1..]),
        Some("hist") => hist(&args[1..]),
        Some("box") => boxes(&args[1..]),
        Some("bars") => bar_chart(&args[1..]),
        Some("yield") => yields(&args[1..]),
        Some("percentile") => percentile(&args[1..]),
        Some("correlate") => correlate(&args[1..]),
        Some(c @ ("outliers" | "missing" | "dupes" | "types" | "roll" | "smooth" | "pareto" | "drift" | "pivot" | "unpivot" | "stack" | "columns" | "text" | "time" | "align" | "transform" | "convert" | "steps")) => crate::tidy_cli::run(c, &args[1..]),
        Some(c @ ("paired" | "spreads" | "tolerance" | "gauge1" | "attribute" | "grr")) => crate::quality_cli::run(c, &args[1..]),
        Some(c @ ("chart" | "counts" | "rate" | "ab" | "nominal" | "linearity" | "stability" | "agreement" | "uncertainty")) => crate::quality2_cli::run(c, &args[1..]),
        Some(c @ ("equation" | "peaks" | "survival" | "acf" | "equivalence" | "levels" | "probplot" | "ranks" | "rty" | "runchart" | "runsheet" | "sample" | "sampling" | "regress" | "predict" | "plot" | "dictionary" | "power" | "anova2" | "life" | "logistic" | "distfit" | "resample" | "t2" | "nonnormal" | "plans" | "design" | "effects" | "optimum" | "filter" | "pca" | "cluster" | "forecast" | "multiples" | "matrix" | "machine" | "subsets" | "grrx" | "emp" | "checkstd" | "caldue" | "calimpact" | "multivari" | "fishbone" | "track" | "sweep" | "flatten" | "fetch" | "testfile" | "ask" | "put" | "models" | "tune" | "picture" | "figure" | "histchart" | "boxchart" | "dashboard" | "serve" | "write" | "assume" | "arima" | "capa" | "testplan" | "testruns" | "notebook" | "pins" | "versions" | "report" | "papers" | "derive" | "origin" | "catalog" | "xcorr")) => crate::jobs::run(c, &args[1..]),
        Some(_) => wrong(),
    };
    exit(code)
}
