//! XHSTT: the format of the archive of real school problems.

use std::collections::HashMap;
use std::fmt::Write;

use roxmltree::Node;

use super::{Error, Index, Result, child, children, elements, escape, number, text};
use crate::Timetable;
use crate::problem::{Event, EventRule, Group, GroupRule, Lesson, Price, Problem, ResourceRule, Role, Shape, TimeList};

fn required<'a, 'i>(node: Node<'a, 'i>, tag: &str) -> Result<Node<'a, 'i>> {
    child(node, tag).ok_or_else(|| Error::new(format!("<{}> has no <{tag}>", node.tag_name().name())))
}

fn required_number(node: Node, tag: &str) -> Result<i64> {
    number(node, tag).ok_or_else(|| Error::new(format!("<{}> has no number in <{tag}>", node.tag_name().name())))
}

fn attribute<'a>(node: Node<'a, '_>, name: &str) -> Result<&'a str> {
    node.attribute(name).ok_or_else(|| Error::new(format!("<{}> has no {name}", node.tag_name().name())))
}

fn reference<'a>(node: Node<'a, '_>) -> Result<&'a str> {
    attribute(node, "Reference")
}

/// The references inside a list, such as `<Times><Time Reference="Mo1"/></Times>`.
fn references<'a>(node: Node<'a, '_>, list: &str, item: &str) -> Result<Vec<&'a str>> {
    let Some(list) = child(node, list) else { return Ok(vec![]) };
    list.children().filter(|c| c.has_tag_name(item)).map(reference).collect()
}

/// Named groups of times, resources or events.
#[derive(Default)]
struct Groups(HashMap<String, Vec<usize>>);

impl Groups {
    fn declare(&mut self, parent: Node, list: &str) -> Result<()> {
        for group in child(parent, list).into_iter().flat_map(elements) {
            self.0.insert(attribute(group, "Id")?.to_owned(), vec![]);
        }
        Ok(())
    }

    fn add(&mut self, name: &str, member: usize) -> Result<()> {
        let group = self.0.get_mut(name).ok_or_else(|| Error::new(format!("there is no group called {name:?}")))?;
        if !group.contains(&member) {
            group.push(member);
        }
        Ok(())
    }

    /// Adds a member to every group that it names.
    fn add_all(&mut self, node: Node, list: &str, member: usize) -> Result<()> {
        for group in child(node, list).into_iter().flat_map(elements) {
            self.add(reference(group)?, member)?;
        }
        Ok(())
    }

    fn get(&self, name: &str) -> Result<&Vec<usize>> {
        self.0.get(name).ok_or_else(|| Error::new(format!("there is no group called {name:?}")))
    }
}

struct Reader {
    times: Index,
    resources: Index,
    events: Index,
    time_groups: Groups,
    resource_groups: Groups,
    event_groups: Groups,
}

pub(super) fn read(root: Node) -> Result<Problem> {
    let instance = child(root, "Instances")
        .and_then(|list| child(list, "Instance"))
        .ok_or_else(|| Error::new("the archive has no problem in it"))?;

    let times_node = required(instance, "Times")?;
    let mut time_groups = Groups::default();
    time_groups.declare(times_node, "TimeGroups")?;
    let mut times = vec![];
    for (t, time) in children(times_node, "Time").enumerate() {
        times.push(attribute(time, "Id")?.to_owned());
        for tag in ["Day", "Week"] {
            if let Some(group) = child(time, tag) {
                time_groups.add(reference(group)?, t)?;
            }
        }
        time_groups.add_all(time, "TimeGroups", t)?;
    }

    let resources_node = required(instance, "Resources")?;
    let mut kind_names = vec![];
    for kind in child(resources_node, "ResourceTypes").into_iter().flat_map(elements) {
        kind_names.push(attribute(kind, "Id")?.to_owned());
    }
    let kind_index = Index::new("kind of resource", &kind_names);
    let mut resource_groups = Groups::default();
    resource_groups.declare(resources_node, "ResourceGroups")?;
    let (mut resources, mut kind_of) = (vec![], vec![]);
    for (r, resource) in children(resources_node, "Resource").enumerate() {
        resources.push(attribute(resource, "Id")?.to_owned());
        kind_of.push(kind_index.get(reference(required(resource, "ResourceType")?)?)?);
        resource_groups.add_all(resource, "ResourceGroups", r)?;
    }
    let mut kinds = vec![vec![]; kind_names.len()];
    for (r, &kind) in kind_of.iter().enumerate() {
        kinds[kind].push(r);
    }

    let (time_index, resource_index) = (Index::new("time", &times), Index::new("resource", &resources));
    let events_node = required(instance, "Events")?;
    let mut event_groups = Groups::default();
    event_groups.declare(events_node, "EventGroups")?;
    let mut events = vec![];
    for (e, node) in children(events_node, "Event").enumerate() {
        events.push(read_event(node, &time_index, &resource_index, &resource_groups, &kind_index, &kind_of)?);
        if let Some(course) = child(node, "Course") {
            event_groups.add(reference(course)?, e)?;
        }
        event_groups.add_all(node, "EventGroups", e)?;
    }

    let reader = Reader {
        times: time_index,
        resources: resource_index,
        events: Index::new("event", events.iter().map(|e| &e.id)),
        time_groups,
        resource_groups,
        event_groups,
    };
    let mut problem = Problem {
        id: attribute(instance, "Id")?.to_owned(),
        resource_rules: vec![vec![]; resources.len()],
        event_rules: vec![vec![]; events.len()],
        times,
        resources,
        kinds,
        events,
        optional_unit: 1.0,
        ..Problem::default()
    };
    for constraint in elements(required(instance, "Constraints")?) {
        reader.add_rule(constraint, &mut problem)?;
    }
    problem.ignored.sort();
    problem.ignored.dedup();
    Ok(problem)
}

