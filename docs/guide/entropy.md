# Entropy: how to

Entropy is the app for data: tables of measurements, curve fits, SQL queries over many files, and notebooks. Your files stay on this computer. It is one of six apps: Statics, Voltage, Pilot, Entropy, Kernel and Wave.

New here? [Getting started](start-entropy.md). Many more jobs are on the command line: [every command](commands-entropy.md). An answer looks wrong? [Report it](report.md).

## Try it first
On the start page click **Try fitting a curve**. The temperature of a block that cools opens, with the next step above the curve. Select **temperature** on the right, scroll to **Curve fit** and click **Exponential**: the time constant is about 14.2 min. Click **Save report…** to keep it as a page. The data is made by Entropy, not measured. The report says so too. Three more tables and two versions of a BOM are under **Examples** on the left.

## The job: measurements of many boards, in one workbook
Entropy's one job: load the measurements of, say, 30 boards, and see how many pass, which unit is worst, and how much they spread. You end with a workbook that keeps what was not checked.

1. Put the measurements in one table, one row for each board, one column for each measurement. A CSV file, an Excel sheet or Parquet works. Click **Open file…** (`Ctrl+O`).
2. Read the overview. Each column shows its range, its distribution, and warnings in orange: empty cells, cells that are not numbers, and values that stand out. A board with a bad reading shows up here. The report lists what stands out in each column.
3. Write the limits once, in `checks.toml` beside the table: the least and the most that a column may hold, and how much of it may be empty. Entropy checks the table when it opens. A failed check says how many rows failed and names the first. Click it to go to that row. **Create checks from this table** writes a first file from a good table: review the limits, which come from that table. To write one limit without opening the file, select a column, type its lower or upper limit under **Checks**, and press **Keep in checks.toml**. The limit then counts for every later file of that kind: for `run_12.csv` that is every `run_*.csv`. When the file of checks already names your file, the limit goes there, for all the files that it names. For the format see "Checks for incoming data" below. To see which boards are bad, add `part = "serial"` under `files`, with the name of your column of serial numbers. Above the checks you then read, for example, "2 of 5 parts good, 2 bad, 1 not checked.", and below it the list of the serial numbers: the bad ones first, the worst at the top, then those that are not checked. Click a serial number to go to its row. See "Good and bad parts by serial number" below. When the file or `checks.toml` changes while it is open, the answers are Not checked until Entropy has read it again. That takes a few seconds and no click.
4. If the boards come from two batches, or two fixtures, select a column with numbers and click the text column under **Compare groups**. You get the mean and the 95 % interval of each group, and whether they differ.
5. **Save report…** above the curves (`Ctrl+E`) writes a page that prints as PDF. **Export to Excel…** writes the workbook. Both list each column with its least, most, mean and spread, what stands out, and what was not checked. The result of **Compare groups** is in them too, for the column that is selected. The SHA-256 of the file is at the end.

**Yield and the worst unit:** `entropy yield` gives the yield, and `entropy units` names the worst unit. **Boards from Voltage** shows the same in the window. It follows the files behind each board: when a handover, a capture, `limits.txt` or the serial in `setup.txt` changes, or a new file comes into the folder of a board, the boards are Not checked and are read again by themselves. A board in a new folder is found within a few seconds and counted too. A board whose handover is gone stays on the page as Not read, also after **Read again**, and the yield says how many files were not read. If you took a board away on purpose, open the folder again with **Other folder…**. When a limit passed on a top or a bottom that may be cut off, the warning of Voltage stands under the boards: look at that channel on the scope. It changes no result. Process capability (Cpk) is `entropy capability`; for control charts see "Control chart" below.

## What Not checked means
Not checked means Entropy could not decide. It is never a pass. Anything blank, missing or unreadable is Not checked, and the report names it. One exception: in one column of measurements, up to 1 empty or n/a cell in 20 readings is counted and named, and the result stays (see **Limits and capability**). A column that is blank in every row is Not checked, not passed. A line of the file that was not read makes the answer Not checked. In a list comparison, cells that cannot be read the same way on both sides, formulas without a saved result, and sheets that were not compared are Not checked, and "No difference was found." appears only if everything was compared. Exit code on the command line: 5.

Your files are on the left, the tabs in the middle, and the details of the current table on the right. Above every table is the SQL query that it shows. For a file, that is the whole file. Change the query, click **Run**, and the curves below follow.

## Open a table
Click **Open file…**, or give the file name after `entropy-app`. Entropy reads text with commas, semicolons, tabs or spaces, also as instruments write it: title lines above the header, a row of units below it, decimal commas, dates. **Rows** shows a column of dates as dates. Times with a time zone are shown in UTC. Parquet, JSON Lines and a JSON file that holds one array of records open too.

An Excel workbook (.xlsx, .xlsm) opens with each sheet in its own tab. When the workbook changes on disk, the tabs of its sheets get the new values by themselves. SQL queries on these tabs are not supported yet. Save a sheet as CSV for that.

A sheet is read as its CSV would be: a row of units right under the names gives the units. Hidden rows are counted, and Entropy says how many there are and names the first of them. A cell that Excel shows as 4.5% is 4.5 here, in %. If the heading does not say so, write `unit = "%"` beside the limits of that column in `checks.toml`, or put (%) in the heading. Without it the limits are Not checked, because 5 % could be meant as 5 or as 0.05. If only some cells of a column are percentages, nothing is judged on that column.

Lines that were not read are listed below the columns on the right.

## Data overview
- Each column shows its range and the distribution of its values. An orange sign is a warning.
- The warnings are on the right: empty cells, cells that are not numbers, outliers, a sensor that may have stopped, gaps in the time, a time that goes backward.
- Select the box of a column to draw it. The wheel zooms, a drag moves, a double-click zooms to fit. Columns with the same unit share a chart.
- **Use as x-axis** draws the other columns over this one. A column that is the x-axis has no control chart, capability or tests. Entropy takes a first column whose values only rise as the x-axis by itself, also when it is a sorted list of readings. Click **Do not use as x-axis** then.
- **Rows** shows the table. Click a header to sort by it.

## Compare two lists
For two versions of a BOM, a cable list, test results or an I/O list, in Excel or as text.

To try it first, click **Try comparing example lists…** on the start page (or **Two versions of a BOM** under **Examples** on the left) and select where to save it: two small files. They are example data, not a real product.

1. Click **Compare two lists** on the left (`Ctrl+Shift+O`) and select the old and the new file. Or drop both files on the window. Entropy only reads them. If you select both files together, Entropy guesses which one is old from the file names or the file dates. The window and the report say that it is a guess. **Swap old and new** is between the two files.
2. Check the **key column** on the left. Entropy matches the rows by this column, or by several columns together. It suggests a key and gives the reason. The percentage at each column is the share of rows with a unique value. Click a column to add it to the key or to remove it.
3. The right side lists changed cells with their old and new value, added and removed rows, rows and cells that were not checked (**Not checked**), cells that were treated as equal, and the columns. For a BOM with reference designators, the result by designator is first. The result by row is below it. Click a row to read it completely.
4. **Save report** writes a page that opens in the browser and prints as PDF. **Export to Excel** writes the same report as a workbook. Both contain the source files with SHA-256, the key and the settings.

