//! School timetables in about a minute.
//!
//! bellwise reads the files of [FET](https://lalescu.ro/liviu/fet/) and of the XHSTT archive, and looks for a timetable
//! that meets every mandatory rule and breaks as few optional rules as possible. It uses the whole time that you give
//! it, instead of stopping at the first timetable that works.
//!
//! ```no_run
//! use bellwise::{File, Options, solve};
//!
//! let text = std::fs::read_to_string("school.fet")?;
//! let file = File::parse(&text)?;
//! let timetable = solve(&file.problem, &Options::default());
//! println!("{}", timetable.cost);
//! std::fs::write("school-timetable.fet", file.with_timetable(&timetable))?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

pub mod cli;
mod format;
mod mask;
pub mod problem;
mod search;
mod state;

pub use format::{Error, File, Format};
pub use problem::{Cost, Lesson, Problem};
use state::{Placed, Rules, State};

/// The most times that a week can have.
pub const MOST_TIMES: usize = 64 * LARGE;
/// Words in a set of times, for most schools and for those with many times. Small sets are faster.
const SMALL: usize = 1;
const LARGE: usize = 4;

/// How to search.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// How long to search. The search ends sooner only if no rule is broken.
    pub seconds: f64,
    /// How many searches to run at the same time. They try different settings, and at least 6 are best.
    pub threads: usize,
    /// Another seed gives another timetable. The same seed may too, because the search depends on the clock.
    pub seed: u64,
}

impl Default for Options {
    fn default() -> Self {
        Self { seconds: 60.0, threads: std::thread::available_parallelism().map_or(6, usize::from), seed: 1 }
    }
}

/// A timetable with its cost.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timetable {
    /// Every lesson of every event.
    pub lessons: Vec<Lesson>,
    /// What it breaks.
    pub cost: Cost,
    /// The kinds of rules that it breaks.
    pub broken: Vec<(&'static str, Cost)>,
}

/// Calls a function with the smallest set of times that is enough.
macro_rules! with_words {
    ($problem:expr, $function:ident($($argument:expr),*)) => {
        if $problem.times.len() <= 64 * SMALL { $function::<SMALL>($($argument),*) } else { $function::<LARGE>($($argument),*) }
    };
}

/// Looks for the best timetable in the time that the options give.
///
/// # Panics
///
/// If the problem has more than [`MOST_TIMES`] times, or if its positions point outside its lists. Problems from
/// [`File::parse`] have neither.
#[must_use]
pub fn solve(problem: &Problem, options: &Options) -> Timetable {
    use search::search;
    let lessons = with_words!(problem, search(problem, options));
    judge(problem, lessons)
}

/// The cost of a timetable, counted from the start.
///
/// # Panics
///
/// Like [`solve`], and if the lessons of an event do not add up to its duration.
#[must_use]
pub fn judge(problem: &Problem, lessons: Vec<Lesson>) -> Timetable {
    let mut durations = vec![0; problem.events.len()];
    lessons.iter().for_each(|lesson| durations[lesson.event] += lesson.duration);
    let whole = problem.events.iter().zip(&durations).all(|(event, duration)| event.duration == *duration);
    assert!(whole, "the lessons of an event do not add up to its duration");
    let (cost, broken) = with_words!(problem, count(problem, &lessons));
    Timetable { lessons, cost, broken }
}

fn count<const W: usize>(problem: &Problem, lessons: &[Lesson]) -> (Cost, Vec<(&'static str, Cost)>) {
    let rules = Rules::<W>::new(problem);
    let placed: Vec<Placed> = lessons.iter().map(Placed::from).collect();
    let state = State::new(&rules, &placed);
    (Cost::unpack(state.cost), state.broken())
}
