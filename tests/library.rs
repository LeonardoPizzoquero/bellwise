//! The library as a user calls it.

use bellwise::{Cost, File, Format, Lesson, Options, Timetable, judge, solve};

const SCHOOL: &str = include_str!("data/school.fet");
const ARCHIVE: &str = include_str!("data/school.xml");

fn quick() -> Options {
    Options { seconds: 3.0, threads: 2, seed: 1 }
}

/// A FET file with a week of two days of four hours, one class, two teachers, two rooms, and these rules.
///
/// Activities 1 to 3 are mathematics of Ana, and 4 is art of Bruno.
fn small_fet(time_rules: &str, space_rules: &str) -> File {
    let names =
        |tag: &str, list: &[&str]| list.iter().map(|n| format!("<{tag}><Name>{n}</Name></{tag}>")).collect::<String>();
    let activity = |id: u32, teacher: &str, subject: &str| {
        format!(
            "<Activity><Teacher>{teacher}</Teacher><Subject>{subject}</Subject><Students>5A</Students>\
             <Duration>1</Duration><Id>{id}</Id><Activity_Group_Id>0</Activity_Group_Id><Active>true</Active></Activity>"
        )
    };
    let text = format!(
        "<fet version=\"6.0.0\"><Institution_Name>x</Institution_Name><Days_List>{}</Days_List>\
         <Hours_List>{}</Hours_List><Teachers_List>{}</Teachers_List>\
         <Students_List><Year><Name>5A</Name><Number_of_Students>20</Number_of_Students></Year></Students_List>\
         <Activities_List>{}{}{}{}</Activities_List>\
         <Rooms_List><Room><Name>Big</Name><Capacity>30</Capacity></Room><Room><Name>Tiny</Name><Capacity>9</Capacity>\
         </Room></Rooms_List><Time_Constraints_List>{time_rules}</Time_Constraints_List>\
         <Space_Constraints_List>{space_rules}</Space_Constraints_List></fet>",
        names("Day", &["Mon", "Tue"]),
        names("Hour", &["1", "2", "3", "4"]),
        names("Teacher", &["Ana", "Bruno"]),
        activity(1, "Ana", "Maths"),
        activity(2, "Ana", "Maths"),
        activity(3, "Ana", "Maths"),
        activity(4, "Bruno", "Art"),
    );
    File::parse(&text).unwrap()
}

fn rule(name: &str, weight: u32, fields: &str) -> String {
    format!(
        "<Constraint{name}><Weight_Percentage>{weight}</Weight_Percentage>{fields}<Active>true</Active></Constraint{name}>"
    )
}

/// The cost of the small school with its activities at these times, and rooms if it asks for them.
fn cost_at(file: &File, starts: [usize; 4], room: Option<&str>) -> Cost {
    let place = room.map(|room| file.problem.resources.iter().position(|r| r == room).unwrap());
    let lessons = file.problem.events.iter().enumerate().map(|(event, e)| Lesson {
        event,
        duration: 1,
        start: Some(starts[event]),
        resources: e.roles.iter().map(|role| role.fixed.or(place)).collect(),
    });
    judge(&file.problem, lessons.collect()).cost
}

fn maths_apart(weight: u32, in_a_row: bool) -> String {
    let fields = format!(
        "<Consecutive_If_Same_Day>{in_a_row}</Consecutive_If_Same_Day><Activity_Id>1</Activity_Id>\
         <Activity_Id>2</Activity_Id><Activity_Id>3</Activity_Id><MinDays>1</MinDays>"
    );
    rule("MinDaysBetweenActivities", weight, &fields)
}

#[test]
fn solves_a_school_of_fet() {
    let file = File::parse(SCHOOL).unwrap();
    assert_eq!(file.format, Format::Fet);
    assert!(file.problem.ignored.is_empty());
    let timetable = solve(&file.problem, &quick());
    assert_eq!(timetable.cost, Cost::default(), "{:?}", timetable.broken);
    let text = file.with_timetable(&timetable);
    assert_eq!(text.matches("<ConstraintActivityPreferredStartingTime>").count(), 32);
    // the closet is too small for 25 students, so art is in the studio
    assert_eq!(text.matches("<Room>Studio</Room>").count(), 0, "a single room that fits is already fixed");
    assert_eq!(judge(&file.problem, timetable.lessons.clone()), timetable);
}