fn read_event(
    node: Node,
    times: &Index,
    resources: &Index,
    resource_groups: &Groups,
    kinds: &Index,
    kind_of: &[usize],
) -> Result<Event> {
    let duration = usize::try_from(required_number(node, "Duration")?)
        .map_err(|_| Error::new("an event has a negative duration"))?;
    let workload = number(node, "Workload").unwrap_or(duration as i64) as f64;
    let mut roles = vec![];
    for place in child(node, "Resources").into_iter().flat_map(|list| children(list, "Resource")) {
        let fixed = place.attribute("Reference").map(|name| resources.get(name)).transpose()?;
        let kind = match (child(place, "ResourceType"), fixed) {
            (Some(kind), _) => kinds.get(reference(kind)?)?,
            (None, Some(resource)) => kind_of[resource],
            (None, None) => return Err(Error::new("an event needs a resource, but the file does not say its type")),
        };
        roles.push(Role {
            name: text(place, "Role").to_owned(),
            kind,
            fixed,
            workload: number(place, "Workload").map_or(workload, |w| w as f64),
        });
    }
    for group in child(node, "ResourceGroups").into_iter().flat_map(|list| children(list, "ResourceGroup")) {
        for &resource in resource_groups.get(reference(group)?)? {
            roles.push(Role { name: String::new(), kind: kind_of[resource], fixed: Some(resource), workload });
        }
    }
    Ok(Event {
        id: attribute(node, "Id")?.to_owned(),
        duration,
        fixed_time: child(node, "Time").map(|time| times.get(reference(time)?)).transpose()?,
        roles,
    })
}

impl Reader {
    /// The times that a rule names, by groups or one by one.
    fn times(&self, rule: Node) -> Result<TimeList> {
        let mut times = vec![];
        for group in references(rule, "TimeGroups", "TimeGroup")? {
            times.extend(self.time_groups.get(group)?);
        }
        for time in references(rule, "Times", "Time")? {
            times.push(self.times.get(time)?);
        }
        times.sort_unstable();
        times.dedup();
        Ok(times)
    }

    fn time_groups(&self, rule: Node) -> Result<Vec<TimeList>> {
        let names = references(rule, "TimeGroups", "TimeGroup")?;
        names.into_iter().map(|name| self.time_groups.get(name).cloned()).collect()
    }

    /// The groups of events that a rule is about.
    fn groups(&self, applies: Node) -> Result<Vec<Vec<usize>>> {
        let names = references(applies, "EventGroups", "EventGroup")?;
        names.into_iter().map(|name| self.event_groups.get(name).cloned()).collect()
    }

    fn events(&self, applies: Node) -> Result<Vec<usize>> {
        let mut events = self.groups(applies)?.concat();
        for event in references(applies, "Events", "Event")? {
            events.push(self.events.get(event)?);
        }
        Ok(events)
    }

    fn resources(&self, node: Node) -> Result<Vec<usize>> {
        let mut resources = vec![];
        for group in references(node, "ResourceGroups", "ResourceGroup")? {
            resources.extend(self.resource_groups.get(group)?);
        }
        for resource in references(node, "Resources", "Resource")? {
            resources.push(self.resources.get(resource)?);
        }
        Ok(resources)
    }