After a correction in Excel, save the file there and click **Reload files**.

**How rows are matched.** Rows are matched by key, wherever they are in the list. A row that only moved is not a change. Rows with a duplicate key are compared as a group. If both lists have the same rows, in any order, they are equal. If not, they cannot be matched. They are listed under **Not compared**, like rows without a key. Add a column to the key to compare them, for example the core to the cable. Removed and added rows that may belong together are listed under **Possible matches** in the report.

**Separators between designators.** "C1, C2", "C1,C2" and "C1;C2" are the same when the designators are the same and in the same order. They are listed under **Treated as equal**.

**Changes by designator.** If a column clearly contains reference designators, such as *C6, C7, R12-R15*, Entropy also compares each designator: added, removed, changed, or moved to another row. The result is the headline and the page **By designator**, with one line for each column that changed. Rows without a designator, such as screws, and rows with a changed quantity but the same designators are counted separately in the headline. The header must name the column (Designator, Reference, RefDes, Parts), and the cells must contain designators. R12-R15 counts as four parts if the quantity is 4, or if no quantity is given. If the quantity is a different number, the report gives both readings and does not compare these parts. The report also lists rows where the quantity does not match the number of designators.

**What counts as equal**

| Cells | Result |
|---|---|
| 1.0 and 1, 1,234.50 and 1234.5, 0,5 and 0.5 | Equal |
| 1.10 and 1.1 in the key, and in columns such as part number, rev, version, serial or issue | Changed |
| Whole numbers with more than 15 digits that differ in any digit | Changed |
| 1,234 and 1234, if the column does not show whether the comma is a decimal or a thousands separator | Not checked. Both readings are given |
| 1.250 and 1250, if only other columns use a decimal comma | Not checked. Both readings are given |
| 1/4-20 and the date that Excel made of it | Not checked |
| Leading, trailing and double spaces, line breaks | Equal. Click the setting to change this |
| abc and ABC, 0012 and 12 | Changed. Click the setting to change this |
| A value and an error such as #REF! | Changed |
| The same error in both files | Not checked |
| A formula without a saved result | Not checked |
| A formula replaced by a typed value | Changed |
| A changed formula with the same result | Listed under **Formula changes**, one line for each column |

Cells that are written differently but were treated as equal are listed in the report, with the reason.

**Columns** can be added, removed, moved or renamed. Entropy recognizes a renamed column by its cells and shows this on the page **Columns**. A header with a changed unit or sign, such as mW and MW, is a difference. Click a column there to compare it by value, as text, or not at all.

**Sheets** with the same name are compared. Sheets without a match are listed. Click one, then the sheet to compare it with. Sheets with differences are listed first. A sheet where something was not compared says "not all checked", also if it has differences. Sheets without differences share one line at the end. Click it to show them. Their notes are in the workbook. Hidden sheets, rows and columns are compared too, and the report names them.

**Rows above the header** are compared line by line, and the sheet names are compared too. See **Outside the table**. If Entropy found the wrong header row, click **−** or **+** at the file. If the lists cannot be compared after that, **Reset to suggested settings** restores the first result.

**"No difference was found."** appears only if everything was compared: all rows, columns, sheets, rows above the header and formulas. Otherwise the report lists what was not compared.

Not supported: .xls files and workbooks with a password. Save them as .xlsx in Excel. Colors, comments and images are not compared. Of number formats, only a unit or currency is compared, where both cells show one in their format: 5 in the format `0 "mm"` and 5 in `0 "in"` is a change.

## Compare groups
If the table has a text column, such as the motor or the batch, select a column with numbers and click the name of the text column under **Compare groups**. With **Box plot**, **Bar chart**, **Control chart** or **Capability** on, a column of a few codes that repeat, such as -1 and 1, or station 1, 2 and 3, is offered too. The control chart, the capability and the histogram take the column that is chosen here as their subgroups. Each group is shown with its mean and the 95 % confidence interval of the mean. The text below says whether the means differ significantly, by how much, with the confidence interval of the difference and the p-value. It also says how many readings of a group were left out because they are empty or not a number. If the readings have two units, or the file was not read whole, the comparison is Not checked.

The groups can have different variances (Welch's t-test). With more than two groups, Entropy tests all of them together (Welch's ANOVA), and then each pair with corrected p-values (Holm). The confidence interval of a pair is not corrected, and the text says so. A rank test (Mann-Whitney) shows whether outliers affect the result. Its p-value is exact if both groups have fewer than 50 values and no value occurs twice. Otherwise it is a normal approximation, and the text says which it is. On the command line: `entropy ranks FILE COLUMN --by GROUP`. The results were checked against R on two of its datasets.

## Curve fit
Select a column, then a model: line, parabola, cubic, exponential, power, logarithm, saturation, sine or Gaussian. Each parameter has a ± value, its 95 % confidence interval. It applies if the model describes the data and the errors are independent, normally distributed and of equal size. For models that are not linear in their parameters it is approximate.

Below the parameters are the residual standard deviation and R². Entropy gives a warning if the residuals keep one sign over long stretches, if a parameter is not significantly different from zero, or if R² is below 0.5.

## Control chart
Select a column and press **Control chart**. Single readings in time order give an individuals chart and a moving range chart. With subgroups you get X-bar and range. Under **Subgroups** choose what they are: the column chosen under Compare groups (words, or whole numbers such as 1, 1, 1, 2, 2, 2), a number of rows that follow each other (type it under **Subgroup size**, or press 2, 3, 4, 5 or 10), or the columns of one row when they are named alike (x1, x2, x3). A column of numbers with decimals, or one whose numbers hardly repeat, gives no subgroups, and Entropy says so. When the file changes and the column of the subgroups is not in it any more, the chart, the capability and the limits of the histogram are Not checked until you choose the subgroups again or the column is back. A row with an empty cell or n/a in that column is in no subgroup. Subgroups across a row are Not checked too when one of their columns is shown in another unit than the others, until all of them are shown in one unit or you choose the subgroups again. The same holds when one more column belongs to the row, such as an x4 in the next file: choose the subgroups again to take it in. The centre line is the mean, and the limits are three standard deviations within the subgroups from it, the same spread that `entropy capability` uses. With subgroups it is the pooled standard deviation. **R-bar** and **S-bar** take it from the average range or the average standard deviation instead (`--within rbar`, `--within sbar`), and the answer names the way that was used. R-bar takes subgroups of up to 10 values. A point that breaks a run rule is marked, and the first line says how many do and the first of them, for example "3 points break a run rule. First: row 41, beyond 3 sigma". Rules checked: beyond 3 sigma, 2 of 3 beyond 2 sigma on one side, 4 of 5 beyond 1 sigma on one side, 8 in a row on one side. These are the four Western Electric rules. The ranges get rule 1 only. Nelson's rules 3, 4, 7 and 8 (a trend of 6, 14 alternating, 15 within 1 sigma, 8 beyond 1 sigma on both sides) are not checked. On the command line: `entropy control FILE COLUMN [--by COLUMN | --size N] [--json]`, or `--across A,B,C` in place of the column, exit code 1 when a point breaks a rule. The saved report and the Excel file hold the chart's points and limits.

