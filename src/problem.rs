//! A timetabling problem: times, resources, events and the rules about them.
//!
//! The readers in [`crate::format`] build it from a file. Rules have a price: a broken *mandatory* rule makes the
//! timetable invalid, and a broken *optional* rule only makes it worse.

use std::fmt;

/// Times, as positions in [`Problem::times`].
pub type TimeList = Vec<usize>;

/// How the cost grows with the size of the deviation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// The cost is the deviation.
    Linear,
    /// The cost is the square of the deviation.
    Quadratic,
    /// The cost is one, however large the deviation is.
    Step,
}

/// What it costs to break a rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Price {
    /// Whether the rule is mandatory.
    pub mandatory: bool,
    /// The cost of each unit of deviation.
    pub weight: i64,
    /// How the deviation counts.
    pub shape: Shape,
}

/// Mandatory cost in the upper half of the number and optional cost in the lower half, so that one comparison is enough.
pub(crate) const MANDATORY: i64 = 1 << 32;

impl Price {
    pub(crate) const MANDATORY: Self = Self { mandatory: true, weight: 1, shape: Shape::Linear };

    #[inline]
    pub(crate) fn of(self, deviation: i64) -> i64 {
        if deviation <= 0 {
            return 0;
        }
        let cost = self.weight
            * match self.shape {
                Shape::Linear => deviation,
                Shape::Quadratic => deviation * deviation,
                Shape::Step => 1,
            };
        if self.mandatory { cost * MANDATORY } else { cost }
    }
}

/// The cost of a timetable. Smaller is better, and the mandatory part always decides first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cost {
    /// Broken mandatory rules. With zero, the timetable is valid.
    pub mandatory: i64,
    /// Broken optional rules, by weight.
    pub optional: i64,
}

impl Cost {
    pub(crate) fn unpack(packed: i64) -> Self {
        Self { mandatory: packed / MANDATORY, optional: packed % MANDATORY }
    }

    /// Whether every mandatory rule is met.
    #[must_use]
    pub fn is_valid(self) -> bool {
        self.mandatory == 0
    }
}

impl fmt::Display for Cost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} mandatory, {} optional", self.mandatory, self.optional)
    }
}

/// A rule about one resource (a class, a teacher or a room). `T` is how it keeps sets of times.
#[derive(Clone, Debug, PartialEq)]
pub enum ResourceRule<T> {
    /// It is in one place at a time.
    NoClashes,
    /// It is not used at these times.
    Unavailable(T),
    /// Free times between its first and last lesson, summed over the groups of times.
    IdleTimes {
        /// Usually days.
        groups: Vec<T>,
        /// Fewest idle times.
        min: i64,
        /// Most idle times.
        max: i64,
    },
    /// In how many of the groups of times it has lessons, for example how many days a teacher comes.
    BusyGroups {
        /// Usually days.
        groups: Vec<T>,
        /// Fewest groups.
        min: i64,
        /// Most groups.
        max: i64,
    },
    /// How many lessons it has in each group of times where it has any.
    BusyTimes {
        /// Usually days.
        groups: Vec<T>,
        /// Fewest lessons.
        min: i64,
        /// Most lessons.
        max: i64,
    },
    /// Its total workload.
    Workload {
        /// Smallest workload.
        min: f64,
        /// Largest workload.
        max: f64,
    },
    /// Gaps of the days, where times that nobody can use do not count.
    Gaps {
        /// The open times of each day.
        days: Vec<T>,
        /// Most gaps in total.
        max: i64,
    },
    /// Days may begin at the second open time at most `max` times, and never later.
    LateStarts {
        /// The open times of each day.
        days: Vec<T>,
        /// How many days may begin late.
        max: i64,
    },
    /// Nothing comes after this event on its day.
    LastOfDay {
        /// The event.
        event: usize,
        /// Times in a day.
        day_length: usize,
    },
}