    fn add_rule(&self, node: Node, problem: &mut Problem) -> Result<()> {
        let price = Price {
            mandatory: text(node, "Required") == "true",
            weight: required_number(node, "Weight")?,
            shape: match text(node, "CostFunction") {
                "Linear" => Shape::Linear,
                "Quadratic" => Shape::Quadratic,
                "Step" => Shape::Step,
                other => return Err(Error::new(format!("unknown cost function {other:?}"))),
            },
        };
        if price.weight == 0 {
            return Ok(());
        }
        let applies = required(node, "AppliesTo")?;
        let limits = || (number(node, "Minimum").unwrap_or(0), number(node, "Maximum").unwrap_or(0));
        let kind = node.tag_name().name();
        match kind {
            "AvoidClashesConstraint"
            | "AvoidUnavailableTimesConstraint"
            | "LimitIdleTimesConstraint"
            | "ClusterBusyTimesConstraint"
            | "LimitBusyTimesConstraint"
            | "LimitWorkloadConstraint" => {
                let (min, max) = limits();
                let rule = match kind {
                    "AvoidClashesConstraint" => ResourceRule::NoClashes,
                    "AvoidUnavailableTimesConstraint" => ResourceRule::Unavailable(self.times(node)?),
                    "LimitIdleTimesConstraint" => ResourceRule::IdleTimes { groups: self.time_groups(node)?, min, max },
                    "ClusterBusyTimesConstraint" => {
                        ResourceRule::BusyGroups { groups: self.time_groups(node)?, min, max }
                    }
                    "LimitBusyTimesConstraint" => ResourceRule::BusyTimes { groups: self.time_groups(node)?, min, max },
                    _ => ResourceRule::Workload { min: min as f64, max: max as f64 },
                };
                for resource in self.resources(applies)? {
                    problem.resource_rules[resource].push((rule.clone(), price));
                }
            }
            "AvoidSplitAssignmentsConstraint"
            | "SpreadEventsConstraint"
            | "LinkEventsConstraint"
            | "OrderEventsConstraint" => self.add_group_rule(node, applies, price, problem)?,
            _ => self.add_event_rule(node, applies, price, problem)?,
        }
        Ok(())
    }

    fn add_group_rule(&self, node: Node, applies: Node, price: Price, problem: &mut Problem) -> Result<()> {
        match node.tag_name().name() {
            "AvoidSplitAssignmentsConstraint" => {
                let name = text(node, "Role");
                for events in self.groups(applies)? {
                    let role_in = |&e: &usize| Some((e, problem.events[e].roles.iter().position(|r| r.name == name)?));
                    let rule = GroupRule::SameResource(events.iter().filter_map(role_in).collect());
                    problem.groups.push(Group { events, rule, price });
                }
            }
            "SpreadEventsConstraint" => {
                let mut spread = vec![];
                for group in children(required(node, "TimeGroups")?, "TimeGroup") {
                    let times = self.time_groups.get(reference(group)?)?.clone();
                    spread.push((times, required_number(group, "Minimum")?, required_number(group, "Maximum")?));
                }
                for events in self.groups(applies)?.into_iter().filter(|g| !g.is_empty()) {
                    problem.groups.push(Group { events, rule: GroupRule::Spread(spread.clone()), price });
                }
            }
            "LinkEventsConstraint" => {
                for events in self.groups(applies)? {
                    problem.groups.push(Group { events, rule: GroupRule::Together, price });
                }
            }
            _ => {
                for pair in children(required(applies, "EventPairs")?, "EventPair") {
                    let event = |tag| self.events.get(reference(required(pair, tag)?)?);
                    let rule = GroupRule::Order {
                        min: number(pair, "MinSeparation").unwrap_or(0),
                        max: number(pair, "MaxSeparation").unwrap_or(1 << 30),
                    };
                    let events = vec![event("FirstEvent")?, event("SecondEvent")?];
                    problem.groups.push(Group { events, rule, price });
                }
            }
        }
        Ok(())
    }