**Limits that are held.** A chart that takes its limits from all its readings lets a drift widen them. To judge new readings, take the limits from a stable stretch: under **Control chart** type a number of rows (25), or a date for the rows before it (2026-12-14). The rows after them get PASS, FAIL or Not checked, on the screen and in the saved report. **Save limits…** writes the limits to a file, and **Use saved limits…** judges another file against them: the column must have the same name and unit, also where a column of units beside it, such as `Iq_unit`, gives the unit of the rows. A file of limits that was saved before that unit was kept in it is read, and a note says what was not compared. It is Not checked when only the column of units of the new file gives a unit. On the command line: `entropy control FILE COLUMN --first 25`, `--before 2026-12-14`, `--save-limits limits.json` and `--limits limits.json`. The limits need at least 20 readings, and with subgroups at least 5 of them. Handbooks ask for 20 to 25 points, and with fewer the answer says so. When a point of the rows that give the limits is itself beyond 3 sigma, nothing passes on them. For a date, the table needs one column of dates in rising order, or name it with `--dates`. A run of the run rules may begin in the rows that gave the limits. A file of limits that was changed or cut is not used.

## Limits and capability
Select a column and press **Capability**. Under **Limits** type the lower limit, the upper limit and the target, in the unit of the column. One limit is enough. **1.33** and **1.67** set the index that is asked for, or type another. What you type is kept on this computer for this file and column, and the saved report says it. No other file is needed. An empty box takes the limit from `checks.toml`, if there is one, and the line under the boxes says where each limit came from. **Keep in checks.toml** writes the lower and the upper limit into the file of checks. The first sheet of a workbook has this button, and the later sheets and the result of a query do not: save such a table as CSV with **File, Export table**, open that file and type the limits there. When the subgroups are the columns of one row (x1, x2, x3), every one of these columns gets them, and the line under the button names the columns. The histogram, the capability and **Mean on target** use the same limits. A text that is no number, or a lower limit that is not below the upper one, is Not checked with the reason.

**A row without a value** (an empty cell, n/a, or a word such as OVER) does not end the study, and it is never left out in silence. Entropy lists every such row under **Rows left out**. When all of them are empty or n/a, and they are at most 1 in 20 readings, the result stays: the first line of the study says how many there are, and the page names the rows. With more of them, with a word, or with NaN, NA, null, None or a dash, the answer is Not checked until you type why they are left out: such a cell may be a reading that went wrong. When a query of your own gives a table with blank cells, Entropy does not know what was in the file, so it asks for the reason too. A Parquet, JSON or SQLite table that you open whole follows the rule for files. `entropy testfile` writes the word null for a reading that went wrong in the test system, such as a timeout or NaN, so it needs a reason. Then the study goes on, and the report names the rows and the reason. **Mean**, **Normality**, the histogram with limits and an ordinary control chart follow the same rule, and each says how many cells are empty. A row that has a value and no subgroup is Not checked: enter the subgroup in the file, or type why the row is left out. Limits that are held or saved always need the reason. The reason counts for these rows and readings only: when the file has other ones, type it again. Look at a word such as OVER first. It may be a reading that was out of range, and then the part is bad. On the command line: `--leave-out "gauge not connected"`.

The smaller of Cpk and Ppk is held against the required index. When the requirement names one of them, `entropy capability FILE COLUMN --index ppk` (or `cpk`) judges that one alone. The answer says which one was judged, and shows both. A value beyond a limit is a FAIL whatever the index is, and the answer says how many there are. With fewer than 30 values, or with values that are clearly not normal, the indices are shown and the answer is Not checked. The same holds for a process with a point beyond 3 sigma on its control chart, unless it is a FAIL. When chance can explain the point, a named person can write why it stays (see The study to hand in), and then the answer is a PASS with that name and reason.

**A gauge study with a requirement.** `entropy grr` holds the larger of the two percentages against 10 % and 30 %. `--judge tolerance` or `--judge study` judges the one that the requirement names. `--operators-min 3`, `--parts-min 10` and `--trials-min 3` say how large the study must be: with fewer the percentages are shown and the answer is Not checked.

**The gauge table and its page.** A long table has one reading in each row: `entropy grr FILE --part Part --operator Operator --value Reading`. A wide table has one row for each part and one column for each operator and trial, named like A1, A2, B1, B2 or "Ann trial 1": `entropy grr FILE --part Part`. Entropy prints how it read each column. When the table has other columns too, name the ones with readings: `--readings A1,A2,B1,B2`. With `--to study.html` or `--to study.xlsx` the study is a page or a workbook to hand in, with the answer, the shares, the ANOVA, the averages, the ranges with their upper limit, every reading, and the SHA-256 of the file. A row under the table that is named Range, Average, Max or the like is no part, and a column such as Avg 1 is no operator. The answer is then Not checked, with the name and the row, because a Range near 0 read as a part makes a bad gauge look good. Take the row out, or give it another name if it is a part. The gauge study is on the command line only.

**A summary under a table of readings.** When the last rows of a table are named Average, Range, Total or the like in another column, their numbers are no readings. The same holds for a name such as "Mean of 25" or "Average (n=25)", and for a sign such as x̄. Capability, the study, held control limits, a fitted curve and the rank tests then say Not checked and name the row. An ordinary control chart is still drawn, with a note.

**The study to hand in.** The first question is whether the process is stable. When a point is beyond 3 sigma on the control chart of the values, or of the ranges of the subgroups, there is no PASS until a named person writes what was checked and why the point stays. That name and reason stand in the first line of the report. Fewer than 10 points are too few to say it, and the page then says that it is not shown. Chance alone puts about 1 point in 370 of a stable process beyond 3 sigma, and the more points there are, the more often that stops a good study: about 3 % of the studies with 10 single readings, 13 % with 50, 24 % with 100 and 42 % with 200. With 25 subgroups of 5 it is about 17 %. This is worked out for normal values and known limits, and is a little more than what happens with the limits of the study itself. The study gives no PASS on its own then. It says how many points there are and how often chance does this, so that you can judge it. Subgroups make fewer points, so for the same parts they stop a good study less often. The other run rules are listed and do not hold back a PASS.

**A point beyond 3 sigma that stays.** Look at the part, the gauge and the log for that row. If you find a cause, remove it and measure again. If you find none, write what you checked and your name: in the window in the box **Points beyond 3 sigma** under **Capability**, on the command line with `--points-stay "2" --because "part and gauge checked again, same value" --who "A. Smith"`. This works for `entropy study` and `entropy capability`. Name exactly the rows or subgroups that are beyond 3 sigma, no fewer and no more. The answer is then "PASS. The smaller of Cpk and Ppk is 1.61, 0.28 above the 1.33 asked for. 1 of 100 points is beyond 3 sigma and stays: row 2. A. Smith looked at it: part and gauge checked again, same value." The page lists the point, its value, how far out it is, the reason, the name and the date. The window keeps the reason with the points and their values, so a new file needs a new reason.

