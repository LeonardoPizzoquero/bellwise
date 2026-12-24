//! FET: the files of Liviu Lalescu's timetabling program.
//!
//! Each activity is one event with one lesson. The resources are the smallest sets of students (subgroups), the
//! teachers and the rooms.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;

use roxmltree::Node;

use super::{Error, Index, Result, child, children, elements, escape, number, raw, text};
use crate::Timetable;
use crate::problem::{Event, EventRule, Group, GroupRule, Price, Problem, ResourceRule, Role, Shape, TimeList};

const STUDENTS: usize = 0;
const TEACHERS: usize = 1;
const ROOMS: usize = 2;
const ROOM: &str = "room";
/// A limit that nothing reaches.
const NO_LIMIT: i64 = 999;

/// The rules about teachers and students that the reader knows, without who they are about.
const PEOPLE_RULES: [&str; 7] = [
    "MaxDaysPerWeek",
    "MinDaysPerWeek",
    "MaxGapsPerWeek",
    "MaxGapsPerDay",
    "MaxHoursDaily",
    "MinHoursDaily",
    "EarlyMaxBeginningsAtSecondHour",
];

/// The days and hours. In the modes of Morocco and Algeria each day of the file is a half-day.
struct Calendar {
    days: Vec<String>,
    hours: Vec<String>,
    /// The names as written, to give back to FET.
    names: Vec<String>,
    half_days: bool,
}

impl Calendar {
    fn read(root: Node) -> Result<Self> {
        let list = |list: &str, item: &str| -> Result<Vec<String>> {
            let node = child(root, list).ok_or_else(|| Error::new(format!("the file has no <{list}>")))?;
            let named: Vec<String> = children(node, item).map(|n| raw(n, "Name").to_owned()).collect();
            if !named.is_empty() {
                return Ok(named);
            }
            // old files have the names directly in the list
            Ok(children(node, "Name").map(|n| n.text().unwrap_or("").to_owned()).collect())
        };
        let (days, hours) = (list("Days_List", "Day")?, list("Hours_List", "Hour")?);
        if days.is_empty() || hours.is_empty() {
            return Err(Error::new("the file has no days or no hours"));
        }
        let names = days.iter().flat_map(|d| hours.iter().map(move |h| format!("{d}\t{h}"))).collect();
        let trimmed = |list: Vec<String>| list.iter().map(|name| name.trim().to_owned()).collect();
        let version = root.attribute("version").unwrap_or("");
        let half_days =
            text(root, "Mode") == "Mornings_Afternoons" || version.contains("algeria") || version.contains("morocco");
        Ok(Self { days: trimmed(days), hours: trimmed(hours), names, half_days })
    }

    fn len(&self) -> usize {
        self.names.len()
    }

    fn time(&self, day: &str, hour: &str) -> Option<usize> {
        let day = self.days.iter().position(|d| d == day)?;
        Some(day * self.hours.len() + self.hours.iter().position(|h| h == hour)?)
    }

    /// The times of a list such as `<Break_Time><Day>…</Day><Hour>…</Hour></Break_Time>`. Newer files have shorter
    /// names for the fields.
    fn times(&self, rule: Node, item: &str, day: &str, hour: &str) -> BTreeSet<usize> {
        children(rule, item).filter_map(|n| self.time(either(n, day, "Day"), either(n, hour, "Hour"))).collect()
    }

    fn day(&self, day: usize) -> std::ops::Range<usize> {
        day * self.hours.len()..(day + 1) * self.hours.len()
    }

    /// The groups of times of each day.
    fn each_day(&self) -> Vec<TimeList> {
        (0..self.days.len()).map(|day| self.day(day).collect()).collect()
    }

    /// Times in a real day.
    fn day_length(&self) -> i64 {
        (self.hours.len() * if self.half_days { 2 } else { 1 }) as i64
    }
}

/// The first of two fields that is there.
fn either<'a>(node: Node<'a, '_>, name: &str, newer: &str) -> &'a str {
    let value = text(node, name);
    if value.is_empty() { text(node, newer) } else { value }
}