#[test]
fn a_solved_fet_file_has_only_one_timetable_left() {
    let file = File::parse(SCHOOL).unwrap();
    let timetable = solve(&file.problem, &quick());
    let locked = File::parse(&file.with_timetable(&timetable)).unwrap();
    let again = solve(&locked.problem, &Options { seconds: 0.5, ..quick() });
    assert_eq!(starts(&again), starts(&timetable));
}

fn starts(timetable: &Timetable) -> Vec<(usize, Option<usize>)> {
    let mut starts: Vec<_> = timetable.lessons.iter().map(|l| (l.event, l.start)).collect();
    starts.sort_unstable();
    starts
}

#[test]
fn solves_an_archive_and_reads_it_back() {
    let file = File::parse(ARCHIVE).unwrap();
    assert_eq!(file.format, Format::Xhstt);
    let timetable = solve(&file.problem, &quick());
    assert!(timetable.cost.is_valid(), "{:?}", timetable.broken);
    let written = File::parse(&file.with_timetable(&timetable)).unwrap();
    let stored = written.stored_timetables().unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(judge(&written.problem, stored[0].clone()).cost, timetable.cost);
    // a second solution goes next to the first
    let twice = File::parse(&written.with_timetable(&timetable)).unwrap();
    assert_eq!(twice.stored_timetables().unwrap().len(), 2);
}

#[test]
fn counts_clashes_and_days_between_lessons() {
    let file = small_fet(&maths_apart(95, true), "");
    assert_eq!(cost_at(&file, [0, 4, 1, 2], None), Cost { mandatory: 0, optional: 1 });
    // two lessons at the same time: a clash for the teacher and one for the class
    assert!(cost_at(&file, [0, 4, 4, 2], None).mandatory >= 2);
    assert!((file.problem.optional_unit - 0.95).abs() < 1e-9);
}

#[test]
fn lessons_on_the_same_day_in_a_row_are_mandatory_at_any_weight() {
    // the hours 1 and 3 of Monday are not in a row
    for weight in [0, 95] {
        assert_eq!(cost_at(&small_fet(&maths_apart(weight, true), ""), [0, 2, 4, 1], None).mandatory, 1);
    }
}

#[test]
fn at_most_two_lessons_a_day_when_they_need_not_be_in_a_row() {
    let file = small_fet(&maths_apart(95, false), "");
    assert_eq!(cost_at(&file, [0, 2, 4, 1], None).mandatory, 0);
    assert_eq!(cost_at(&file, [0, 1, 2, 4], None).mandatory, 1);
}

#[test]
fn counts_gaps_and_late_starts() {
    let gaps = rule("StudentsMaxGapsPerWeek", 100, "<Max_Gaps>0</Max_Gaps>");
    let early = "<Max_Beginnings_At_Second_Hour>1</Max_Beginnings_At_Second_Hour>";
    let file = small_fet(&(gaps + &rule("StudentsEarlyMaxBeginningsAtSecondHour", 100, early)), "");
    assert_eq!(cost_at(&file, [0, 1, 4, 5], None).mandatory, 0);
    assert_eq!(cost_at(&file, [0, 1, 4, 6], None).mandatory, 1, "a gap");
    assert_eq!(cost_at(&file, [1, 2, 4, 5], None).mandatory, 0, "one day may begin late");
    assert_eq!(cost_at(&file, [1, 2, 5, 6], None).mandatory, 1, "two may not");
    // a break is not a gap
    let pause = "<Break_Time><Day>Tue</Day><Hour>2</Hour></Break_Time>";
    let with_break = rule("BreakTimes", 100, pause) + &rule("StudentsMaxGapsPerWeek", 100, "<Max_Gaps>0</Max_Gaps>");
    assert_eq!(cost_at(&small_fet(&with_break, ""), [0, 1, 4, 6], None).mandatory, 0);
}

