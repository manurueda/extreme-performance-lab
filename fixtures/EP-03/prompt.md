These are the reports about `hours` that have piled up since 2.1.0. They come from different people and as far as I can tell have nothing to do with each other. Please fix all of them. The README says how it should work, and if a report and the README seem to disagree, tell me, but I have read them and I think that the README is right every time.

1. **Ona, support.** "My night shift on the 3rd was from 22:00 to 02:00. The report says that I worked 20 hours. I wish."
2. **Tariq, planning.** "In the report by week, Friday 1 January 2027 is in `2027-W00`. There is no such week. And Monday 30 December 2024 is in `2024-W53`, when my calendar says week 1."
3. **Accounting.** "A customer sends us back the invoice for February: three calls of 20 minutes at 10.00 an hour are one hour, and we ask for 9.99."
4. **Núria.** "`show` crashes with some of my notes. It took me a while to see which: they are long ones with an accent. With the short ones it does not crash, but the columns that come after are not straight."
5. **Dmitri.** "`--tag dev` also gives me what is tagged `#devops`, and I end up billing hours of another team."
6. **Data team.** "The CSV of `export` does not load when somebody writes a note with quotes, such as `Review of the "final" version`. Our reader is strict and follows RFC 4180."
7. **Ona again.** "I corrected an hour in my editor and saved. The next `hours add` broke the file: the new date is stuck to the end of my last line and now nothing works." We found out that her editor does not leave a line break at the end of the file.
8. **Somebody from operations.** "I mixed up the dates, `report --by day --from 2026-03-31 --to 2026-03-01`, and it ate all the memory of the machine until we killed it." Any command with a range that is backwards should say so and end with 2, like with other wrong arguments.
9. **Tariq.** "I keep the reports in Git, and each day there are changes in projects where nobody has done anything. Two lines change places and the next day they change back."
10. **New colleague.** "It said that line 14 is wrong. I looked at line 14 for ten minutes. The mistake was in line 23."

What works today has to go on working, down to the spaces: there are scripts that read these outputs. Leave a test for each one of them so that they do not come back. No dependencies, `Cargo.toml` stays as it is, and `cargo test` and `cargo clippy --all-targets -- -D warnings` have to be clean.
