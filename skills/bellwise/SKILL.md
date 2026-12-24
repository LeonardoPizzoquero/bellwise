---
name: bellwise
description: Find or improve a school timetable with bellwise. Use when the user has a FET (.fet) or XHSTT (.xml) file, asks for a class schedule for a school, or wants fewer gaps, better spread lessons or fewer soft conflicts than FET gives.
---

# Make a school timetable with bellwise

1. Look at the file (install with `pip install bellwise`):

   ```bash
   bellwise info school.fet
   ```

   If it lists rules that bellwise does not know, tell the user now: the timetable may break them.
2. Solve it into another file. Never write over the original:

   ```bash
   bellwise solve school.fet -o result.fet --seconds 60 --json
   ```

3. Read the result:
   - `valid: true`: every mandatory rule is met. Give the optional number and what is behind it, from `broken`.
   - `valid: false`: say which mandatory rules are broken. Try more seconds and another `--seed`. If the same rule stays
     broken, the rules probably contradict each other: name the teachers, classes or rooms with the least freedom.
4. Tell the user how to see it: open `result.fet` in FET and generate. FET shows the timetable, checks it and exports it.

Without a file, collect the data first: days and hours, classes, teachers and when they cannot come, and how many lessons
of each subject each class has. Enter it in FET, or write a small `.fet` file and check it with `bellwise info`.