fn texts<'a, 'i: 'a>(node: Node<'a, 'i>, tag: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    children(node, tag).map(|n| n.text().map_or("", str::trim))
}

fn is_active(node: &Node) -> bool {
    !matches!(text(*node, "Active"), "false" | "no")
}

fn is_yes(node: Node, tag: &str) -> bool {
    matches!(text(node, tag), "true" | "yes")
}

/// Years, groups and subgroups. The smallest sets are resources.
#[derive(Default)]
struct Students {
    names: Vec<String>,
    position: HashMap<String, usize>,
    /// The resources in each set.
    members: HashMap<String, BTreeSet<usize>>,
    /// How many people are in each set.
    size: HashMap<String, i64>,
}

impl Students {
    fn read(root: Node) -> Self {
        let mut students = Self::default();
        for year in child(root, "Students_List").into_iter().flat_map(|list| children(list, "Year")) {
            students.read_set(year, &["Group", "Subgroup"]);
        }
        students
    }

    fn read_set(&mut self, node: Node, below: &[&str]) -> BTreeSet<usize> {
        let name = text(node, "Name");
        let mut members = BTreeSet::new();
        if let [next, rest @ ..] = below {
            for part in node.children().filter(|c| c.has_tag_name(*next)) {
                members.append(&mut self.read_set(part, rest));
            }
        }
        if members.is_empty() {
            let new = self.names.len();
            let position = *self.position.entry(name.to_owned()).or_insert(new);
            if position == new {
                self.names.push(name.to_owned());
            }
            members.insert(position);
        }
        self.size.insert(name.to_owned(), number(node, "Number_of_Students").unwrap_or(0));
        self.members.entry(name.to_owned()).or_default().extend(&members);
        members
    }

    fn members(&self, set: &str) -> BTreeSet<usize> {
        self.members.get(set).cloned().unwrap_or_default()
    }
}

struct Activity {
    id: String,
    /// The first activity of the split activity that it is part of, or zero.
    group: i64,
    duration: usize,
    teachers: Vec<String>,
    subject: String,
    tags: Vec<String>,
    sets: Vec<String>,
    students: BTreeSet<usize>,
    people: i64,
}

impl Activity {
    fn read(node: Node, students: &Students) -> Result<Self> {
        let list = |tag| texts(node, tag).map(str::to_owned).collect::<Vec<_>>();
        let sets = list("Students");
        let id = text(node, "Id").to_owned();
        Ok(Self {
            group: number(node, "Activity_Group_Id").unwrap_or(0),
            duration: text(node, "Duration")
                .parse()
                .map_err(|_| Error::new(format!("activity {id} has no duration")))?,
            teachers: list("Teacher"),
            subject: text(node, "Subject").to_owned(),
            tags: list("Activity_Tag"),
            students: sets.iter().flat_map(|set| students.members(set)).collect(),
            people: number(node, "Number_Of_Students")
                .unwrap_or_else(|| sets.iter().filter_map(|set| students.size.get(set)).sum()),
            sets,
            id,
        })
    }
}

/// The rooms that an activity may have.
#[derive(Clone, Default)]
struct Rooms {
    /// It must be in one of each of these.
    required: Vec<BTreeSet<usize>>,
    preferred: Vec<(BTreeSet<usize>, Price)>,
    /// The rooms of its students or its teacher.
    home: Vec<(BTreeSet<usize>, Price)>,
}

impl Rooms {
    /// Turns the home rooms into rules like the others. FET asks for a home room only when the activity does not get a
    /// room that was asked for it.
    fn settle_home(&mut self) {
        if !self.required.is_empty() {
            return;
        }
        let asked = intersection(self.preferred.iter().map(|(rooms, _)| rooms)).unwrap_or_default();
        for (rooms, price) in std::mem::take(&mut self.home) {
            let enough = &rooms | &asked;
            if price.mandatory {
                self.required.push(enough);
            } else {
                self.preferred.push((enough, price));
            }
        }
    }
}

/// What all sets have in common, or nothing without sets.
fn intersection<'a>(mut sets: impl Iterator<Item = &'a BTreeSet<usize>>) -> Option<BTreeSet<usize>> {
    let first = sets.next()?.clone();
    Some(sets.fold(first, |common, set| &common & set))
}

