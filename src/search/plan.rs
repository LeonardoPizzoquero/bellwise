//! What the search may change: which events move together, how they can be split and when they can begin.

use crate::mask::Mask;
use crate::problem::{EventRule, GroupRule, MANDATORY, Price, Problem, ResourceRule};

/// Ways to split an event that are kept, cheapest first.
const MOST_SPLITS: usize = 40;
const MOST_PARTITIONS: usize = 4000;

/// Events that always happen at the same times, and so move together.
pub(super) struct Bundle {
    pub events: Vec<usize>,
    /// Whether the problem already says when.
    pub fixed: bool,
    /// The durations of the lessons, in each way to split the events.
    pub splits: Vec<Vec<u16>>,
    /// Where a lesson can begin, by duration.
    pub starts: Vec<Vec<i16>>,
    /// How many places for resources one lesson fills.
    pub roles: usize,
}

/// A place whose resource the search chooses.
pub(super) struct OpenRole {
    pub event: usize,
    pub role: usize,
    /// The resources that fit. -1 leaves it empty, where that is allowed.
    pub candidates: Vec<i32>,
}

pub(super) struct Plan<const W: usize> {
    pub bundles: Vec<Bundle>,
    pub bundle_of: Vec<usize>,
    pub open: Vec<OpenRole>,
    pub open_of: Vec<Vec<usize>>,
    /// When each resource can never be used.
    pub closed: Vec<Mask<W>>,
}

impl<const W: usize> Plan<W> {
    /// `optional_links` also ties events that only an optional rule wants at the same time.
    pub fn new(problem: &Problem, optional_links: bool) -> Self {
        let (groups, bundle_of) = linked_events(problem, optional_links);
        let closed: Vec<Mask<W>> = (0..problem.resources.len()).map(|r| closed_times(problem, r)).collect();
        let bundles = groups.into_iter().map(|events| bundle(problem, events, &closed)).collect();
        let mut open = vec![];
        let mut open_of = vec![vec![]; problem.events.len()];
        for (e, event) in problem.events.iter().enumerate() {
            for (role, place) in event.roles.iter().enumerate().filter(|(_, place)| place.fixed.is_none()) {
                let candidates = candidates(problem, e, role, place.kind);
                if !candidates.is_empty() {
                    open_of[e].push(open.len());
                    open.push(OpenRole { event: e, role, candidates });
                }
            }
        }
        Self { bundles, bundle_of, open, open_of, closed }
    }
}

/// The groups of events that move together, and the group of each event.
fn linked_events(problem: &Problem, optional_links: bool) -> (Vec<Vec<usize>>, Vec<usize>) {
    fn root(parent: &mut [usize], mut event: usize) -> usize {
        while parent[event] != event {
            parent[event] = parent[parent[event]];
            event = parent[event];
        }
        event
    }
    let mut parent: Vec<usize> = (0..problem.events.len()).collect();
    for group in &problem.groups {
        if group.rule != GroupRule::Together || !(group.price.mandatory || optional_links) {
            continue;
        }
        for pair in group.events.windows(2) {
            if problem.events[pair[0]].duration == problem.events[pair[1]].duration {
                let (a, b) = (root(&mut parent, pair[0]), root(&mut parent, pair[1]));
                parent[a] = b;
            }
        }
    }
    let mut position = vec![usize::MAX; parent.len()];
    let (mut groups, mut group_of): (Vec<Vec<usize>>, Vec<usize>) = (vec![], vec![]);
    for event in 0..parent.len() {
        let root = root(&mut parent, event);
        if position[root] == usize::MAX {
            position[root] = groups.len();
            groups.push(vec![]);
        }
        groups[position[root]].push(event);
        group_of.push(position[root]);
    }
    (groups, group_of)
}

fn closed_times<const W: usize>(problem: &Problem, resource: usize) -> Mask<W> {
    let mut closed = Mask::EMPTY;
    for (rule, price) in &problem.resource_rules[resource] {
        if let (ResourceRule::Unavailable(times), true) = (rule, price.mandatory) {
            closed = closed.or(&Mask::of(times.iter().copied()));
        }
    }
    closed
}

fn bundle<const W: usize>(problem: &Problem, events: Vec<usize>, closed: &[Mask<W>]) -> Bundle {
    let duration = problem.events[events[0]].duration as u16;
    let fixed = events.iter().any(|&e| problem.events[e].fixed_time.is_some());
    let mut splits: Vec<(i64, Vec<u16>)> = if fixed { vec![vec![duration]] } else { ways_to_split(problem, events[0]) }
        .into_iter()
        .map(|split| (events.iter().map(|&e| split_cost(problem, e, &split)).sum(), split))
        .collect();
    splits.sort();
    let best = splits[0].0 / MANDATORY;
    splits.retain(|(cost, _)| cost / MANDATORY == best);
    splits.truncate(MOST_SPLITS);
    Bundle {
        fixed,
        splits: splits.into_iter().map(|(_, split)| split).collect(),
        starts: (0..=duration).map(|d| if d == 0 { vec![] } else { starts(problem, &events, d, closed) }).collect(),
        roles: events.iter().map(|&e| problem.events[e].roles.len()).sum(),
        events,
    }
}

