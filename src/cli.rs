//! The command: `bellwise solve school.fet`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::{Cost, File, Format, Lesson, Options, Problem, Timetable, judge, solve};

const HELP: &str = "\
bellwise finds school timetables. It reads the files of FET (.fet) and of the XHSTT archive (.xml).

Usage:
  bellwise solve FILE [-o OUTPUT] [--seconds N] [--threads N] [--seed N] [--json]
  bellwise check FILE
  bellwise info FILE

Commands:
  solve   finds a timetable and writes the file with it: open a .fet result in FET and generate, and FET shows it
  check   counts what the timetables stored in an XHSTT file break
  info    shows the size of the problem, and the rules that bellwise does not know

Options:
  -o, --output FILE   where to write (default: the name of FILE with -timetable)
  -s, --seconds N     how long to search (default: 60)
  -t, --threads N     how many searches at the same time (default: one for each core)
      --seed N        another number gives another timetable (default: 1)
      --json          print the result and every lesson as JSON
  -h, --help          this text
  -V, --version       the version

Exit code: 0 if every mandatory rule is met, 1 if some are broken, 2 if the command failed.
";

/// Every mandatory rule is met.
const VALID: u8 = 0;
/// Some mandatory rule is broken.
const BROKEN: u8 = 1;
/// The command could not run.
const FAILED: u8 = 2;

/// Runs the command with these arguments, without the name of the program, and returns its exit code.
pub fn run(arguments: impl IntoIterator<Item = String>) -> u8 {
    match execute(arguments.into_iter().collect(), &mut std::io::stdout().lock()) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("bellwise: {message}");
            FAILED
        }
    }
}

struct Command {
    name: String,
    file: PathBuf,
    output: Option<PathBuf>,
    options: Options,
    json: bool,
}

fn execute(arguments: Vec<String>, out: &mut impl Write) -> Result<u8, String> {
    let say = |out: &mut dyn Write, text: &str| out.write_all(text.as_bytes()).map_err(|e| e.to_string());
    if arguments.is_empty() || arguments.iter().any(|a| a == "-h" || a == "--help") {
        say(out, HELP)?;
        return Ok(VALID);
    }
    if arguments.iter().any(|a| a == "-V" || a == "--version") {
        say(out, concat!("bellwise ", env!("CARGO_PKG_VERSION"), "\n"))?;
        return Ok(VALID);
    }
    let command = parse(arguments)?;
    let bytes = std::fs::read(&command.file).map_err(|e| format!("{}: {e}", command.file.display()))?;
    let file = File::parse(&String::from_utf8_lossy(&bytes)).map_err(|e| format!("{}: {e}", command.file.display()))?;
    match command.name.as_str() {
        "solve" => {
            let start = Instant::now();
            let timetable = solve(&file.problem, &command.options);
            let path = command.output.unwrap_or_else(|| default_output(&command.file));
            std::fs::write(&path, file.with_timetable(&timetable)).map_err(|e| format!("{}: {e}", path.display()))?;
            if command.json {
                say(out, &json(&file.problem, &timetable, &path))?;
            } else {
                say(out, &describe(&file.problem, &timetable))?;
                say(out, &format!("Wrote {} after {:.0} s.\n", path.display(), start.elapsed().as_secs_f64()))?;
            }
            Ok(if timetable.cost.is_valid() { VALID } else { BROKEN })
        }
        "check" => {
            let stored = file.stored_timetables().map_err(|e| e.to_string())?;
            if stored.is_empty() {
                return Err("the file has no stored timetable".into());
            }
            let mut code = VALID;
            for (i, lessons) in stored.into_iter().enumerate() {
                let timetable = judge(&file.problem, lessons);
                say(out, &format!("Timetable {}. {}", i + 1, describe(&file.problem, &timetable)))?;
                if !timetable.cost.is_valid() {
                    code = BROKEN;
                }
            }
            Ok(code)
        }
        _ => {
            say(out, &info(&file))?;
            Ok(VALID)
        }
    }
}

fn parse(arguments: Vec<String>) -> Result<Command, String> {
    let mut arguments = arguments.into_iter();
    let name = arguments.next().unwrap_or_default();
    if !["solve", "check", "info"].contains(&name.as_str()) {
        return Err(format!("there is no command {name:?}. Try bellwise --help"));
    }
    let (mut file, mut output, mut options, mut json) = (None, None, Options::default(), false);
    while let Some(argument) = arguments.next() {
        let mut value = || arguments.next().ok_or_else(|| format!("{argument} needs a value"));
        match argument.as_str() {
            "-o" | "--output" => output = Some(PathBuf::from(value()?)),
            "-s" | "--seconds" => options.seconds = number(&argument, &value()?)?,
            "-t" | "--threads" => options.threads = number(&argument, &value()?)?,
            "--json" => json = true,
            "--seed" => options.seed = number(&argument, &value()?)?,
            other if other.starts_with('-') => return Err(format!("there is no option {other}")),
            _ if file.is_some() => return Err("give one file at a time".into()),
            _ => file = Some(PathBuf::from(argument)),
        }
    }
    if !(options.seconds > 0.0 && options.seconds.is_finite()) || options.threads == 0 {
        return Err("--seconds and --threads must be more than zero".into());
    }
    Ok(Command { name, file: file.ok_or("which file?")?, output, options, json })
}