struct Reader<'a, 'i> {
    calendar: Calendar,
    students: Students,
    teachers: Index,
    rooms: Index,
    /// The first resource that is a teacher and the first that is a room.
    first_teacher: usize,
    first_room: usize,
    activities: Vec<Activity>,
    activity: HashMap<String, usize>,
    rules: Vec<Node<'a, 'i>>,
    unit: i64,
    /// Times when nobody has lessons.
    breaks: BTreeSet<usize>,
    /// Times when each resource cannot be used.
    closed: Vec<BTreeSet<usize>>,
    /// Where each activity may begin.
    starts: Vec<BTreeSet<usize>>,
    activity_rooms: Vec<Rooms>,
    problem: Problem,
}

pub(super) fn read(root: Node) -> Result<Problem> {
    let calendar = Calendar::read(root)?;
    let students = Students::read(root);
    let named = |list: &str, item: &'static str| -> Vec<String> {
        child(root, list).into_iter().flat_map(|l| children(l, item)).map(|n| raw(n, "Name").to_owned()).collect()
    };
    let trimmed = |names: &[String]| names.iter().map(|n| n.trim().to_owned()).collect::<Vec<_>>();
    let (teachers, rooms) = (named("Teachers_List", "Teacher"), named("Rooms_List", "Room"));
    let mut activities = vec![];
    for node in child(root, "Activities_List").into_iter().flat_map(|l| children(l, "Activity")).filter(is_active) {
        activities.push(Activity::read(node, &students)?);
    }
    if activities.is_empty() {
        return Err(Error::new("the file has no activities"));
    }
    let rules: Vec<Node> = ["Time_Constraints_List", "Space_Constraints_List"]
        .iter()
        .filter_map(|list| child(root, list))
        .flat_map(elements)
        .filter(is_active)
        .collect();

    let (first_teacher, first_room) = (students.names.len(), students.names.len() + teachers.len());
    let resources: Vec<String> = [students.names.clone(), teachers.clone(), rooms.clone()].concat();
    let count = resources.len();
    let kinds =
        vec![(0..first_teacher).collect(), (first_teacher..first_room).collect(), (first_room..count).collect()];
    let capacity: Vec<i64> = child(root, "Rooms_List")
        .into_iter()
        .flat_map(|l| children(l, "Room"))
        .map(|room| number(room, "Capacity").unwrap_or(i64::MAX))
        .collect();
    let problem = Problem {
        id: text(root, "Institution_Name").to_owned(),
        times: calendar.names.clone(),
        kinds,
        resource_rules: vec![vec![(ResourceRule::NoClashes, Price::MANDATORY)]; count],
        event_rules: activities.iter().map(one_lesson).collect(),
        resources,
        ..Problem::default()
    };
    let mut reader = Reader {
        teachers: Index::new("teacher", &trimmed(&teachers)),
        rooms: Index::new("room", &trimmed(&rooms)),
        first_teacher,
        first_room,
        activity: activities.iter().enumerate().map(|(e, a)| (a.id.clone(), e)).collect(),
        unit: unit_of(&rules),
        breaks: BTreeSet::new(),
        closed: vec![BTreeSet::new(); count],
        starts: vec![],
        activity_rooms: vec![Rooms::default(); activities.len()],
        calendar,
        students,
        activities,
        rules,
        problem,
    };
    reader.read_closed_times();
    reader.limit_starts();
    for rule in reader.rules.clone() {
        reader.add_rule(rule);
    }
    reader.merge_students();
    reader.add_events(&capacity);
    let Reader { mut problem, unit, .. } = reader;
    problem.optional_unit = unit as f64 / 10_000.0;
    problem.ignored.sort();
    problem.ignored.dedup();
    Ok(problem)
}

/// An activity is one lesson, and it needs a time. Leaving it out is worse than any single clash.
fn one_lesson(activity: &Activity) -> Vec<(EventRule<TimeList>, Price)> {
    let duration = activity.duration as i64;
    vec![
        (EventRule::NeedsTime, Price { weight: 3, ..Price::MANDATORY }),
        (EventRule::Lessons { shortest: duration, longest: duration, min: 1, max: 1 }, Price::MANDATORY),
    ]
}