    fn add_event_rule(&self, node: Node, applies: Node, price: Price, problem: &mut Problem) -> Result<()> {
        let (min, max) = (number(node, "Minimum").unwrap_or(0), number(node, "Maximum").unwrap_or(0));
        let duration = number(node, "Duration").unwrap_or(0);
        let role_name = text(node, "Role");
        let open_role = |event: &Event| event.roles.iter().position(|r| r.name == role_name && r.fixed.is_none());
        let kind = node.tag_name().name();
        for e in self.events(applies)? {
            let event = &problem.events[e];
            let rule = match kind {
                "AssignTimeConstraint" => event.fixed_time.is_none().then_some(EventRule::NeedsTime),
                "PreferTimesConstraint" if event.fixed_time.is_some() => None,
                "PreferTimesConstraint" => Some(EventRule::StartsAt { times: self.times(node)?, duration }),
                "SplitEventsConstraint" => Some(EventRule::Lessons {
                    shortest: number(node, "MinimumDuration").unwrap_or(0),
                    longest: number(node, "MaximumDuration").unwrap_or(0),
                    min: number(node, "MinimumAmount").unwrap_or(0),
                    max: number(node, "MaximumAmount").unwrap_or(0),
                }),
                "DistributeSplitEventsConstraint" => Some(EventRule::LessonsOf { duration, min, max }),
                "AssignResourceConstraint" => open_role(event).map(|role| EventRule::NeedsResource { role }),
                "PreferResourcesConstraint" => match open_role(event) {
                    None => None,
                    Some(role) => {
                        let mut allowed = vec![false; problem.resources.len()];
                        for resource in self.resources(node)? {
                            allowed[resource] = true;
                        }
                        Some(EventRule::Prefers { role, allowed })
                    }
                },
                _ => {
                    problem.ignored.push(kind.to_owned());
                    return Ok(());
                }
            };
            if let Some(rule) = rule {
                problem.event_rules[e].push((rule, price));
            }
        }
        Ok(())
    }
}

/// The stored solutions of the first problem of the archive.
pub(super) fn solutions(root: Node, problem: &Problem) -> Result<Vec<Vec<Lesson>>> {
    let times = Index::new("time", &problem.times);
    let resources = Index::new("resource", &problem.resources);
    let events = Index::new("event", problem.events.iter().map(|e| &e.id));
    let whole = |e: usize| Lesson {
        event: e,
        duration: problem.events[e].duration,
        start: problem.events[e].fixed_time,
        resources: problem.events[e].roles.iter().map(|r| r.fixed).collect(),
    };
    let ours = |s: &Node| s.has_tag_name("Solution") && s.attribute("Reference") == Some(problem.id.as_str());
    let mut solutions = vec![];
    for solution in root.descendants().filter(ours) {
        let mut lessons = vec![];
        let mut seen = vec![false; problem.events.len()];
        for node in child(solution, "Events").into_iter().flat_map(|list| children(list, "Event")) {
            let e = events.get(reference(node)?)?;
            seen[e] = true;
            let mut lesson = whole(e);
            if let Some(duration) = number(node, "Duration") {
                lesson.duration = usize::try_from(duration).map_err(|_| Error::new("a lesson of negative length"))?;
            }
            if let Some(time) = child(node, "Time") {
                lesson.start = Some(times.get(reference(time)?)?);
            }
            for place in child(node, "Resources").into_iter().flat_map(|list| children(list, "Resource")) {
                let name = text(place, "Role");
                if let Some(role) = problem.events[e].roles.iter().position(|r| r.name == name) {
                    lesson.resources[role] = Some(resources.get(reference(place)?)?);
                }
            }
            lessons.push(lesson);
        }
        lessons.extend((0..seen.len()).filter(|&e| !seen[e]).map(whole));
        solutions.push(lessons);
    }
    Ok(solutions)
}

/// The archive with one more group of solutions.
pub(super) fn write(archive: &str, problem: &Problem, timetable: &Timetable) -> String {
    let mut events = String::new();
    for lesson in &timetable.lessons {
        let event = &problem.events[lesson.event];
        let _ = write!(events, "<Event Reference=\"{}\"><Duration>{}</Duration>", escape(&event.id), lesson.duration);
        if let Some(start) = lesson.start {
            let _ = write!(events, "<Time Reference=\"{}\"/>", escape(&problem.times[start]));
        }
        let mut open = String::new();
        for (role, resource) in event.roles.iter().zip(&lesson.resources) {
            if let (None, Some(resource)) = (role.fixed, *resource) {
                let name = escape(&problem.resources[resource]);
                let _ = write!(open, "<Resource Reference=\"{name}\"><Role>{}</Role></Resource>", escape(&role.name));
            }
        }
        if !open.is_empty() {
            let _ = write!(events, "<Resources>{open}</Resources>");
        }
        events.push_str("</Event>\n");
    }
    let group = format!(
        "<SolutionGroup Id=\"bellwise\"><MetaData><Contributor>bellwise</Contributor><Date/><Description/></MetaData>\n\
         <Solution Reference=\"{}\"><Events>\n{events}</Events></Solution></SolutionGroup>",
        escape(&problem.id)
    );
    if let Some(end) = archive.rfind("</SolutionGroups>") {
        return format!("{}{group}\n{}", &archive[..end], &archive[end..]);
    }
    let end = archive.rfind("</HighSchoolTimetableArchive>").unwrap_or(archive.len());
    let start = archive[..end].rfind("<SolutionGroups").unwrap_or(end);
    format!("{}<SolutionGroups>{group}</SolutionGroups>\n{}", &archive[..start], &archive[end..])
}