Entropy accepts no reason when the chart shows more than chance explains. Each check alone refuses about 1 good study in 20 by chance. There are several checks, so together they refuse more: of the good studies with 100 readings about 75 % pass with no reason, and about 88 % when each point that chance explains is given one. A point is too far out: 3.14 sigma with 30 readings, 3.28 with 50, 3.47 with 100, 3.76 with 300, 3.88 with 500 and 4.05 with 1000. With subgroups the means and the ranges are counted together for this, and each single reading is looked at too. There are too many points beyond 3 sigma: 2 with 30 to 125 readings, 3 with 300, 4 with 500 and 7 with 1000. The mean moves during the study. The spread changes during the study. For the last two the study is cut into 10 equal stretches in the order of the file, or 5 with fewer than 50 points. Neighbouring readings, or the subgroups, are compared as well. The answer then says "the process is not stable" with the reason, and a name does not change that. A reason is also not accepted with fewer than 10 points or with more than 10 values in a subgroup. The answer `"stable"` in `--json` is `null` for a point that stays, and `"points_stay"` has the rows, the values, the reason and the name.

**What else counts.** A value beyond a limit is a FAIL, stable or not. **Save study…** under **Capability** writes one page to print and sign: the answer, the control charts, a normal probability plot with the Anderson-Darling test, the histogram with the limits, Cp, Cpk, Pp and Ppk with their 95 % limits, the parts per million seen and expected, the rows left out with the reason, and the SHA-256 of the file. Part, gauge and name are lines to write on. On the command line: `entropy study FILE COLUMN --least X --most Y --to study.html`, with `--part`, `--gauge` and `--who`. `entropy capability` gives the indices and the answer without the page. A point beyond 3 sigma holds back its PASS too, until a named person says why it stays: the result is Not checked with the reason (exit code 5), and a FAIL stays a FAIL. In three cases the study is Not checked and `entropy capability` can still say PASS: the chart has fewer than 10 points, the subgroups have more than 10 values, so there is no chart of their ranges, or the values are not normal by the Anderson-Darling test. A note then names the reason and says that the study gives no PASS. When a point beyond 3 sigma stays, `entropy capability` gives no PASS in these cases either. The study always judges the smaller of Cpk and Ppk, so with `--index` the two can differ as well.

**Values that are not normal.** Flatness, runout and roughness are skewed by nature, and Cpk does not hold for them. Choose a curve under **Capability**: **Closest that fits**, lognormal, exponential or Weibull (`entropy study ... --curve closest`). Entropy fits the curve, tests it, and draws the values on a probability plot: when they follow the line, the curve describes them. A curve that the values reject is never used. From 50 to 5000 values are needed. The control chart then holds the normal scores of the values, because the limits of a chart hold for normal values.

There are two methods for Pp and Ppk of a curve, and they give different numbers for the same parts. The page names the one that is judged and shows the other beside it. Use the method that your customer or your procedure names. The **percentile method** (ISO 22514-2) compares distances: from the median to the limit, and from the median to the point with 0.135 % beyond it. The **Z-score method** (`--method zscore`) compares shares, so its Ppk agrees with the expected parts per million. If neither is named, take the Z-score method when the share of bad parts matters, and write down which one you used.

**The 95 % limits of the indices.** Those of Cp and Pp come from the chi-square curve, those of Cpk and Ppk from Bissell's formula. The page and the window name the method beside each. They hold for normal values, so a fitted curve has none.

The 95 % limits of Cp and Pp are exact for the pooled and the overall deviation. Those of Cpk and Ppk, and all that rest on R-bar, S-bar or the moving range, are close and not exact. When many values are equal, the rounding of the gauge alone can fail the Anderson-Darling test, so the page says it as a doubt and does not hold the PASS back for it.

## Histogram
Select a column of numbers and press **Histogram** to see how its values are spread: bars of counts. The number of bins comes from the Freedman-Diaconis rule (a width of 2 x the interquartile range / the cube root of n), held between 5 and 60 bins, and the window says the rule and the bin width. **Fewer bins** and **More bins** override it, and **By the rule** goes back. A bin includes its left edge and not its right one, except the last, which also includes the maximum. The limits that you type under **Limits**, or the least and the most of `checks.toml`, are drawn as lines, and the page says how many values are outside each and what share that is, in the shared words: PASS when none is outside, FAIL with the count outside, Not checked when cells were not read and none is outside. A few empty cells are counted and named, and do not hold back a PASS. With both limits it also shows Cp and Cpk, the same ones as **Capability**. Under the bars: n, mean, median, standard deviation, min, max, and how many cells were not numbers, named as not read or empty. They are never counted in a bin and never taken for zero. A column that does not vary is one bin, and says so. On the command line: `entropy hist FILE COLUMN [--bins N] [--lsl X] [--usl Y] [--leave-out REASON] [--json]`, for example `entropy hist bore_diameter.csv "diameter" --usl 25.05`. Exit code 0 when no value is outside a limit, 3 when values are, 5 when cells were not read. The saved report and the Excel file hold the bins table, the summary and the answer for the limits.

**Not in the window:** a fitted distribution (`entropy distfit` on the command line says which one fits), and a box for the number of bins (use the buttons). A column of words is not binned, and limits are never guessed.

## Box plot
Select a column of numbers and press **Box plot**. It shows the median, the quartiles, the whiskers and the outliers, with n for each box. Choose a column of words, or a column of a few codes such as -1 and 1, under **Compare groups** to get one box for each group, at most 40, on one scale. A table that is mostly words, and that is cut or damaged (no line end at the end, a quote left open, a row with another number of cells), says so at the top of the table and under the box plot and the bar chart, and no limit or test is passed or failed on it, in the window or on the command line. None, NA, null, - and ? in a column of words are groups of their own, and the plot says so. Outliers that lie very close together share one ring, and the words under the plot name the ten lowest and the ten highest when there are more than twenty. The quartiles are type 7, as in R, NumPy, Excel's QUARTILE.INC and `entropy percentile`; Tukey's hinges are not used, so with few values a box can differ a little from one drawn with them. A whisker reaches the farthest value within 1.5 x IQR of the box, and a value beyond is an outlier, drawn as a ring: these are the outliers of `entropy outliers` with its default rule. The window says this method, and so do the copied text and the report. Cells that are not numbers are left out and counted, named as not read or empty, and so are rows with a number and no group; none is taken for zero. A group with no number gets no box and is named. A column of words, a column with no numbers, one number only, and a group column with more than 40 values each say why there is no box. **Copy result** puts the plot as text on the clipboard, drawn in signs and written out. On the command line: `entropy box FILE COLUMN [--by COLUMN] [--json]`. Exit code 0 when every cell is in a box, 5 when cells were left out or the file was not read whole, 2 when there is no box plot.