fn weight(rule: Node) -> f64 {
    text(rule, "Weight_Percentage").parse().unwrap_or(100.0)
}

/// The weight in hundredths of a point.
fn hundredths(weight: f64) -> i64 {
    (weight * 100.0).round() as i64
}

/// The largest number that divides all optional weights: with it they become small whole numbers.
fn unit_of(rules: &[Node]) -> i64 {
    fn divisor(a: i64, b: i64) -> i64 {
        if b == 0 { a } else { divisor(b, a % b) }
    }
    let optional = rules.iter().map(|rule| weight(*rule)).filter(|w| *w > 0.0 && *w < 100.0);
    optional.fold(0, |unit, weight| divisor(hundredths(weight), unit)).max(1)
}

impl Reader<'_, '_> {
    /// What it costs to break a rule. Nothing, if its weight is zero.
    fn price(&self, rule: Node) -> Option<Price> {
        let weight = weight(rule);
        if weight >= 100.0 {
            Some(Price::MANDATORY)
        } else if weight > 0.0 {
            Some(Price { mandatory: false, weight: hundredths(weight) / self.unit, shape: Shape::Linear })
        } else {
            None
        }
    }

    fn teacher(&self, rule: Node) -> Option<usize> {
        self.teachers.find(either(rule, "Teacher_Name", "Teacher")).map(|t| self.first_teacher + t)
    }

    fn read_closed_times(&mut self) {
        for rule in self.rules.clone() {
            let not_available = || self.calendar.times(rule, "Not_Available_Time", "Day", "Hour");
            let (resources, times) = match rule.tag_name().name() {
                "ConstraintBreakTimes" => {
                    self.breaks.extend(self.calendar.times(rule, "Break_Time", "Day", "Hour"));
                    continue;
                }
                "ConstraintTeacherNotAvailableTimes" => (self.teacher(rule).into_iter().collect(), not_available()),
                "ConstraintRoomNotAvailableTimes" => {
                    let room = self.rooms.find(text(rule, "Room")).map(|r| self.first_room + r);
                    (room.into_iter().collect(), not_available())
                }
                "ConstraintStudentsSetNotAvailableTimes" => {
                    (self.students.members(text(rule, "Students")), not_available())
                }
                _ => continue,
            };
            for resource in resources {
                self.closed[resource].extend(&times);
            }
        }
        // for students and teachers these times are taken from the starts of their activities
        for room in self.first_room..self.closed.len() {
            if !self.closed[room].is_empty() {
                let times = self.closed[room].iter().copied().collect();
                self.problem.resource_rules[room].push((ResourceRule::Unavailable(times), Price::MANDATORY));
            }
        }
    }

    /// Activities stay inside a day, outside breaks and in the hours of their teachers and students.
    fn limit_starts(&mut self) {
        let hours = self.calendar.hours.len();
        for activity in &self.activities {
            let teachers = activity.teachers.iter().filter_map(|name| self.teachers.find(name));
            let people: Vec<usize> =
                activity.students.iter().copied().chain(teachers.map(|t| self.first_teacher + t)).collect();
            let free = |time: usize| {
                !self.breaks.contains(&time) && people.iter().all(|&who| !self.closed[who].contains(&time))
            };
            let fits = |&start: &usize| {
                start % hours + activity.duration <= hours && (start..start + activity.duration).all(free)
            };
            self.starts.push((0..self.calendar.len()).filter(fits).collect());
        }
    }

    /// The open times of each day of a resource.
    fn open_days(&self, resource: usize) -> Vec<TimeList> {
        let open = |time: &usize| !self.closed[resource].contains(time) && !self.breaks.contains(time);
        (0..self.calendar.days.len()).map(|day| self.calendar.day(day).filter(open).collect()).collect()
    }