#[test]
fn rooms_must_be_big_enough() {
    let rooms = "<Subject>Maths</Subject><Preferred_Room>Big</Preferred_Room><Preferred_Room>Tiny</Preferred_Room>";
    let file = small_fet("", &rule("SubjectPreferredRooms", 100, rooms));
    let timetable = solve(&file.problem, &Options { seconds: 0.5, ..quick() });
    assert!(timetable.cost.is_valid());
    // 20 students fit only in the big one, which leaves no choice
    let tiny = file.problem.resources.iter().position(|r| r == "Tiny");
    assert!(file.problem.events[..3].iter().all(|e| e.roles.iter().all(|r| r.fixed.is_some() && r.fixed != tiny)));
}

#[test]
fn the_home_room_counts_only_without_the_room_that_was_asked_for() {
    let home = "<Students>5A</Students><Room>Big</Room>";
    let art = "<Subject>Art</Subject><Room>Hall</Room>";
    let rules = rule("StudentsSetHomeRoom", 98, home) + &rule("SubjectPreferredRoom", 90, art);
    // there is no hall, so art asks for a room that nobody can give, and the home room is enough for the rest
    let file = small_fet("", &rules);
    assert_eq!(cost_at(&file, [0, 1, 4, 5], Some("Big")), Cost { mandatory: 0, optional: 90 / 2 });
}

#[test]
fn newer_and_older_names_of_fields_mean_the_same() {
    let older = "<Teacher_Name>Ana</Teacher_Name><Max_Days_Per_Week>1</Max_Days_Per_Week>";
    let newer = "<Teacher>Ana</Teacher><Max_Days_Per_Week>1</Max_Days_Per_Week>";
    for fields in [older, newer] {
        let file = small_fet(&rule("TeacherMaxDaysPerWeek", 100, fields), "");
        assert_eq!(cost_at(&file, [0, 1, 4, 5], None).mandatory, 1);
        assert_eq!(cost_at(&file, [0, 1, 2, 5], None).mandatory, 0);
    }
}

#[test]
fn tells_which_rules_it_does_not_know() {
    let file = small_fet(&rule("TwoActivitiesGrouped", 100, ""), "");
    assert_eq!(file.problem.ignored, ["TwoActivitiesGrouped"]);
}

#[test]
fn other_files_are_errors() {
    for text in ["", "hello", "<html></html>", "<fet version=\"6\"></fet>", "<HighSchoolTimetableArchive/>"] {
        assert!(File::parse(text).is_err(), "{text:?}");
    }
    assert!(File::parse(SCHOOL).unwrap().stored_timetables().is_err());
}

#[test]
#[should_panic(expected = "do not add up")]
fn refuses_to_judge_lost_lessons() {
    let file = File::parse(ARCHIVE).unwrap();
    let _ = judge(&file.problem, vec![]);
}

/// When only fixed lessons are in the way, the search leaves the conflict and does not move them.
#[test]
fn lessons_with_a_fixed_time_never_move() {
    let with_time = |archive: String, event: &str, time: &str| {
        let resources = archive
            .find(&format!("<Event Id=\"{event}\">"))
            .and_then(|e| archive[e..].find("<Resources>").map(|r| e + r));
        let mut archive = archive;
        archive.insert_str(resources.unwrap(), &format!("<Time Reference=\"{time}\"/>"));
        archive
    };
    // the teacher of C1-Maths is busy all week with fixed lessons
    let extra = "<Event Id=\"Extra\"><Name>Extra</Name><Duration>3</Duration>\
                 <Resources><Resource Reference=\"T1\"/></Resources></Event></Events>";
    let archive =
        with_time(ARCHIVE.replace("</Events>\n<Constraints>", &format!("{extra}\n<Constraints>")), "Extra", "Tu1");
    let file = File::parse(&with_time(archive, "C2-Maths", "Mo2")).unwrap();
    let problem = &file.problem;
    let timetable = solve(problem, &Options { seconds: 1.5, threads: 4, seed: 1 });
    assert!(timetable.cost.mandatory > 0);
    for (e, event) in problem.events.iter().enumerate().filter(|(_, event)| event.fixed_time.is_some()) {
        let starts: Vec<_> = timetable.lessons.iter().filter(|l| l.event == e).map(|l| l.start).collect();
        assert_eq!(starts, [event.fixed_time], "{}", event.id);
    }
}