## Bar chart
Select a column and press **Bar chart**. A column of words gives the rows of each word. A column of numbers with a column of words or of a few codes chosen under **Compare groups** gives the rows of each group, or with **Mean of** the mean of the column in each group with its count, such as "33.18182  n 11 of 12 rows". A column of numbers alone gives the rows of each value, for codes such as -1 and 1. The bars stand **Largest first**, **Smallest first**, **By name** or **As in the file**; a group with no number has no mean and stands last. None, NA, null, - and ? in a column of words are categories of their own, and the chart says so. Rows with no category (an empty cell), and in a mean rows with no number, are left out and counted. A column with more than 100 values is refused: it is a measurement or an id, and Histogram shows how it is spread. **Copy result** puts the chart as text on the clipboard. On the command line: `entropy bars FILE CATEGORY [--mean COLUMN] [--sort largest|smallest|name|file] [--json]`. Exit code 0 when every row is in a bar, 5 when rows were left out or the file was not read whole, 2 when there is no chart. A column of dates is named by its dates, and is offered no other unit.

**Spectrum** shows the frequencies in a signal, and lists the strongest with their amplitude.

**How it was checked:** against the NIST reference data for statistical software. A line (Norris), a parabola (Pontius), a saturation curve (Misra1a, BoxBOD) and a power (DanWood) agree with the certified values in 5 to 11 digits.

## SQL queries
Every open file has a name in SQL. `Ctrl+N` creates a new query, `Ctrl+Enter` runs it. Click a column on the left to insert its name. While you type, a list suggests tables, columns and functions. **Tab** inserts a suggestion. **Enter** inserts one only after you select it with the arrow keys. Otherwise it starts a new line. **Ctrl+Space** opens the list.

A whole number divided by a whole number gives decimals: 3 / 100 is 0.03, in the window, on the command line and in a pipeline. PostgreSQL and SQLite give 0 there. For the whole part, write `floor(a / b)`. A query that groups by such a quotient, or compares it with `=`, says so under its answer.

**Numbers that are text.** One cell such as OVER or a code such as 007 makes text of a column, and so do quotes in a JSON file. By its letters 100 is less than 25. A query that compares such a column with a number by size is not answered, and no file is written. The same goes for its largest, its smallest and its order when the letters could give a wrong one. Cells with the same text behind their number, or none, are only put in order when their letters stand in the order of the numbers: 9 VDC and 100 VDC are refused, and 12, 12A and 14 are not. Values with different prefixes, such as 1M and 22k, are refused. Dates and times such as 9/1/2026 and 9:30, and numbers with different units, are answered with a note where the letters give another order, and a check does not pass with it. All numbers of such a cell count, from left to right, so 9/2/2026 beside 9/10/2026 gets the note, and so does 1.9.0 beside 1.10.0. Dates with the year behind, such as 25.12.2026, 12/25/2026 or 12/2025, with or without a time, get it when time has another order than their letters. A first number over 12 in one of them says that the day is in front, and a second one over 12 that the month is. When neither is there, the note comes if one of the two readings has another order, and when both are there, it always comes. So 01/15/2026, 02/03/2026 and 11/30/2026 get no note. A month and a year such as 05-2001 count as a date unless a part number such as 05-1001 is in the column too: a first number from 1 to 12, the same sign, and four digits that are no year from 1900 to 2199. 0000, 2999, 3000 and 9999 are taken for blanks. A version whose last number is 1900 to 2199 is taken for a date when its first two numbers can be a day and a month. So 1.10.2041 beside 1.9.2050 gets no note, since October 2041 is before September 2050. Cells that are written in different ways are held against each other by their first number only. So 9-Feb-2026 beside 10-Mar-2026 gets the note, and so does 9:00 AM beside 10:00 PM. 2-Feb-2026 beside 3-Jan-2026 and 1:00 PM beside 9:00 AM do not, though their letters are wrong. Neither do years of two digits, such as 01/02/25 beside 02/01/24, nor 1.9 beside 1.10 and 03.2026 beside 12.2025, which are read as decimals. 1.10.1 beside 1.9 gets none, and neither do fractions of an inch such as 1/2 beside 1/4 or 1/2" beside 3/8", while 1/16 beside 1/8 gets one that it does not need. Behind a letter, as in 74HC00, in a list with a minus such as 48.1,-10, and in a cell of more than 200 letters, only the first number is looked at. A column of UUIDs can get the note though nothing is wrong with it. For dates write `to_date(day, '%m/%d/%Y')`, and with a time `to_timestamp(day, '%m/%d/%Y %H:%M')`, in the format of the cells. A month and a year such as 12/2025 need a day: `to_date('01/' || due, '%d/%m/%Y')`. A cell that cannot be read so, such as 25/12/2026, ends the query with an error. But 03/04/2026 can be read both ways: with the wrong format it is another day, and nothing says so. A unit with a digit in it, such as mm2, gets the note too: its order, its smallest and its largest are not refused for it. For the order the whole column is read, and it is judged only when two or more of its cells, and at least half of the filled ones, begin with a number. Text that the query joins or pads, with `||`, `concat` or `lpad`, is not looked at, unless the column holds numbers beside other text. With `substr` or `trim` the cells of the column are looked at as they stand. For the numbers in the column write `try_cast(amps as double)`, and for its letters `cast(amps as varchar)`. Where 9,5 has a decimal comma, write `try_cast(replace(amps, ',', '.') as double)`, and where 1,000 is a thousand, `try_cast(replace(amps, ',', '') as double)`. `try_cast` leaves out a cell with a unit or a prefix, such as 12 A or 1k. Where all cells have the same unit, as 9 A and 100 A do, take it off first: `try_cast(regexp_replace(trim(amps), ' *A$', '') as double)`. A prefix cannot be taken off so simply, since 1M is more than 22k: write such numbers in one unit in the file. `entropy sql` and pipelines do the same.

**A row of units.** When the row right under the names holds units, such as s, V, degC, Vdc or Second, Volt, a query does not count it as a row. The other cells of that row may be empty or a word such as Sequence, and numbers have to stand under the units. A note beside the answer says which line was taken as units and what they are. A row of words in a table of words stays a row. A unit counts in the case that it has: nA and kPa are units, and NA and KPA are not. Words that are written out, such as Volt, may be in any case. NA, N/A, nan, null, none and a dash are never units, so a first reading of NA is a row. Beside a unit, as in s and N/A, it can say that its column has none. One exception: under two or more names, a first row with nothing but dashes over a table of numbers is read as units that are not there, and is left out. A title line above the names is left out too when there is such a row. A column that is headed Source over a unit has the name of that unit, such as Second. In commands and in `checks.toml` you can also name a column by its written-out unit, such as Volt, when only one has it. Where the SQL engine has to read the file alone, as with a very large file or one with lines of different widths, it would count the row, so the query is refused. Take that line out of the file.