    /// The teachers or students that a rule is about.
    fn people(&self, kind: &str, rule: Node) -> Vec<usize> {
        if kind.starts_with("Teachers") {
            (self.first_teacher..self.first_room).collect()
        } else if kind.starts_with("Teacher") {
            self.teacher(rule).into_iter().collect()
        } else if kind.starts_with("StudentsSet") {
            self.students.members(text(rule, "Students")).into_iter().collect()
        } else {
            (0..self.first_teacher).collect()
        }
    }

    /// The activities that a rule about times is about: one, or all that match its filter.
    fn activities(&self, kind: &str, rule: Node) -> Vec<usize> {
        if kind.starts_with("Activity") {
            return self.activity.get(text(rule, "Activity_Id")).copied().into_iter().collect();
        }
        let teacher = either(rule, "Teacher_Name", "Teacher");
        let students = either(rule, "Students_Name", "Students");
        let subject = either(rule, "Subject_Name", "Subject");
        let tag = either(rule, "Activity_Tag_Name", "Activity_Tag");
        let duration = number(rule, "Duration").unwrap_or(0) as usize;
        let members = self.students.members(students);
        let component = number(rule, "Component_Number").unwrap_or(0);
        let is_component = |a: &Activity| match (a.group, a.id.parse::<i64>()) {
            (0, _) | (_, Err(_)) => component == 1,
            (group, Ok(id)) => component == id - group + 1,
        };
        let matches = |a: &Activity| {
            (teacher.is_empty() || a.teachers.iter().any(|t| t == teacher))
                && (students.is_empty() || !members.is_disjoint(&a.students))
                && (subject.is_empty() || a.subject == subject)
                && (tag.is_empty() || a.tags.iter().any(|t| t == tag))
                && (duration == 0 || a.duration == duration)
                && (!kind.starts_with("Subactivities") || is_component(a))
        };
        (0..self.activities.len()).filter(|&e| matches(&self.activities[e])).collect()
    }

    fn listed_activities(&self, rule: Node) -> Vec<usize> {
        texts(rule, "Activity_Id").filter_map(|id| self.activity.get(id).copied()).collect()
    }

    fn add_rule(&mut self, rule: Node) {
        let kind = rule.tag_name().name().trim_start_matches("Constraint");
        if kind == "MinDaysBetweenActivities" {
            self.add_days_between(rule);
            return;
        }
        let Some(price) = self.price(rule) else { return };
        let known = match kind {
            "BasicCompulsoryTime"
            | "BasicCompulsorySpace"
            | "BreakTimes"
            | "TeacherNotAvailableTimes"
            | "StudentsSetNotAvailableTimes"
            | "RoomNotAvailableTimes" => true,
            "ActivitiesSameStartingTime" => {
                let events = self.listed_activities(rule);
                if let [first, rest @ ..] = events.as_slice()
                    && !rest.is_empty()
                {
                    let duration = |e: &usize| self.activities[*e].duration;
                    let equal = rest.iter().all(|e| duration(e) == duration(first));
                    let rule = if equal && price.mandatory { GroupRule::Together } else { GroupRule::SameStart };
                    self.problem.groups.push(Group { events, rule, price });
                }
                true
            }
            "ActivityEndsStudentsDay" | "ActivitiesEndStudentsDay" => {
                let price = Price { shape: Shape::Step, ..price };
                for event in self.activities(kind, rule) {
                    for &students in &self.activities[event].students {
                        let rule = ResourceRule::LastOfDay { event, day_length: self.calendar.hours.len() };
                        self.problem.resource_rules[students].push((rule, price));
                    }
                }
                true
            }
            _ => {
                self.add_preferred_times(kind, rule, price)
                    || self.add_people_rule(kind, rule, price)
                    || self.add_rooms(kind, rule, price)
            }
        };
        if !known {
            self.problem.ignored.push(kind.to_owned());
        }
    }

    /// Activities on different days. Parts of this rule are mandatory in FET whatever its weight is.
    fn add_days_between(&mut self, rule: Node) {
        let events = self.listed_activities(rule);
        if events.len() < 2 {
            return;
        }
        let day_length = self.calendar.day_length();
        let price = self.price(rule);
        if let Some(price) = price {
            let rule = GroupRule::DaysApart { day_length, min: number(rule, "MinDays").unwrap_or(1) };
            self.problem.groups.push(Group { events: events.clone(), rule, price });
        }
        let same_day = if is_yes(rule, "Consecutive_If_Same_Day") {
            GroupRule::Adjacent { day_length, half_length: self.calendar.hours.len() as i64 }
        } else if events.len() > 2 && price.is_none_or(|p| !p.mandatory) {
            GroupRule::TwoADay { day_length }
        } else {
            return;
        };
        self.problem.groups.push(Group { events, rule: same_day, price: Price::MANDATORY });
    }