/// Where lessons of this duration can begin: the times that break the fewest mandatory rules of their events.
fn starts<const W: usize>(problem: &Problem, events: &[usize], duration: u16, closed: &[Mask<W>]) -> Vec<i16> {
    let times = problem.times.len();
    let mut broken = vec![];
    let allowed: Vec<Mask<W>> = events
        .iter()
        .flat_map(|&e| &problem.event_rules[e])
        .filter_map(|(rule, price)| match rule {
            EventRule::StartsAt { times, duration: about }
                if price.mandatory && (*about == 0 || *about == i64::from(duration)) =>
            {
                Some(Mask::of(times.iter().copied()))
            }
            _ => None,
        })
        .collect();
    let resources: Vec<usize> =
        events.iter().flat_map(|&e| &problem.events[e].roles).filter_map(|role| role.fixed).collect();
    for start in 0..=times.saturating_sub(duration as usize) {
        if start + duration as usize > times {
            break;
        }
        let forbidden = allowed.iter().filter(|times| !times.has(start)).count();
        let lesson = start..start + duration as usize;
        let absent: usize = resources.iter().map(|&r| lesson.clone().filter(|&time| closed[r].has(time)).count()).sum();
        broken.push(forbidden + absent);
    }
    let least = broken.iter().min().copied().unwrap_or(0);
    (0..broken.len()).filter(|&start| broken[start] == least).map(|start| start as i16).collect()
}

fn candidates(problem: &Problem, event: usize, role: usize, kind: usize) -> Vec<i32> {
    let mut candidates: Vec<i32> = problem.kinds[kind].iter().map(|&r| r as i32).collect();
    let mut may_be_empty = true;
    for (rule, price) in &problem.event_rules[event] {
        match rule {
            EventRule::Prefers { role: about, allowed } if *about == role && price.mandatory => {
                let fitting: Vec<i32> = candidates.iter().copied().filter(|&r| allowed[r as usize]).collect();
                if !fitting.is_empty() {
                    candidates = fitting;
                }
            }
            EventRule::NeedsResource { role: about } if *about == role => may_be_empty = false,
            _ => {}
        }
    }
    if may_be_empty {
        candidates.push(-1);
    }
    candidates
}

/// What the rules about the size of the lessons say of a split.
fn split_cost(problem: &Problem, event: usize, split: &[u16]) -> i64 {
    let outside = |value: usize, min: i64, max: i64| (min - value as i64).max(value as i64 - max).max(0);
    let cost = |(rule, price): &(EventRule<_>, Price)| {
        price.of(match rule {
            EventRule::Lessons { shortest, longest, min, max } => {
                let wrong = split.iter().filter(|&&d| !(*shortest..=*longest).contains(&i64::from(d))).count();
                wrong as i64 + outside(split.len(), *min, *max)
            }
            EventRule::LessonsOf { duration, min, max } => {
                outside(split.iter().filter(|&&d| i64::from(d) == *duration).count(), *min, *max)
            }
            _ => 0,
        })
    };
    problem.event_rules[event].iter().map(cost).sum()
}

/// Ways to split an event: first within what its rules ask for, and any way if few of those fit.
fn ways_to_split(problem: &Problem, event: usize) -> Vec<Vec<u16>> {
    let duration = problem.events[event].duration as u16;
    let (mut shortest, mut longest, mut most) = (1, duration, duration as usize);
    for (rule, _) in &problem.event_rules[event] {
        if let EventRule::Lessons { shortest: s, longest: l, max, .. } = rule {
            shortest = shortest.max(*s as u16);
            longest = longest.min((*l).clamp(0, i64::from(u16::MAX)) as u16);
            most = most.min(*max as usize);
        }
    }
    let mut ways = vec![];
    if shortest <= longest {
        partitions(duration, shortest, longest, most, &mut vec![], &mut ways);
    }
    if ways.len() < MOST_SPLITS {
        partitions(duration, 1, duration, duration as usize, &mut vec![], &mut ways);
    }
    ways.sort();
    ways.dedup();
    ways
}

fn partitions(left: u16, shortest: u16, longest: u16, most: usize, now: &mut Vec<u16>, ways: &mut Vec<Vec<u16>>) {
    if ways.len() > MOST_PARTITIONS {
        return;
    }
    if left == 0 {
        ways.push(now.clone());
        return;
    }
    if now.len() == most {
        return;
    }
    for piece in (shortest..=left.min(longest)).rev() {
        now.push(piece);
        partitions(left - piece, shortest, piece, most, now, ways);
        now.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partitions_respect_the_limits() {
        let mut ways = vec![];
        partitions(5, 1, 2, 3, &mut vec![], &mut ways);
        assert_eq!(ways, [vec![2, 2, 1]]);
        ways.clear();
        partitions(4, 1, 4, 4, &mut vec![], &mut ways);
        assert_eq!(ways.len(), 5);
    }
}