**Versions.** 1.10 is another revision than 1.1, and as numbers they are one. A column with a cell such as 1.10 is text when its name says that it counts versions or names a thing: rev, revision, ver, version, firmware, fw, issue, drawing, part number, sku or serial. A name that ends in rev, revision, ver, version or fw is one, such as `current_rev` or `uC_fw`. Only names that begin with `V_fw`, `I_fw`, `Vf_fw` or `If_fw`, in any case, are not, such as `V_fw_max`: they are a forward voltage and current, unless the name ends in rev, revision, ver or version. A word in brackets behind the name, as in `Rev (PCB)`, says which one is meant and changes nothing. A name with a unit or a quantity in it, such as `fw_v` or `rev (rpm)`, is none otherwise. This holds in queries, joins and exports. Then every column of the same kind in the other text files of the same query is text too. A note beside the answer says so. A whole version is written 2 in a query, also where the file has 2.0, so that both are found as one. Write `rev = '1.10'` and `rev = '2'`, and `try_cast(rev as double)` for the number. Every other column stays numbers. Where 1.1 and 1.10 both stand in one, or its name can mean a version (release, sn), a note says that they are one number there. If they are versions, call the column rev or version in the file. A column of text with such a name in a JSON or Parquet file is then written the same way too, so that "2.0" there is found beside 2. Only a query in the window leaves it as it is. Numbers in these files stay numbers, and a database is kept as it is. When numbers are held against a column of text, a note says so and a check is Not checked. The same goes when a column of versions is compared, joined or looked for (IN, INTERSECT, EXCEPT) in one that is not written the same way, such as one of a database or one named obsolete, and a whole version stands in the two as 2 and as 2.0. A UNION of two such columns is not looked at.

```
select motor, avg(amps) as mean, count(*) as runs
from flight_log_12 join names using (motor)
group by motor
```

Files of different types can be joined. **File, Export table** writes the complete result as CSV, Parquet or an Excel workbook (.xlsx, up to 1,048,575 rows). An example and a sheet of a workbook can be exported too, with the unit in each column name. The window shows the first 100,000 rows of a query, and up to 1,000,000 rows of a Parquet, JSON or SQLite table that you open whole. The file contains all of them. A file that is open in Entropy is never written over: choose another name. The engine is Apache DataFusion. While a query runs, the Run button is **Stop**: it ends the query, and the tab keeps what it showed before.

**When a file behind a result changes.** A result of a query, and a table of a SQLite file, is not read again by itself, because a query can take long. When a file that it was read from changes, a line over the table says that the result is from before the change. Its limits and tests are then Not checked, and it is not exported, copied or put in a report until you click **Run** again. If the line asks you to open a text file again first, do that: SQL still has the older table of it. Entropy cannot see changes on a Postgres server, so a result from there counts for 10 minutes. After that it is Not checked in the same way until you click **Run**. A table with predictions that was made from it gets old too: run the query again, then make the predictions again. A model that you trained on the result can still be saved until you click **Run**. A change within the 10 minutes is not seen. When you run the same query again, the charts and tests that were on stay on, and so do the subgroups and the curve. When the new result has the same columns, your choices under **Models** stay too, and you train the models again. When Entropy cannot pick the same column again, it switches the charts and tests off.

**A reading that went wrong stays marked.** A cell such as null, NaN or a dash needs a reason before a check can pass. In a file that Entropy writes it is never an empty cell. **Export table** of a whole table keeps the word. A query gives only blank cells, so when a table that it names has such a cell, each blank cell of the answer is written as null. In a Parquet file, a column of numbers has NaN there. A row that your query leaves out is not in the file. Tables on a Postgres server are not searched for such cells.

## Databases
A SQLite file opens like any other file, with its first table whole. Each of its tables has a name in SQL. The link button above the list connects to a Postgres server with an address such as `postgres://you@host/database`. The password comes from `PGPASSWORD` or your Postgres password file. Entropy does not store it. Connections to other computers are encrypted. A server opens with the first 1000 rows of its first table. When the table has more rows, these 1000 are not judged and not exported: delete `limit 1000` in the query and click **Run**.

Only the columns and rows that a query needs are read. A query only reads. One command writes: `entropy put` writes an answer into a table of a SQLite file or a Postgres server that you name.

## Pipelines
A `.flow` file defines the steps and their order:

```toml
name = "Flights of the day"
every = "day 06:30"

[[step]]
name = "fetch"
run = "python fetch.py"
retry = 2
limit = "10 min"

[[step]]
name = "clean"
needs = ["fetch"]
from = ["raw.csv"]
sql = "select * from raw where amps > 0"
to = "clean.parquet"

[[step]]
name = "no gaps"
needs = ["clean"]
from = ["clean.parquet"]
check = "select count(*) = 0 from clean where rpm is null"
```

A step runs a command, runs an SQL query, or checks a result. Steps that do not depend on each other run at the same time. If a step fails, only the steps that need it are not run. A new file replaces the old one only when it is complete. Every run is recorded.

A `run` step is a program with your rights, so Entropy asks before it runs one. In a Git repository your yes is for the project: all Quarter apps share it, and another project put in the same place asks again. Without Git it is for this pipeline as it is now: when the file changes, or another one lands beside it, Entropy asks again. A command that starts a script beside it (`python fetch.py`) is covered by the text of the pipeline, not by that of the script. In your home folder, Downloads, Desktop and the temporary folder no yes is kept, so there it asks each time. On the command line, open the pipeline in Entropy once and say yes, or add `--trust` for one run. A pipeline that only reads and checks tables does not ask.

The file in `to` lies in the folder of the pipeline or in a folder below it: a whole path, `..`, a hidden name and a link that leads out are refused. Before a pipeline writes over a file that it did not make itself, Entropy asks. The files that it made are remembered in your settings, so its own output is replaced without a question. Before a pipeline connects to a database server for the first time, Entropy names the server and asks; the yes is kept for that server and port. A server that a pipeline names gets no password from `PGPASSWORD`, and from your password file (`.pgpass`) only one from a line that names that host, and only over an encrypted line. The first run after this update asks once for outputs that are there already. A question in a pipeline only reads: SQL such as `copy ... to` and `create external table` is refused there.

**Start schedule** runs the pipeline at its times while the window is open. `entropy flow FILE --watch` does the same without a window.

## Dashboards and live reports
`entropy dashboard DASH.toml --to PAGE.html` writes numbers, tables and charts from questions over files as one page. `entropy serve DASH.toml` shows the same in a browser, and `entropy write TEXT.md --to REPORT.html` makes a report whose sentences are made from the data. With `--watch`, `dashboard` and `write` make the page again when a file changes.

**A file that keeps growing.** A program may still be writing to a text table or a file of JSON lines while Entropy reads it. Then the answer is over the lines that are whole at that moment, and it says how many they are and the time. A value beyond a limit in these lines is a FAIL. What a value inside its limits gets depends on the run:

- Without `--watch`, `dashboard` and `write` give no PASS. The answer over the lines so far is shown, with the words that the file was still being written. The tile is Not checked, the report says "Careful", and the exit code is 5. A copy that is still going on looks the same as a logger, and the rest may be beyond the limit. Run it again when the file is at rest.
- With `--watch`, and in `serve`, a tile says PASS over the lines so far. The next look replaces it. When the file has come to rest, the answer is over the whole file.

A file that ends inside a line and does not grow may be cut, so it is Not checked.

## Checks for incoming data
Define the limits once for a kind of file. Entropy then checks every file of this kind when it opens. The checks are in `checks.toml` in the same folder:

```toml
[[table]]
files = "flight_*.csv"
rows = 100                 # at least

[table.column.time_s]
rises = true
gap = 0.5                  # largest distance between two rows

[table.column.amps]
unit = "A"
least = 0
most = 40
empty = 1                  # percent, at most; without this line an empty cell under a limit is Not checked

[table.column.motor]
one_of = ["M1", "M2", "M3", "M4"]
```

A workbook or a SQLite file can hold several tables. Without more, the checks are held against the first one, and the others are named as Not checked. To choose, write `sheet = "NAME"` under `files`, in one `[[table]]` for each sheet or table. Two `[[table]]` parts for the same table are refused, so no limit is left out. The other commands, such as `entropy percentile`, answer for the first one and name what they did not read. With `--sheet NAME` a command reads that sheet or table and not the first one, also `entropy check`. Its answer and its exit code are then for that sheet only: the first line says `only "NAME"`, and the sheets that were not checked are named below it. When a column is missing, the message names the sheets that have it.

A heading with a unit, such as `Q1 (degC)`, can be written in the checks with the unit or without it: `[table.column."Q1 (degC)"]` or `[table.column.Q1]`. A name with a space or a bracket needs the quotes. When two columns have the same name without their units, such as `Q1 (degC)` and `Q1 (K)`, a rule for that name is Not checked. Write the whole heading then. The commands take a column in the same way: `entropy capability parts.csv "diameter (mm)"` and `entropy capability parts.csv diameter` are the same, and a name that fits two columns is refused with both of them named. A Parquet or SQLite file keeps the whole heading, so `entropy capability` and the other commands that use the limits of the checks need the rule with its unit there.

A gap that is too large is given with its two rows: "The gap is 1050 s, between row 434 (4330) and row 435 (5380)."

A limit says nothing about rows that are not in the file. When a table is sorted by its first column, or by its time, and one step is more than 5 times the usual one, the answer says where, and which `gap` line to add. The result stays the same.

**Serials that are listed twice or missing.** "All 4 checks passed" for 200 rows does not say that 200 different boards passed. When a column names parts, and its values are listed twice or are missing in a run of numbers, a note under the checks says so: "serial has 197 different values in 200 rows. 3 values are in more than one row: 0023 (rows 23 and 198), 0090 (rows 89 and 199) and 0150 (rows 148 and 200). The numbers run from 0001 to 0200, and 3 of them are not in the column: 0058, 0117 and 0164." The first five of each are named. The result and the exit code stay the same. The note is in `entropy check`, under `notes` with `--json`, in the window, and under Method in the reports. It does not know why a number is missing.

To make it a check, write both lines that the note gives, with the number of boards that the list must have:

```toml
[[table]]
files = "final*.csv"
rows = 200                 # at least

[table.column.serial]
unique = true
```

`rows` alone counts a board twice when it is in two rows. The note comes for a column with a heading such as `serial`, `S/N`, `board`, `unit id`, `DUT` or `PCB number`, or the one behind `part =`, with at least 10 values of which at most 1 in 10 is a repeat. Missing numbers are named when at most 1 in 10 of the run is missing and all values are written alike, such as SN001 to SN200. Entropy cannot see that numbers are missing before the first or behind the last one. A log with many rows for each part gets no note. Neither does a list of retests with a column such as `attempt`, `retest`, `trial` or `run` that tells the rows of one part apart.

**Two units in one column.** When a column named `unit`, `units`, `uom`, `unit of measure` or `unit of measurement`, or `Iq_unit` beside `Iq`, gives two or more units, such as uA and mA, no limit on those numbers is judged: 3.1 mA is under a limit of 2000 uA as a number, and it is 3100 uA. The same goes for a word that is not recognized beside a unit that is, such as `mAmp` beside `uA`, and for rows in mA under the heading `Iq (uA)`. A unit in the heading that Entropy does not know, over rows in one that it knows, is not compared either: `Iq (mcA)` over rows in mA. Words that say how or where a value was taken, such as `(DC)`, `(peak)`, `(set)`, `(certified)` or `(CH1)`, are no units and stop nothing. Capitals, spaces and underscores in the name of the column of units make no difference, and a unit may be written out in the heading: `Iq (microamps)`. The answer is Not checked, with the number of rows in each unit. Convert the rows to one unit first. A dashboard, a report and a check step of a pipeline ask the same, also over Parquet, JSON and databases. `entropy testruns` asks the same across its files: when one run is in uA and another one in mA, no run is held against the limits. In a column named `unit` alone, two words that are both not recognized are read as names and stop nothing. Rows with a blank unit do not stop anything either. A column that is not meant, such as a time, gets its unit in its heading: `time (s)`.

**The check of the unit.** `unit = "uA"` in the checks looks at the heading first, and then at the column of units:

- **Passed:** the heading gives uA, or every row that has a value says uA. Another way to write it in the rows, such as µA or microamps, is the same unit.
- **Failed:** the heading gives another unit, no row says uA and the rows give another unit, or the file gives no unit at all. The answer says how many rows have which unit: "The column unit gives mA in 240 rows."
- **Not checked:** some rows say uA and others do not: "The column unit gives uA in 147 rows and mA in 93 rows. Convert the rows to one unit first." This is also so for rows with a blank unit, for a unit that is not recognized, and when the heading gives uA and the rows say something else.

Entropy does not convert the rows by itself in a check. The other commands that take their limits from the checks, such as `entropy capability`, look only at the heading: write the unit there, `Iq (uA)`, to use a limit with a unit.

A column of 3,290 and 3,451 with no other number of decimals can be 3.29 and 3.451, or 3290 and 3451. Its limits are Not checked, unless a cell is beyond a limit either way: that is a FAIL. One more or one fewer decimal in the export settles it.

**Good and bad parts by serial number.** Name the column of the parts under `files`:

```toml
[[table]]
files = "lot_*.csv"
part = "serial"

[table.column.bore]
least = 9.98
most = 10.02
```

Or click **List parts** beside the result of the checks in the window and choose a column. That choice is for this tab only, and the page says so. The window, `entropy check`, `entropy report` and the saved report then list every part:

- **Bad:** a value of the part is past a limit or fails a rule. You see the characteristic, the value, the limit, how far past it, and that as percent of the band between the lower and the upper limit. The largest percent is first. Parts with one limit only have no percent and come after them.
- **Not checked:** the part has a cell without a value, or a word such as OVER, in a column with a limit. This is also so when `empty` allows blank cells: `empty` is a rule for the table and says nothing about a part. A part with fewer rows than the others is Not checked too: fewer than the most common number of rows (of two that are equally common, the larger one), or fewer than more than half of the parts have. So with two parts, one with two rows and one with one row, the part with one row is Not checked. A rule such as `unique`, `rises` or `gap` compares two rows and names the later one. The part of the later row is bad, and the part of the earlier row is Not checked, because either of the two values may be wrong. When only rows of results such as Average are between two rows, and the step between these two breaks `rises` or `gap`, the parts of both are Not checked. At most five reasons are kept for a part, with the number of the others.
- **Good:** everything that the checks ask of its rows was checked, and nothing failed.

