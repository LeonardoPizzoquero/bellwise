//! Reads and writes the files of FET and of the XHSTT archive.

mod fet;
mod xhstt;

use std::collections::HashMap;
use std::fmt;

use roxmltree::{Document, Node};

use crate::Timetable;
use crate::problem::{Lesson, Problem};

/// A file that cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(String);

impl Error {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

type Result<T> = std::result::Result<T, Error>;

/// The kinds of files that bellwise reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// The program FET, by Liviu Lalescu.
    Fet,
    /// The archive of real school problems by the University of Twente.
    Xhstt,
}

/// A file with a problem.
#[derive(Clone, Debug)]
pub struct File {
    /// The kind of file.
    pub format: Format,
    /// The problem.
    pub problem: Problem,
    text: String,
}

impl File {
    /// Reads the text of a file. The kind is recognized by its content.
    ///
    /// # Errors
    ///
    /// If the text is not XML, is of another program or has something missing.
    pub fn parse(text: &str) -> Result<Self> {
        let text = text.trim_start_matches('\u{feff}');
        let document = Document::parse(text).map_err(|e| Error::new(format!("this is not a valid XML file: {e}")))?;
        let root = document.root_element();
        let (format, problem) = match root.tag_name().name() {
            "fet" | "FET" => (Format::Fet, fet::read(root)?),
            "HighSchoolTimetableArchive" => (Format::Xhstt, xhstt::read(root)?),
            other => return Err(Error::new(format!("this is not a FET or XHSTT file: it begins with <{other}>"))),
        };
        if problem.times.len() > crate::MOST_TIMES {
            return Err(Error::new(format!(
                "{} times in the week are too many: the most is {}",
                problem.times.len(),
                crate::MOST_TIMES
            )));
        }
        Ok(Self { format, problem, text: text.to_owned() })
    }

    /// The file with a timetable in it.
    ///
    /// A FET file gets each time and room as a mandatory rule: open it in FET and generate, and FET shows, checks and
    /// exports this timetable. An XHSTT file gets one more solution.
    #[must_use]
    pub fn with_timetable(&self, timetable: &Timetable) -> String {
        match self.format {
            Format::Fet => fet::write(&self.text, &self.problem, timetable),
            Format::Xhstt => xhstt::write(&self.text, &self.problem, timetable),
        }
    }

    /// The timetables that are stored in an XHSTT file.
    ///
    /// # Errors
    ///
    /// If it is a FET file, or if a solution names something that is not in the problem.
    pub fn stored_timetables(&self) -> Result<Vec<Vec<Lesson>>> {
        if self.format == Format::Fet {
            return Err(Error::new("FET files have no stored timetables: open the file in FET to check it"));
        }
        let document = Document::parse(&self.text).map_err(|e| Error::new(e.to_string()))?;
        xhstt::solutions(document.root_element(), &self.problem)
    }
}

fn child<'a, 'i>(node: Node<'a, 'i>, tag: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|c| c.has_tag_name(tag))
}

fn children<'a, 'i: 'a>(node: Node<'a, 'i>, tag: &'a str) -> impl Iterator<Item = Node<'a, 'i>> + 'a {
    node.children().filter(move |c| c.has_tag_name(tag))
}

fn elements<'a, 'i: 'a>(node: Node<'a, 'i>) -> impl Iterator<Item = Node<'a, 'i>> + 'a {
    node.children().filter(Node::is_element)
}

/// The text of a child as it is written, or nothing.
fn raw<'a>(node: Node<'a, '_>, tag: &str) -> &'a str {
    child(node, tag).and_then(|c| c.text()).unwrap_or("")
}

fn text<'a>(node: Node<'a, '_>, tag: &str) -> &'a str {
    raw(node, tag).trim()
}

fn number(node: Node, tag: &str) -> Option<i64> {
    text(node, tag).parse().ok()
}

/// Names and their positions.
struct Index(HashMap<String, usize>, &'static str);

impl Index {
    fn new<'a>(what: &'static str, names: impl IntoIterator<Item = &'a String>) -> Self {
        Self(names.into_iter().enumerate().map(|(i, name)| (name.clone(), i)).collect(), what)
    }

    fn get(&self, name: &str) -> Result<usize> {
        self.0.get(name).copied().ok_or_else(|| Error::new(format!("there is no {} called {name:?}", self.1)))
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.0.get(name).copied()
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
