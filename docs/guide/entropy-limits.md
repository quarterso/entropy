# Entropy: what it never checks

A PASS from Entropy is about the lines you wrote and the files you gave it. It is not a sign-off.

- That the measurement was right. Gauge studies and calibration dates are worked from the files you give, not from the instrument.
- What a column means. `check` holds a table only against the limits in `checks.toml`. Commands such as `control` and `drift` apply the rule that they name.
- A limit that came from a good table as a requirement. **Create checks from this table** describes that table. Review each number. Such checks have the line `learned = true`. `entropy check`, the window and the reports say so until you take it out. Other commands that read limits from the file, such as `capability`, do not say it.
- In `entropy capability`: that the process is stable with fewer than 10 points on the control chart, or in the spread of subgroups with more than 10 values. That the values are normal is checked there by the Jarque-Bera test only. A note says when `entropy study` gives no PASS for one of these reasons. A slow drift with no point beyond 3 sigma stops neither of them. Look at the control chart.
- In `entropy linearity`: that no reading is wrong. A wrong reading can hide a bias, and the answer can still be that no bias is shown. A note names a reading that is about 10 times too large or too small beside the others at its reference. It also names the furthest reading at a reference where the readings scatter over 3 times as much as at the others and chance is an unlikely reason. The note does not change the answer. A smaller slip gets no note, and a slipped decimal point can be missed when the gauge scatters by a tenth of the reference or more. With 2 readings at each reference about 1 good study in 20 gets the note too, and up to 1 in 10 when the references are close together. With 10 readings almost none does. Take 10.
- In `entropy linearity`: that the scatter is the same at every reference. The tests take it as equal. On a gauge whose scatter grows with the size of the part, such as a scale with references from 10 g to 200 g, a large scatter at the large parts can hide a bias at the small ones, and no note says so. Test the small and the large parts in two files, with 5 references or more in each.
- In `entropy mean`, `entropy nominal` and `entropy spreads`: that no reading is wrong. The answer is Not checked when one reading lies very far from all the others, over 6 times their standard deviation and over 1.7 times the step the readings are written in, and the others alone give another answer. In `spreads` that is one reading in each group. Chance does this too: with 5 good normal readings `mean` is Not checked for this reason in about 3 files of 100, and with 10 in about 2 of 1000. A smaller slip is not seen, two wrong readings can hide each other, and with fewer than 5 readings none is looked for.
- In `entropy align`: the unit of a time that is not in brackets in the heading. `t (s)` beside `t (ms)` is refused, but `time_s` beside `time_ms` is not, and neither is `t` beside `t (ms)`. The numbers are then matched as they stand. A word that is not recognized, such as `t (ticks)`, is refused beside a known unit, because it can be any time. Write the unit there, or take the word out of the heading if it is no unit.
- That the person who writes why a point beyond 3 sigma stays has looked at the part. Entropy needs a name and a few words, and it prints both. It cannot know whether the part and the gauge were checked. It refuses the reason when a point is too far out, when there are too many, or when the mean or the spread changes during the study, each at about 1 in 20. That is worked out for normal values that do not depend on each other. For skewed or coarsely rounded values, or readings that follow one another closely, the share can be different.
- Formulas of an Excel file. It does not work them out again.
- That a model is right. Its predictions are estimates, not measurements.

## Good and bad parts by serial number

- This was built with small tables that we wrote. It was not tried with a real export of a lot from a measuring machine or a test system.
- The limits are for a whole column. Limits that are in each row of the table are not used.
- The uncertainty of the gauge is not part of the answer. A value on its limit is good.
- `target`, `fit_r2` and `fit_residual` are judged by other commands. In checks with one of them, no part is good, because that rule is open for the whole table. Leave them out of the checks when you want the list of parts.
- In a workbook or database with more than one table, write `sheet = "NAME"` in the checks. Without it no part of the first table is good, because the other tables were not checked.
- When a serial number is only in the first of several rows of a part, for example in merged cells, write it in every row. The file does not say to which part the other rows belong. One missing reading in such a row leaves no part good. A remark under the table, in a row without a serial number, does the same. So do unused rows of a form that have only a row number or a date filled in.
- In such a table an empty row between two parts makes the part above it Not checked. An empty row at the end is not seen as a missing reading. When no other row without a serial number has a reading, an empty row changes the answer about no part. Look at the rows and lines that the result names as empty.
- A part that was measured again has more rows than the others. In a lot of two parts the other part is then Not checked, because the larger count is used.
- A part that is missing from the file is not in the list. Compare the number of parts with the size of the lot.
- A serial number such as Average, Max, Total or Unit is read as a row of results and not as a part. The result names these rows. When one is past a limit, the table fails and no part is bad for it.

## Readings that went wrong

A cell such as null, NaN, OVER or a dash says that a reading went wrong. A part with such a cell in a column with a limit is Not checked. These cases are still open:

- An SQL query that uses `max`, `avg`, `coalesce` or `case` on a column with such a cell writes a file without the mark. Only the note on the screen says so.
- In JSON, an object that is null leaves its own fields empty after `entropy flatten`.
- A word such as OVER in a text column of a Parquet, JSON or SQLite file is written as an empty cell when a query turns it into nothing.
- Tables on a Postgres server are not searched for such cells.

What it could not decide is shown as Not checked, never as a pass. More in [Entropy: how to](entropy.md).