When something is open for the whole table, no part is good: two units in one column, a file that may be cut, lines that were not read, a missing column, too few rows, a table that Entropy changed, or a comma that can be read in two ways. Bad parts stay bad. One exception: when `unit` in the checks is not the unit of the column, no part is bad for a limit of that column, because the limits cannot be compared. Such a part is Not checked with the unit as the reason, and the table fails for its unit as before.

A part can have several rows. It is one part, and its worst row counts. A serial number is read as the file writes it, so 00123 and 123 are two parts. Rows without a serial number are not parts, and they are listed. When such a row has no value in a column of the checks, the missing reading may be of any part, so no part is good. In an export with merged cells the row usually belongs to the serial number above it, but the file does not say so: write the serial number in every row. An empty row at the end, or between parts, changes nothing. Only when other rows without a serial number have readings, the part above an empty row is Not checked. The window, `entropy check` and the reports name each empty row, and each empty line between rows, by its number (of very many, the first ones), because a reading may be missing there. In a table with no column of numbers, `entropy check` and `entropy report` do not name a line with nothing at all in it, not even a comma. A line in such a table that has only commas is an empty row between two rows, and no row below the last one. The window and `entropy check` read it the same way. A row without a serial number that has only n/a in it is not an empty row when the n/a is in a column of numbers, or in a column of the checks: the reading is missing, so no part is good. Rows named Average, Min, Max, LSL and the like are not parts either, and they are listed with their name. When such a row does not meet a rule, the table fails and the line of the parts names the row. When the table fails and no part is bad, that line begins with "The table fails its checks."

The list does not change the checks of the table. With `part` in the checks, the exit code of `entropy check` is 5 when nothing failed and a part is Not checked, or when there is no list of parts, for example because the part column is missing. `entropy report` gives the same code, and a step with `holds` stops the pipeline. This can happen while all checks pass, for example with `empty = 100`. Without `part` the exit code is as before. With `--json` the list is under `parts`, and its rows count from 0, as in the checks.

There are also `kind` ("number" or "text"), `unique`, `optional`, and `only = true` for a table that may not have extra columns. Failed checks are listed above the table. Click one to go to the first row that failed.

**Create checks from this table** writes the first checks from a good table. The limits come from the values in that table, a little wider. Review them. An existing `checks.toml` is never changed. After you edit it, press **Run the checks again**: every open table, and each answer that takes its limits from the file, is worked out with the new limits. The new file has the line `learned = true`, and `entropy check`, the window, the list of parts and the saved report then say: "These limits were made from a table and not typed by a person." It changes no result. Take the line out when you have typed the limits of the drawing.

A step with `holds = "raw.csv"` stops a pipeline if a table fails its checks. It reads the table as `entropy check` does, also a table with only words. For a script, use `entropy check FILE`. Exit code 0: all checks passed. 1: a check failed. 2: something could not be read. 5: nothing failed, and something was not checked, also a part of a lot. With `--sheet NAME` this is the code of that sheet only.

A table that Entropy changed is Not checked, because it is not what was measured. When its checks should be judged all the same, say why: `entropy check FILE --allow-changed "REASON"`. The answer says that the table was changed, and shows your reason. Only a text file such as .csv can hold the note that Entropy changed it: an .xlsx or .parquet file that was made from it cannot.

## Models
**Models** (`Ctrl+4`) predicts one column from the others: the current from throttle and load, or whether a motor fails.

1. Select the column to predict with the button on its right. The boxes on the left select the input columns.
2. Select the test data. **Random rows** is for independent rows. **Later rows** is for time series: the models are trained on the earlier rows. **Grouped by** keeps the rows of one run, flight or part together.
3. **Train models** trains a linear model, a decision tree, a random forest, boosted trees and a small neural network. Each is tested on rows that were not used for training, and compared with a baseline that always predicts the mean or the most common class.

Read the yellow warnings first. They say when no model is better than the baseline, when an input column gives the answer away, and when similar neighboring rows make the scores too good.

- **Show predictions in table** opens the table with the prediction for each row and its error.
- **Save model** writes a `.model` file. To use it, open a table, then open the model file. Entropy warns if rows are outside the range of the training data.
- **Export as C** writes one header file for a microcontroller or a program. It needs no library and no heap memory. If Kernel is installed, the file opens there.

Everything runs on your computer. Training uses up to 50,000 rows, selected at random. The same table always gives the same models.

Without a window: `entropy learn runs.csv --tell amps --test run --save amps.model --c amps_model.h`, and `entropy tell amps.model new.csv`.

## Notebooks
`Ctrl+Shift+N` creates a notebook, and a `.ipynb` file opens as one. The cells run in your own Python: a `.venv` in the folder of the notebook once you trust that folder, otherwise the Python of the computer. A saved notebook asks before its cells run. In a Git repository you say yes once for the project; without Git the yes is for this notebook as you saved it last, and one that was changed outside of Entropy asks again. In your home folder, Downloads, Desktop and the temporary folder it asks each time you open it. A `.venv` is a program that the folder brings, so it waits for trust, as in Kernel. `Shift+Enter` runs a cell and goes to the next.

- The variables are on the right, with type and size.
- After an error, the waiting cells do not run. Entropy shows the line of the error.
- A pandas or polars table can be opened as a table in Entropy, with curves and fits.
- **Stop** ends Python in the middle of a cell and clears all variables. **Restart and run all** starts Python again and runs every cell from the top.
- The files are Jupyter notebooks. Content that Entropy does not support stays unchanged in the file.

## Keys
| Key | Does |
|---|---|
| Ctrl+O | Open file… |
| Ctrl+Shift+O | Compare two lists… |
| Ctrl+N | New SQL query |
| Ctrl+Shift+N | New notebook |
| Ctrl+W | Close tab |
| Ctrl+S | Save (the notebook or the pipeline) |
| Ctrl+Shift+S | Export table as CSV, Parquet or Excel… |
| Ctrl+E | Save report… |
| Ctrl+Alt+S | Versions of this file… |
| Ctrl+Enter | Run query |
| Ctrl+R | Run pipeline |
| Ctrl+1, 2, 3, 4 | Curves, Rows, Spectrum, Models |
| F | Zoom to fit |
| Ctrl+, | Settings |

On a Mac, Cmd takes the place of Ctrl. [All settings and keys](settings.md).

## On the command line
```
entropy lists old.xlsx new.xlsx --excel changes.xlsx --page changes.html
entropy tables before.csv after.parquet --key id
entropy runs --a seed1.json --a seed2.json --b new1.json --b new2.json
```
`lists` compares two lists as described above. Exit code 0: no difference. 1: differences. 5: no difference, but not everything was compared. It never overwrites an existing file. `--key "Cable,Core"` sets the key, `--json` writes the result for a program.

`tables` also reads Parquet and JSON Lines. It lists what was added, removed and changed, by key, and needs the `quarter` command line tool. `runs` compares the results of training runs: with two or more runs on each side, it compares the change with the variation between runs. A value outside its limits gives exit code 3.

`entropy sql "select ..." FILES` runs a query on files and databases. `--to` writes the result to a file. `entropy flow FILE.flow` runs a pipeline, and `--history` lists its runs.