/// A rule about one event.
#[derive(Clone, Debug, PartialEq)]
pub enum EventRule<T> {
    /// Every lesson has a time.
    NeedsTime,
    /// The event is split into so many lessons of such durations.
    Lessons {
        /// Shortest lesson.
        shortest: i64,
        /// Longest lesson.
        longest: i64,
        /// Fewest lessons.
        min: i64,
        /// Most lessons.
        max: i64,
    },
    /// How many lessons have exactly this duration.
    LessonsOf {
        /// The duration.
        duration: i64,
        /// Fewest lessons.
        min: i64,
        /// Most lessons.
        max: i64,
    },
    /// Lessons (of one duration, or all with zero) begin at one of these times. Costs the duration of each lesson.
    StartsAt {
        /// The allowed times.
        times: T,
        /// The duration it is about, or zero.
        duration: i64,
    },
    /// Lessons begin at one of these times. Costs one for each lesson.
    Starts(T),
    /// Every time of the lessons is one of these.
    Inside(T),
    /// The role has a resource.
    NeedsResource {
        /// Position in [`Event::roles`].
        role: usize,
    },
    /// The role has one of these resources, if any. Costs the duration of each lesson.
    Prefers {
        /// Position in [`Event::roles`].
        role: usize,
        /// Allowed resources.
        allowed: Vec<bool>,
    },
    /// The role has one of these resources. Costs one for each lesson.
    Room {
        /// Position in [`Event::roles`].
        role: usize,
        /// Allowed resources.
        allowed: Vec<bool>,
    },
}

/// A rule about several events.
#[derive(Clone, Debug, PartialEq)]
pub enum GroupRule<T> {
    /// How many lessons begin in each group of times: the times, the fewest and the most.
    Spread(Vec<(T, i64, i64)>),
    /// The events happen at the same times.
    Together,
    /// The events have the same resource: pairs of event and role.
    SameResource(Vec<(usize, usize)>),
    /// The second event comes after the first, with so many times between them.
    Order {
        /// Fewest times between them.
        min: i64,
        /// Most times between them.
        max: i64,
    },
    /// Every two events are so many days apart.
    DaysApart {
        /// Times in a day.
        day_length: i64,
        /// Fewest days.
        min: i64,
    },
    /// Two events on the same day are one right after the other.
    Adjacent {
        /// Times in a day.
        day_length: i64,
        /// Times in a half-day, which they do not cross.
        half_length: i64,
    },
    /// At most two of the events on the same day.
    TwoADay {
        /// Times in a day.
        day_length: i64,
    },
    /// The events begin at the same time.
    SameStart,
}

/// A place for a resource in an event.
#[derive(Clone, Debug, PartialEq)]
pub struct Role {
    /// Its name in the file.
    pub name: String,
    /// The kind of resource that it takes, a position in [`Problem::kinds`].
    pub kind: usize,
    /// The resource, if the problem already says which one.
    pub fixed: Option<usize>,
    /// The workload it means for the resource.
    pub workload: f64,
}

/// Something that needs times and resources, for example the mathematics of one class.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// Its name in the file.
    pub id: String,
    /// How many times it takes in total.
    pub duration: usize,
    /// Its time, if the problem already says which one.
    pub fixed_time: Option<usize>,
    /// The resources that it needs.
    pub roles: Vec<Role>,
}

/// A rule about several events, with its price.
#[derive(Clone, Debug, PartialEq)]
pub struct Group<T> {
    /// The events.
    pub events: Vec<usize>,
    /// The rule.
    pub rule: GroupRule<T>,
    /// What it costs to break it.
    pub price: Price,
}

/// A whole problem.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Problem {
    /// Its name.
    pub id: String,
    /// The names of the times, in order.
    pub times: Vec<String>,
    /// The names of the resources.
    pub resources: Vec<String>,
    /// The resources of each kind.
    pub kinds: Vec<Vec<usize>>,
    /// The events.
    pub events: Vec<Event>,
    /// The rules of each resource.
    pub resource_rules: Vec<Vec<(ResourceRule<TimeList>, Price)>>,
    /// The rules of each event.
    pub event_rules: Vec<Vec<(EventRule<TimeList>, Price)>>,
    /// The rules about several events.
    pub groups: Vec<Group<TimeList>>,
    /// Multiplies the optional cost to give the number that the original program shows.
    pub optional_unit: f64,
    /// Kinds of rules in the file that this program does not know. A timetable may break them.
    pub ignored: Vec<String>,
}

impl Problem {
    /// The names of the resources that a lesson got from the search, such as its room. Those that the file already
    /// fixes are not in it.
    pub fn chosen_resources<'a>(&'a self, lesson: &'a Lesson) -> impl Iterator<Item = &'a str> {
        let roles = self.events[lesson.event].roles.iter().zip(&lesson.resources);
        roles.filter(|(role, _)| role.fixed.is_none()).filter_map(|(_, r)| Some(self.resources[(*r)?].as_str()))
    }
}

/// One lesson of an event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lesson {
    /// Position in [`Problem::events`].
    pub event: usize,
    /// How many times it takes.
    pub duration: usize,
    /// Its first time.
    pub start: Option<usize>,
    /// The resource of each role.
    pub resources: Vec<Option<usize>>,
}

