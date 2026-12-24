//! Python bindings: thin wrappers, the rest is in `python/bellwise/__init__.py`.

use pyo3::prelude::*;

#[pymodule]
mod _bellwise {
    use bellwise::{File, Options};
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;

    #[pymodule_export]
    #[allow(non_upper_case_globals)]
    const __version__: &str = env!("CARGO_PKG_VERSION");

    /// The event, the time, the duration and the chosen resources of a lesson.
    type Lesson = (String, Option<String>, usize, Vec<String>);
    /// The mandatory and the optional cost.
    type Cost = (i64, f64);
    /// The lessons, the cost, the cost by kind of rule and the text of the file with the timetable.
    type Solution = (Vec<Lesson>, Cost, Vec<(&'static str, Cost)>, String);

    /// A problem, read from the text of a file.
    #[pyclass(frozen, module = "bellwise")]
    struct ProblemFile(File);

    #[pymethods]
    impl ProblemFile {
        #[new]
        fn new(text: &str) -> PyResult<Self> {
            File::parse(text).map(Self).map_err(|error| PyValueError::new_err(error.to_string()))
        }

        #[getter]
        fn name(&self) -> &str {
            &self.0.problem.id
        }

        #[getter]
        fn times(&self) -> usize {
            self.0.problem.times.len()
        }

        #[getter]
        fn resources(&self) -> usize {
            self.0.problem.resources.len()
        }

        #[getter]
        fn events(&self) -> usize {
            self.0.problem.events.len()
        }

        #[getter]
        fn unknown_rules(&self) -> Vec<String> {
            self.0.problem.ignored.clone()
        }

        fn solve(&self, py: Python<'_>, seconds: f64, threads: usize, seed: u64) -> PyResult<Solution> {
            if !(seconds > 0.0 && seconds.is_finite()) {
                return Err(PyValueError::new_err("seconds must be more than zero"));
            }
            let default = Options::default();
            let options = Options { seconds, seed, threads: if threads == 0 { default.threads } else { threads } };
            let problem = &self.0.problem;
            let timetable = py.detach(|| bellwise::solve(problem, &options));
            let cost = |cost: bellwise::Cost| (cost.mandatory, cost.optional as f64 * problem.optional_unit);
            let lessons = timetable.lessons.iter().map(|lesson| {
                let time = lesson.start.map(|t| problem.times[t].replace('\t', " "));
                let chosen = problem.chosen_resources(lesson).map(str::to_owned).collect();
                (problem.events[lesson.event].id.clone(), time, lesson.duration, chosen)
            });
            Ok((
                lessons.collect(),
                cost(timetable.cost),
                timetable.broken.iter().map(|(name, broken)| (*name, cost(*broken))).collect(),
                self.0.with_timetable(&timetable),
            ))
        }
    }

    /// Runs the command line and returns its exit status.
    #[pyfunction]
    fn run_cli(py: Python<'_>, arguments: Vec<String>) -> u8 {
        py.detach(|| bellwise::cli::run(arguments))
    }
}