    fn add_preferred_times(&mut self, kind: &str, rule: Node, price: Price) -> bool {
        let slots = matches!(
            kind,
            "ActivityPreferredTimeSlots" | "ActivitiesPreferredTimeSlots" | "SubactivitiesPreferredTimeSlots"
        );
        let times = match kind {
            "ActivityPreferredStartingTime" => {
                // an empty field means any
                let day = either(rule, "Preferred_Day", "Day");
                let hour = either(rule, "Preferred_Hour", "Hour");
                let hours = self.calendar.hours.len();
                let fits = |t: &usize| {
                    (day.is_empty() || self.calendar.days[t / hours] == day)
                        && (hour.is_empty() || self.calendar.hours[t % hours] == hour)
                };
                (0..self.calendar.len()).filter(fits).collect()
            }
            "ActivityPreferredStartingTimes"
            | "ActivitiesPreferredStartingTimes"
            | "SubactivitiesPreferredStartingTimes" => self.calendar.times(
                rule,
                "Preferred_Starting_Time",
                "Preferred_Starting_Day",
                "Preferred_Starting_Hour",
            ),
            _ if slots => self.calendar.times(rule, "Preferred_Time_Slot", "Preferred_Day", "Preferred_Hour"),
            _ => return false,
        };
        for event in self.activities(kind, rule) {
            if price.mandatory {
                let length = if slots { self.activities[event].duration } else { 1 };
                self.starts[event].retain(|&start| (start..start + length).all(|time| times.contains(&time)));
            } else {
                let times = times.iter().copied().collect();
                let rule = if slots { EventRule::Inside(times) } else { EventRule::Starts(times) };
                self.problem.event_rules[event].push((rule, price));
            }
        }
        true
    }

    fn add_people_rule(&mut self, kind: &str, rule: Node, price: Price) -> bool {
        let prefix = ["Teachers", "Teacher", "StudentsSet", "Students"].iter().find(|who| kind.starts_with(**who));
        let Some(name) = prefix.map(|who| &kind[who.len()..]).filter(|name| PEOPLE_RULES.contains(name)) else {
            return false;
        };
        let field = |tag| number(rule, tag).unwrap_or(0);
        let days = self.calendar.each_day();
        for who in self.people(kind, rule) {
            let open = self.open_days(who);
            let mut rules = vec![];
            match name {
                "MaxDaysPerWeek" => {
                    let max = field("Max_Days_Per_Week");
                    rules.push((ResourceRule::BusyGroups { groups: days.clone(), min: 0, max }, price));
                }
                "MinDaysPerWeek" => {
                    let min = field("Minimum_Days_Per_Week");
                    rules.push((ResourceRule::BusyGroups { groups: days.clone(), min, max: NO_LIMIT }, price));
                }
                "MaxGapsPerWeek" => rules.push((ResourceRule::Gaps { days: open, max: field("Max_Gaps") }, price)),
                "MaxGapsPerDay" => {
                    let gaps = |day| (ResourceRule::Gaps { days: vec![day], max: field("Max_Gaps") }, price);
                    rules.extend(open.into_iter().map(gaps));
                }
                "MaxHoursDaily" => {
                    // an optional rule costs once for each day that is too long
                    let shape = if price.mandatory { price.shape } else { Shape::Step };
                    let max = field("Maximum_Hours_Daily");
                    let limit = |day: &TimeList| ResourceRule::BusyTimes { groups: vec![day.clone()], min: 0, max };
                    rules.extend(days.iter().map(|day| (limit(day), Price { shape, ..price })));
                }
                "MinHoursDaily" => {
                    let min = field("Minimum_Hours_Daily");
                    rules.push((ResourceRule::BusyTimes { groups: days.clone(), min, max: NO_LIMIT }, price));
                    if !(is_yes(rule, "Allow_Empty_Days") || text(rule, "Allow_Empty_Days").is_empty()) {
                        let all = days.len() as i64;
                        let every_day = ResourceRule::BusyGroups { groups: days.clone(), min: all, max: all };
                        rules.push((every_day, Price { weight: price.weight * min, ..price }));
                    }
                }
                _ => {
                    let max = field("Max_Beginnings_At_Second_Hour");
                    rules.push((ResourceRule::LateStarts { days: open, max }, price));
                }
            }
            self.problem.resource_rules[who].append(&mut rules);
        }
        true
    }