fn number<T: std::str::FromStr>(option: &str, value: &str) -> Result<T, String> {
    value.parse().map_err(|_| format!("{option} needs a number, not {value:?}"))
}

fn default_output(file: &Path) -> PathBuf {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let extension = file.extension().map_or_else(String::new, |e| format!(".{}", e.to_string_lossy()));
    file.with_file_name(format!("{stem}-timetable{extension}"))
}

fn describe(problem: &Problem, timetable: &Timetable) -> String {
    let optional = |cost: i64| {
        let text = format!("{:.2}", cost as f64 * problem.optional_unit);
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    let mut text = match timetable.cost.mandatory {
        0 => "Every mandatory rule is met.\n".to_owned(),
        cost => format!("Mandatory rules are broken: {cost}.\n"),
    };
    text += &format!("Optional rules broken, by weight: {}.\n", optional(timetable.cost.optional));
    for (name, cost) in &timetable.broken {
        text += &match cost.mandatory {
            0 => format!("  {name}: {}\n", optional(cost.optional)),
            broken => format!("  {name}: {broken} mandatory, {} optional\n", optional(cost.optional)),
        };
    }
    if !problem.ignored.is_empty() {
        text += &format!("Rules that bellwise does not know and did not check: {}.\n", problem.ignored.join(", "));
    }
    text
}

fn info(file: &File) -> String {
    let problem = &file.problem;
    let format = match file.format {
        Format::Fet => "FET",
        Format::Xhstt => "XHSTT",
    };
    let duration: usize = problem.events.iter().map(|e| e.duration).sum();
    let mut text = format!(
        "{} ({format})\n{} times, {} resources, {} events with {duration} lesson times\n",
        problem.id,
        problem.times.len(),
        problem.resources.len(),
        problem.events.len(),
    );
    if problem.ignored.is_empty() {
        text += "bellwise knows every rule in it.\n";
    } else {
        text += &format!("Rules that bellwise does not know: {}.\n", problem.ignored.join(", "));
    }
    text
}

fn json(problem: &Problem, timetable: &Timetable, output: &Path) -> String {
    let list = |items: Vec<String>, separator: &str| items.join(separator);
    let optional = |cost: i64| cost as f64 * problem.optional_unit;
    let broken = |(name, cost): &(&str, Cost)| {
        let (mandatory, optional) = (cost.mandatory, optional(cost.optional));
        format!("{{\"rule\": {}, \"mandatory\": {mandatory}, \"optional\": {optional}}}", quote(name))
    };
    let lesson = |lesson: &Lesson| {
        let time = lesson.start.map_or("null".to_owned(), |t| quote(&problem.times[t].replace('\t', " ")));
        let chosen = problem.chosen_resources(lesson).map(quote).collect();
        format!(
            "    {{\"event\": {}, \"time\": {time}, \"duration\": {}, \"resources\": [{}]}}",
            quote(&problem.events[lesson.event].id),
            lesson.duration,
            list(chosen, ", ")
        )
    };
    format!(
        "{{\n  \"valid\": {},\n  \"mandatory\": {},\n  \"optional\": {},\n  \"broken\": [{}],\n  \"unknown_rules\": [{}],\n  \
         \"output\": {},\n  \"lessons\": [\n{}\n  ]\n}}\n",
        timetable.cost.is_valid(),
        timetable.cost.mandatory,
        optional(timetable.cost.optional),
        list(timetable.broken.iter().map(broken).collect(), ", "),
        list(problem.ignored.iter().map(|rule| quote(rule)).collect(), ", "),
        quote(&output.to_string_lossy()),
        list(timetable.lessons.iter().map(lesson).collect(), ",\n")
    )
}

/// A JSON string.
fn quote(text: &str) -> String {
    let mut quoted = String::from('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => quoted.extend(['\\', c]),
            c if c.is_control() => quoted += &format!("\\u{:04x}", c as u32),
            c => quoted.push(c),
        }
    }
    quoted + "\""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_strings_are_escaped() {
        assert_eq!(quote("a\"b\\c\n"), r#""a\"b\\c\u000a""#);
    }

    #[test]
    fn the_result_goes_next_to_the_file() {
        assert_eq!(default_output(Path::new("a/school.fet")), Path::new("a/school-timetable.fet"));
    }
}
