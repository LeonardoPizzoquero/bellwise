//! The changes that the search tries on a timetable.

use super::{Searcher, Unit};
use crate::problem::{GroupRule, MANDATORY};

/// Longest chain of lessons that a swap of two times may move.
const LONGEST_CHAIN: usize = 24;
/// Most lessons that a swap of two stretches of time may move.
const LARGEST_WINDOW: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Move {
    Retime,
    Swap,
    Chain,
    Reshape,
    Reassign,
    RetimeTwice,
    Eject,
}

impl<const W: usize> Searcher<'_, W> {
    pub(super) fn try_move(&mut self, kind: Move) {
        match kind {
            Move::Retime => self.retime(),
            Move::Swap => self.swap(),
            Move::Chain if self.random.unit() < self.lane.window => self.swap_windows(),
            Move::Chain => self.swap_times(),
            Move::Reshape => self.reshape(),
            Move::Reassign => self.reassign(),
            Move::RetimeTwice => {
                self.retime();
                self.retime();
            }
            Move::Eject => self.eject(),
        }
    }

    /// The unit that owns a slot.
    pub(super) fn owner(&self, slot: u32) -> Unit {
        let event = self.state.lessons[slot as usize].event as usize;
        Unit { bundle: self.plan.bundle_of[event], piece: (slot - self.state.slots_of[event][0]) as usize }
    }

    pub(super) fn slot(&self, event: usize, piece: usize) -> u32 {
        self.state.slots_of[event][piece]
    }

    /// The duration and the start of a unit.
    pub(super) fn shape(&self, unit: Unit) -> (u16, i16) {
        let first = self.plan.bundles[unit.bundle].events[0];
        let lesson = &self.state.lessons[self.slot(first, unit.piece) as usize];
        (lesson.duration, lesson.start)
    }

    pub(super) fn put(&mut self, unit: Unit, duration: u16, start: i16) {
        let plan = self.plan;
        for &event in &plan.bundles[unit.bundle].events {
            let slot = self.slot(event, unit.piece);
            self.state.set_shape(slot, duration, start);
        }
    }

    fn can_start(&self, unit: Unit, duration: u16, start: i16) -> bool {
        self.plan.bundles[unit.bundle].starts[duration as usize].contains(&start)
    }

    /// A unit of some resource or event with a cost, if a few looks find one.
    pub(super) fn sore_unit(&mut self) -> Option<Unit> {
        for _ in 0..12 {
            if self.random.below(4) > 0 {
                let resource = self.random.below(self.state.busy.len());
                if !self.state.resource_costs(resource) {
                    continue;
                }
                for _ in 0..6 {
                    let time = self.random.below(self.state.times);
                    if self.state.uses(resource, time) == 1 {
                        let unit = self.owner(self.state.user(resource, time));
                        if !self.plan.bundles[unit.bundle].fixed {
                            return Some(unit);
                        }
                    }
                }
            } else {
                let event = self.random.below(self.plan.bundle_of.len());
                let bundle = self.plan.bundle_of[event];
                if self.plan.bundles[bundle].fixed || !self.state.event_costs(event) {
                    continue;
                }
                let unit = Unit { bundle, piece: self.random.below(self.state.slots_of[event].len()) };
                if self.shape(unit).0 > 0 {
                    return Some(unit);
                }
            }
        }
        None
    }

    /// Some unit, often one with a cost.
    fn unit(&mut self) -> Option<Unit> {
        if self.random.unit() < 0.3
            && let Some(unit) = self.sore_unit()
        {
            return Some(unit);
        }
        let bundle = self.random.pick(&self.live)?;
        let pieces = self.state.slots_of[self.plan.bundles[bundle].events[0]].len();
        (0..8).find_map(|_| {
            let unit = Unit { bundle, piece: self.random.below(pieces) };
            (self.shape(unit).0 > 0).then_some(unit)
        })
    }

    fn some_start(&mut self, unit: Unit, duration: u16) -> Option<i16> {
        let plan = self.plan;
        self.random.pick(&plan.bundles[unit.bundle].starts[duration as usize])
    }

    /// Moves a unit to another time.
    fn retime(&mut self) {
        let Some(unit) = self.unit() else { return };
        let (duration, _) = self.shape(unit);
        let Some(start) = self.some_start(unit, duration) else { return };
        self.put(unit, duration, start);
        if !self.plan.open.is_empty() && self.random.below(2) == 0 {
            self.refit(unit);
        }
    }

    /// After a unit has moved: replaces resources that are busy or closed now by free ones.
    pub(super) fn refit(&mut self, unit: Unit) {
        let plan = self.plan;
        if plan.open.is_empty() {
            return;
        }
        for &event in &plan.bundles[unit.bundle].events {
            let slot = self.slot(event, unit.piece);
            for &open in &plan.open_of[event] {
                let role = plan.open[open].role;
                let lesson = &self.state.lessons[slot as usize];
                if lesson.start < 0 {
                    continue;
                }
                let times = lesson.times();
                let unfit = usize::try_from(lesson.resources[role]).map_or(true, |r| {
                    times.clone().any(|time| self.state.uses(r, time) > 1 || plan.closed[r].has(time))
                });
                if !unfit {
                    continue;
                }
                for _ in 0..12 {
                    let Some(candidate) = self.random.pick(&plan.open[open].candidates) else { break };
                    let free = usize::try_from(candidate).is_ok_and(|r| {
                        !times.clone().any(|time| self.state.busy[r].has(time) || plan.closed[r].has(time))
                    });
                    if free {
                        self.state.set_resource(slot, role, candidate);
                        break;
                    }
                }
            }
        }
    }

    /// Swaps the times of two units that share a resource.
    fn swap(&mut self) {
        let Some(unit) = self.unit() else { return };
        let (duration, start) = self.shape(unit);
        if start < 0 {
            return;
        }
        let plan = self.plan;
        let Some(event) = self.random.pick(&plan.bundles[unit.bundle].events) else { return };
        let slot = self.slot(event, unit.piece) as usize;
        let resources = self.state.lessons[slot].resources.len();
        if resources == 0 {
            return;
        }
        let role = self.random.below(resources);
        let Ok(resource) = usize::try_from(self.state.lessons[slot].resources[role]) else { return };
        let own = self.state.lessons[slot].times();
        let Some(other_slot) = (0..12).find_map(|_| {
            let time = self.random.below(self.state.times);
            (self.state.uses(resource, time) == 1 && !own.contains(&time)).then(|| self.state.user(resource, time))
        }) else {
            return;
        };
        let other = self.owner(other_slot);
        if plan.bundles[other.bundle].fixed || other == unit {
            return;
        }
        let (other_duration, other_start) = self.shape(other);
        let (length, other_length) = (duration as i16, other_duration as i16);
        // lessons next to each other change their order, so that lessons of different lengths can swap too
        let (new, other_new) = if start + length == other_start {
            (start + other_length, start)
        } else if other_start + other_length == start {
            (other_start, other_start + length)
        } else {
            (other_start, start)
        };
        let times = self.state.times as i16;
        if new + length > times
            || other_new + other_length > times
            || !self.can_start(unit, duration, new)
            || !self.can_start(other, other_duration, other_new)
        {
            return;
        }
        self.put(unit, duration, new);
        self.put(other, other_duration, other_new);
    }

    /// The units that use a resource of `unit`, chosen by the problem, during `times`.
    fn neighbours(&self, unit: Unit, times: std::ops::Range<usize>, mut found: impl FnMut(u32)) {
        for &event in &self.plan.bundles[unit.bundle].events {
            let lesson = &self.state.lessons[self.slot(event, unit.piece) as usize];
            let roles = &self.state.rules.problem.events[event].roles;
            for (resource, role) in lesson.resources.iter().zip(roles) {
                if let (Ok(resource), Some(_)) = (usize::try_from(*resource), role.fixed) {
                    for time in times.clone().filter(|&time| self.state.uses(resource, time) == 1) {
                        found(self.state.user(resource, time));
                    }
                }
            }
        }
    }

    /// Moves a unit to another time, and everything it would clash with to its old time, and so on.
    fn swap_times(&mut self) {
        let Some(unit) = self.unit() else { return };
        let (duration, start) = self.shape(unit);
        if start < 0 {
            return;
        }
        let Some(target) = self.some_start(unit, duration) else { return };
        if start.abs_diff(target) < duration {
            return;
        }
        let across = |at: i16| if at == start { target } else { start };
        let mut chain = vec![unit];
        let mut next = 0;
        while next < chain.len() {
            let to = across(self.shape(chain[next]).1);
            let mut met = vec![];
            self.neighbours(chain[next], to as usize..to as usize + duration as usize, |slot| met.push(slot));
            for slot in met {
                let other = self.owner(slot);
                if self.plan.bundles[other.bundle].fixed
                    || self.shape(other) != (duration, to)
                    || chain.contains(&other)
                {
                    continue;
                }
                chain.push(other);
                if chain.len() > LONGEST_CHAIN {
                    return;
                }
            }
            next += 1;
        }
        for &unit in &chain {
            let to = across(self.shape(unit).1);
            if !self.can_start(unit, duration, to) {
                return;
            }
            self.put(unit, duration, to);
        }
        for unit in chain {
            self.refit(unit);
        }
    }

    /// Swaps two stretches of time of the same length, for a unit and everything tied to it by shared resources,
    /// whatever their durations.
    fn swap_windows(&mut self) {
        let Some(unit) = self.unit() else { return };
        let (duration, start) = self.shape(unit);
        if start < 0 {
            return;
        }
        let Some(target) = self.some_start(unit, duration) else { return };
        let (start, duration) = (i32::from(start), i32::from(duration));
        let length = duration + [0, 1, 1, 2][self.random.below(4)];
        let first = start - self.random.below((length - duration) as usize + 1) as i32;
        let second = i32::from(target) - (start - first);
        let times = self.state.times as i32;
        if first < 0
            || second < 0
            || first + length > times
            || second + length > times
            || (first - second).abs() < length
        {
            return;
        }
        let mut moved: Vec<(Unit, u16, i16)> = vec![];
        let mut waiting = vec![unit];
        while let Some(unit) = waiting.pop() {
            if moved.iter().any(|(done, ..)| *done == unit) {
                continue;
            }
            if self.plan.bundles[unit.bundle].fixed || moved.len() > LARGEST_WINDOW {
                return;
            }
            let (duration, start) = self.shape(unit);
            let (from, end) = (i32::from(start), i32::from(start) + i32::from(duration));
            let to = if from >= first && end <= first + length {
                from - first + second
            } else if from >= second && end <= second + length {
                from - second + first
            } else {
                return; // it is only partly inside
            };
            moved.push((unit, duration, to as i16));
            let mut met = vec![];
            self.neighbours(unit, to as usize..to as usize + duration as usize, |slot| met.push(slot));
            for slot in met {
                let other = self.owner(slot);
                if !waiting.contains(&other) {
                    waiting.push(other);
                }
            }
        }
        if moved.iter().any(|&(unit, duration, to)| !self.can_start(unit, duration, to)) {
            return;
        }
        for &(unit, duration, to) in &moved {
            self.put(unit, duration, to);
        }
        for (unit, ..) in moved {
            self.refit(unit);
        }
    }

    /// Splits an event in another way.
    fn reshape(&mut self) {
        let plan = self.plan;
        let Some(bundle) = self.random.pick(&self.live) else { return };
        let splits = &plan.bundles[bundle].splits;
        if splits.len() < 2 {
            return;
        }
        let mut wanted = splits[self.random.below(splits.len())].clone();
        // lessons that already have a wanted duration stay
        let mut free = vec![];
        for piece in 0..self.state.slots_of[plan.bundles[bundle].events[0]].len() {
            let unit = Unit { bundle, piece };
            let (duration, start) = self.shape(unit);
            if duration == 0 {
                free.push((unit, -1));
            } else if let Some(at) = wanted.iter().position(|&d| d == duration) {
                wanted.swap_remove(at);
            } else {
                free.push((unit, start));
            }
        }
        free.sort_by_key(|(_, start)| *start < 0);
        for (i, (unit, start)) in free.into_iter().enumerate() {
            if let Some(&duration) = wanted.get(i) {
                let keep = start >= 0 && self.can_start(unit, duration, start) && self.random.below(3) > 0;
                let Some(new) = (if keep { Some(start) } else { self.some_start(unit, duration) }) else { return };
                self.put(unit, duration, new);
            } else if self.shape(unit).0 > 0 {
                self.put(unit, 0, -1);
            }
        }
    }

    /// Gives another resource to a role, for all lessons of the event or for one.
    fn reassign(&mut self) {
        let plan = self.plan;
        if plan.open.is_empty() {
            return;
        }
        let open = &plan.open[self.random.below(plan.open.len())];
        let Some(resource) = self.random.pick(&open.candidates) else { return };
        let pieces = self.state.slots_of[open.event].len();
        if self.random.below(3) == 0 {
            for piece in 0..pieces {
                let slot = self.slot(open.event, piece);
                if self.state.lessons[slot as usize].duration > 0 {
                    self.state.set_resource(slot, open.role, resource);
                }
            }
            return;
        }
        let piece = self.random.below(pieces);
        let slot = self.slot(open.event, piece);
        let lesson = &self.state.lessons[slot as usize];
        let (times, old, exists) = (lesson.times(), lesson.resources[open.role], lesson.duration > 0);
        if !exists {
            return;
        }
        self.state.set_resource(slot, open.role, resource);
        // the lesson that has it now takes the old one
        let Ok(new) = usize::try_from(resource) else { return };
        if times.is_empty() || self.random.below(4) == 0 {
            return;
        }
        for time in times {
            if self.state.uses(new, time) != 2 {
                continue;
            }
            let other = self.state.user(new, time) ^ slot;
            if other == slot || other as usize >= self.state.lessons.len() {
                continue;
            }
            let lesson = &self.state.lessons[other as usize];
            let taken = plan.open_of[lesson.event as usize]
                .iter()
                .map(|&o| &plan.open[o])
                .find(|o| lesson.resources[o.role] == resource);
            if let Some(open) = taken
                && open.candidates.contains(&old)
            {
                self.state.set_resource(other, open.role, old);
            }
        }
    }

    /// Takes a unit that breaks a rule to its best other time, then does the same for the units it pushes out.
    fn eject(&mut self) {
        let Some(unit) = self.sore_unit() else { return };
        let plan = self.plan;
        let mut waiting = vec![unit];
        let mut seen: Vec<Unit> = vec![];
        while !waiting.is_empty() {
            if seen.len() >= 4 {
                return;
            }
            let hardest = (0..waiting.len()).min_by_key(|&i| {
                let (duration, _) = self.shape(waiting[i]);
                let bundle = &plan.bundles[waiting[i].bundle];
                bundle.starts[duration as usize].len() as i64 - 3 * (duration as usize * bundle.roles) as i64
            });
            let unit = waiting.swap_remove(hardest.unwrap_or(0));
            seen.push(unit);
            let (duration, start) = self.shape(unit);
            let starts = &plan.bundles[unit.bundle].starts[duration as usize];
            if starts.len() < 2 {
                continue;
            }
            let step = starts.len().div_ceil(64);
            let mut best = (f64::MAX, start);
            for &to in starts.iter().skip(self.random.below(step)).step_by(step).filter(|&&to| to != start) {
                self.put(unit, duration, to);
                self.state.settle();
                let value = self.value() + self.random.unit() * self.mandatory_weight;
                if value < best.0 {
                    best = (value, to);
                }
            }
            self.put(unit, duration, best.1);
            self.refit(unit);
            self.state.settle();
            for &event in &plan.bundles[unit.bundle].events {
                let slot = self.slot(event, unit.piece);
                let lesson = &self.state.lessons[slot as usize];
                for resource in lesson.resources.iter().filter_map(|&r| usize::try_from(r).ok()) {
                    for time in lesson.times().filter(|&time| self.state.uses(resource, time) == 2) {
                        if let Some(other) = self.other_user(resource, time, slot)
                            && !plan.bundles[other.bundle].fixed
                            && !seen.contains(&other)
                            && !waiting.contains(&other)
                        {
                            waiting.push(other);
                        }
                    }
                }
            }
        }
    }

    /// The other unit at a time where a resource has two lessons.
    fn other_user(&self, resource: usize, time: usize, slot: u32) -> Option<Unit> {
        let other = self.state.user(resource, time) ^ slot;
        let exists = other != slot && self.state.lessons.get(other as usize).is_some_and(|l| l.duration > 0);
        exists.then(|| self.owner(other))
    }

    /// Units that cannot stay together with this one where it is now.
    pub(super) fn foes(&self, unit: Unit, foes: &mut Vec<Unit>) {
        foes.clear();
        let mut add = |other: Unit| {
            if other != unit && !foes.contains(&other) {
                foes.push(other);
            }
        };
        for &event in &self.plan.bundles[unit.bundle].events {
            let slot = self.slot(event, unit.piece);
            let lesson = &self.state.lessons[slot as usize];
            if lesson.start < 0 {
                continue;
            }
            for resource in lesson.resources.iter().filter_map(|&r| usize::try_from(r).ok()) {
                for time in lesson.times() {
                    match self.state.uses(resource, time) {
                        0 | 1 => {}
                        2 => self.other_user(resource, time, slot).into_iter().for_each(&mut add),
                        _ => {
                            let there = |l: &crate::state::Placed| {
                                l.duration > 0 && l.times().contains(&time) && l.resources.contains(&(resource as i32))
                            };
                            let slots = (0..).zip(&self.state.lessons).filter(|(_, l)| there(l)).map(|(s, _)| s);
                            slots.map(|s| self.owner(s)).for_each(&mut add);
                        }
                    }
                }
            }
            for &group in &self.state.rules.groups_of[event] {
                if self.state.group_breaks(group) == 0 {
                    continue;
                }
                let group = &self.state.rules.groups[group];
                let (start, end) = (i64::from(lesson.start), lesson.times().end as i64);
                for &other in group.events.iter().filter(|&&other| other != event) {
                    for &slot in &self.state.slots_of[other] {
                        let theirs = &self.state.lessons[slot as usize];
                        if theirs.duration == 0 || theirs.start < 0 {
                            continue;
                        }
                        let (their_start, their_end) = (i64::from(theirs.start), theirs.times().end as i64);
                        let days = |length: i64| (start / length - their_start / length).abs();
                        let apart = match &group.rule {
                            GroupRule::DaysApart { day_length, min } => days(*day_length) >= *min,
                            GroupRule::Adjacent { day_length, .. } => {
                                days(*day_length) > 0 || end == their_start || their_end == start
                            }
                            GroupRule::TwoADay { day_length } => days(*day_length) > 0,
                            GroupRule::SameStart => their_start == start,
                            _ => true,
                        };
                        if !apart {
                            add(self.owner(slot));
                        }
                    }
                }
            }
        }
    }

    /// The part of the mandatory cost that comes from the clashes and groups of this unit.
    pub(super) fn quarrels(&self, unit: Unit) -> i64 {
        let mut sum = 0;
        for &event in &self.plan.bundles[unit.bundle].events {
            let lesson = &self.state.lessons[self.slot(event, unit.piece) as usize];
            sum += lesson
                .resources
                .iter()
                .filter_map(|&r| usize::try_from(r).ok())
                .map(|r| self.state.clashes(r))
                .sum::<i64>();
            sum += self.state.rules.groups_of[event].iter().map(|&g| self.state.group_breaks(g)).sum::<i64>();
        }
        sum
    }

    /// The mandatory cost now.
    pub(super) fn mandatory(&self) -> i64 {
        self.state.cost / MANDATORY
    }
}