    fn add_rooms(&mut self, kind: &str, rule: Node, price: Price) -> bool {
        let Some(about) = ["PreferredRooms", "PreferredRoom", "HomeRooms", "HomeRoom"]
            .iter()
            .find_map(|suffix| kind.strip_suffix(suffix))
        else {
            return false;
        };
        let applies: Box<dyn Fn(&Activity) -> bool> = match about {
            "Activity" => Box::new(|a| a.id == text(rule, "Activity_Id")),
            "Subject" => Box::new(|a| a.subject == text(rule, "Subject")),
            "ActivityTag" => Box::new(|a| a.tags.iter().any(|t| t == text(rule, "Activity_Tag"))),
            "SubjectActivityTag" => Box::new(|a| {
                a.subject == text(rule, "Subject") && a.tags.iter().any(|t| t == text(rule, "Activity_Tag"))
            }),
            // home rooms are for the activities of exactly this set or this teacher
            "StudentsSet" => Box::new(|a| matches!(a.sets.as_slice(), [set] if set == text(rule, "Students"))),
            "Teacher" => Box::new(|a| matches!(a.teachers.as_slice(), [one] if one == text(rule, "Teacher"))),
            _ => return false,
        };
        let names = texts(rule, "Room").chain(texts(rule, "Preferred_Room"));
        let rooms: BTreeSet<usize> =
            names.filter_map(|name| self.rooms.find(name)).map(|r| self.first_room + r).collect();
        for (activity, wanted) in self.activities.iter().zip(&mut self.activity_rooms) {
            if !applies(activity) {
                continue;
            }
            if kind.contains("Home") {
                wanted.home.push((rooms.clone(), price));
            } else if price.mandatory {
                wanted.required.push(rooms.clone());
            } else {
                wanted.preferred.push((rooms.clone(), price));
            }
        }
        true
    }

    fn add_events(&mut self, capacity: &[i64]) {
        self.activity_rooms.iter_mut().for_each(Rooms::settle_home);
        for (e, activity) in self.activities.iter().enumerate() {
            let rules = &mut self.problem.event_rules[e];
            let times = self.starts[e].iter().copied().collect();
            rules.push((EventRule::StartsAt { times, duration: 0 }, Price::MANDATORY));
            let role = |name: &str, kind, fixed| Role {
                name: name.to_owned(),
                kind,
                fixed,
                workload: activity.duration as f64,
            };
            let mut roles: Vec<Role> = activity.students.iter().map(|&s| role("", STUDENTS, Some(s))).collect();
            let teachers = activity.teachers.iter().filter_map(|name| self.teachers.find(name));
            roles.extend(teachers.map(|t| role("", TEACHERS, Some(self.first_teacher + t))));

            let Rooms { required, preferred, .. } = &self.activity_rooms[e];
            if !required.is_empty() || !preferred.is_empty() {
                let mut allowed = intersection(required.iter())
                    .unwrap_or_else(|| preferred.iter().flat_map(|(rooms, _)| rooms).copied().collect());
                allowed.retain(|room| capacity[room - self.first_room] >= activity.people);
                let position = roles.len();
                let flags = |rooms: &BTreeSet<usize>| (0..self.closed.len()).map(|r| rooms.contains(&r)).collect();
                if required.is_empty() || !preferred.is_empty() || allowed.len() != 1 {
                    roles.push(role(ROOM, ROOMS, None));
                    let rule = EventRule::Prefers { role: position, allowed: flags(&allowed) };
                    rules.push((rule, Price::MANDATORY));
                    if !required.is_empty() {
                        rules.push((EventRule::NeedsResource { role: position }, Price::MANDATORY));
                    }
                    for (rooms, price) in preferred {
                        rules.push((EventRule::Room { role: position, allowed: flags(rooms) }, *price));
                    }
                } else {
                    roles.push(role(ROOM, ROOMS, allowed.first().copied()));
                }
            }
            let duration = activity.duration;
            self.problem.events.push(Event { id: activity.id.clone(), duration, fixed_time: None, roles });
        }
    }