impl<T> ResourceRule<T> {
    pub(crate) fn map<U>(&self, set: impl Fn(&T) -> U) -> ResourceRule<U> {
        let all = |sets: &[T]| sets.iter().map(&set).collect();
        match self {
            Self::NoClashes => ResourceRule::NoClashes,
            Self::Unavailable(times) => ResourceRule::Unavailable(set(times)),
            Self::IdleTimes { groups, min, max } => {
                ResourceRule::IdleTimes { groups: all(groups), min: *min, max: *max }
            }
            Self::BusyGroups { groups, min, max } => {
                ResourceRule::BusyGroups { groups: all(groups), min: *min, max: *max }
            }
            Self::BusyTimes { groups, min, max } => {
                ResourceRule::BusyTimes { groups: all(groups), min: *min, max: *max }
            }
            Self::Workload { min, max } => ResourceRule::Workload { min: *min, max: *max },
            Self::Gaps { days, max } => ResourceRule::Gaps { days: all(days), max: *max },
            Self::LateStarts { days, max } => ResourceRule::LateStarts { days: all(days), max: *max },
            Self::LastOfDay { event, day_length } => ResourceRule::LastOfDay { event: *event, day_length: *day_length },
        }
    }

    /// What the rule is about, in a few words.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::NoClashes => "clashes",
            Self::Unavailable(_) => "unavailable times",
            Self::IdleTimes { .. } => "idle times",
            Self::BusyGroups { .. } => "days with lessons",
            Self::BusyTimes { .. } => "lessons a day",
            Self::Workload { .. } => "workload",
            Self::Gaps { .. } => "gaps",
            Self::LateStarts { .. } => "late starts",
            Self::LastOfDay { .. } => "last lesson of the day",
        }
    }
}

impl<T> EventRule<T> {
    pub(crate) fn map<U>(&self, set: impl Fn(&T) -> U) -> EventRule<U> {
        match self {
            Self::NeedsTime => EventRule::NeedsTime,
            Self::Lessons { shortest, longest, min, max } => {
                EventRule::Lessons { shortest: *shortest, longest: *longest, min: *min, max: *max }
            }
            Self::LessonsOf { duration, min, max } => {
                EventRule::LessonsOf { duration: *duration, min: *min, max: *max }
            }
            Self::StartsAt { times, duration } => EventRule::StartsAt { times: set(times), duration: *duration },
            Self::Starts(times) => EventRule::Starts(set(times)),
            Self::Inside(times) => EventRule::Inside(set(times)),
            Self::NeedsResource { role } => EventRule::NeedsResource { role: *role },
            Self::Prefers { role, allowed } => EventRule::Prefers { role: *role, allowed: allowed.clone() },
            Self::Room { role, allowed } => EventRule::Room { role: *role, allowed: allowed.clone() },
        }
    }

    /// What the rule is about, in a few words.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::NeedsTime => "lessons without a time",
            Self::Lessons { .. } | Self::LessonsOf { .. } => "size of the lessons",
            Self::StartsAt { .. } | Self::Starts(_) | Self::Inside(_) => "preferred times",
            Self::NeedsResource { .. } => "lessons without a resource",
            Self::Prefers { .. } | Self::Room { .. } => "preferred resources",
        }
    }
}

impl<T> GroupRule<T> {
    pub(crate) fn map<U>(&self, set: impl Fn(&T) -> U) -> GroupRule<U> {
        match self {
            Self::Spread(groups) => {
                GroupRule::Spread(groups.iter().map(|(times, min, max)| (set(times), *min, *max)).collect())
            }
            Self::Together => GroupRule::Together,
            Self::SameResource(roles) => GroupRule::SameResource(roles.clone()),
            Self::Order { min, max } => GroupRule::Order { min: *min, max: *max },
            Self::DaysApart { day_length, min } => GroupRule::DaysApart { day_length: *day_length, min: *min },
            Self::Adjacent { day_length, half_length } => {
                GroupRule::Adjacent { day_length: *day_length, half_length: *half_length }
            }
            Self::TwoADay { day_length } => GroupRule::TwoADay { day_length: *day_length },
            Self::SameStart => GroupRule::SameStart,
        }
    }

    /// What the rule is about, in a few words.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Spread(_) => "lessons spread over the week",
            Self::Together | Self::SameStart => "lessons at the same time",
            Self::SameResource(_) => "same resource for the event",
            Self::Order { .. } => "order of the events",
            Self::DaysApart { .. } => "days between lessons",
            Self::Adjacent { .. } => "lessons in a row on the same day",
            Self::TwoADay { .. } => "at most two lessons a day",
        }
    }
}