    /// Students with the same activities become one resource. Those whose activities are all among the activities of
    /// others, and who have no rules of their own, are not needed: the others already keep the activities apart.
    fn merge_students(&mut self) {
        let mut events_of = vec![BTreeSet::new(); self.first_teacher];
        for (e, activity) in self.activities.iter().enumerate() {
            for &students in &activity.students {
                events_of[students].insert(e);
            }
        }
        let rules = &mut self.problem.resource_rules;
        let mut gone = vec![false; self.first_teacher];
        let mut first: HashMap<&BTreeSet<usize>, usize> = HashMap::new();
        for students in 0..self.first_teacher {
            if events_of[students].is_empty() {
                continue;
            }
            let Some(&twin) = first.get(&events_of[students]) else {
                first.insert(&events_of[students], students);
                continue;
            };
            gone[students] = true;
            for (rule, price) in std::mem::take(&mut rules[students]) {
                let same = |(r, p): &&mut (ResourceRule<TimeList>, Price)| {
                    *r == rule && p.mandatory == price.mandatory && p.shape == price.shape
                };
                match rules[twin].iter_mut().find(same) {
                    Some((_, twin_price)) if !price.mandatory => twin_price.weight += price.weight,
                    Some(_) => {}
                    None => rules[twin].push((rule, price)),
                }
            }
        }
        for students in 0..self.first_teacher {
            let own = &events_of[students];
            if gone[students] || own.is_empty() || rules[students].len() > 1 {
                continue;
            }
            let covers =
                |other: usize| !gone[other] && events_of[other].len() > own.len() && own.is_subset(&events_of[other]);
            if (0..self.first_teacher).any(covers) {
                gone[students] = true;
                rules[students].clear();
            }
        }
        for activity in &mut self.activities {
            activity.students.retain(|&students| !gone[students]);
        }
    }
}

/// The same file with each time and room as a mandatory rule.
pub(super) fn write(file: &str, problem: &Problem, timetable: &Timetable) -> String {
    let (mut times, mut rooms) = (String::new(), String::new());
    let end = "<Permanently_Locked>false</Permanently_Locked><Active>true</Active><Comments></Comments>";
    for lesson in &timetable.lessons {
        let event = &problem.events[lesson.event];
        let Some((day, hour)) = lesson.start.and_then(|t| problem.times[t].split_once('\t')) else { continue };
        let _ = writeln!(
            times,
            "<ConstraintActivityPreferredStartingTime><Weight_Percentage>100</Weight_Percentage>\
             <Activity_Id>{}</Activity_Id><Preferred_Day>{}</Preferred_Day><Preferred_Hour>{}</Preferred_Hour>\
             {end}</ConstraintActivityPreferredStartingTime>",
            event.id,
            escape(day),
            escape(hour)
        );
        for (role, room) in event.roles.iter().zip(&lesson.resources) {
            if let (None, Some(room)) = (role.fixed, *room) {
                let _ = writeln!(
                    rooms,
                    "<ConstraintActivityPreferredRoom><Weight_Percentage>100</Weight_Percentage>\
                     <Activity_Id>{}</Activity_Id><Room>{}</Room>{end}</ConstraintActivityPreferredRoom>",
                    event.id,
                    escape(&problem.resources[room])
                );
            }
        }
    }
    file.replacen("</Time_Constraints_List>", &format!("{times}</Time_Constraints_List>"), 1).replacen(
        "</Space_Constraints_List>",
        &format!("{rooms}</Space_Constraints_List>"),
        1,
    )
}
