//! Repairs a timetable that still breaks mandatory rules.
//!
//! It takes out the lessons in conflict and puts them back one by one. Each lesson pushes out those that it cannot live
//! with, and a memory of who pushed out whom keeps the search from going in circles. The idea is the *conflict-based
//! statistics* of Tomáš Müller's university timetabling (<https://www.unitime.org>).

use super::{Searcher, Unit};
use crate::problem::{EventRule, MANDATORY};

const MEMORY_BITS: u32 = 20;
/// What a clash with a lesson that cannot move adds to the value of a time: more than anything else can.
const FIXED_FOE: f64 = 1e9;

/// How often each unit, put at each time, pushed out each other unit. Rare collisions of the hash do no harm.
pub(super) struct Memory(Vec<f32>);

impl Memory {
    pub fn new() -> Self {
        Self(vec![0.0; 1 << MEMORY_BITS])
    }

    fn at(&mut self, who: u32, start: i16, pushed: u32) -> &mut f32 {
        let key = u64::from(who) << 32 ^ (start as u64) << 24 ^ u64::from(pushed);
        &mut self.0[(key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - MEMORY_BITS)) as usize]
    }
}

impl<const W: usize> Searcher<'_, W> {
    /// Identifies a unit by the slot of its first event.
    fn id(&self, unit: Unit) -> u32 {
        self.slot(self.plan.bundles[unit.bundle].events[0], unit.piece)
    }

    fn take_out(&mut self, unit: Unit, out: &mut Vec<Unit>) {
        let (duration, _) = self.shape(unit);
        self.put(unit, duration, -1);
        self.state.settle();
        out.push(unit);
    }

    /// Stops when every lesson has a time, or when the search is over.
    pub(super) fn rebuild(&mut self, memory: &mut Memory) {
        self.state.begin();
        let mut out = self.take_out_conflicts();
        let absence = self.cost_of_absence();
        let plan = self.plan;
        let mut foes = vec![];
        let mut steps = 0u32;
        while !out.is_empty() {
            if steps.is_multiple_of(16) && self.is_over(self.clock.seconds()) {
                break;
            }
            steps += 1;
            self.state.begin();
            let unit = self.pick_hard_one(&mut out);
            let (duration, _) = self.shape(unit);
            let starts = &plan.bundles[unit.bundle].starts[duration as usize];
            let Some(&first) = starts.first() else { continue };
            let id = self.id(unit);
            let mut best = (f64::MAX, first);
            for &start in starts {
                self.put(unit, duration, start);
                self.refit(unit);
                self.state.settle();
                self.foes(unit, &mut foes);
                let mut value = (self.mandatory() - self.quarrels(unit)) as f64;
                for &foe in &foes {
                    if plan.bundles[foe.bundle].fixed {
                        value += FIXED_FOE;
                        continue;
                    }
                    let foe = self.id(foe);
                    value += absence[foe as usize] as f64 + f64::from(*memory.at(id, start, foe));
                }
                value += (self.state.cost % MANDATORY) as f64 / self.mandatory_weight * self.optional_weight;
                value += self.random.unit() * 0.5;
                if value < best.0 {
                    best = (value, start);
                }
            }
            self.put(unit, duration, best.1);
            self.refit(unit);
            self.state.settle();
            self.foes(unit, &mut foes);
            // a fixed lesson stays, and so does the clash with it
            for &foe in foes.iter().filter(|foe| !plan.bundles[foe.bundle].fixed) {
                *memory.at(id, best.1, self.id(foe)) += 1.0;
                self.take_out(foe, &mut out);
            }
            self.remember_best();
            if self.best < MANDATORY {
                break;
            }
        }
        self.state.begin();
    }

    fn take_out_conflicts(&mut self) -> Vec<Unit> {
        let plan = self.plan;
        let (mut out, mut foes) = (vec![], vec![]);
        for i in 0..self.live.len() {
            let bundle = self.live[i];
            for piece in 0..self.state.slots_of[plan.bundles[bundle].events[0]].len() {
                let unit = Unit { bundle, piece };
                let (duration, start) = self.shape(unit);
                if duration == 0 {
                    continue;
                }
                if start < 0 {
                    out.push(unit);
                    continue;
                }
                self.foes(unit, &mut foes);
                if !foes.is_empty() {
                    self.take_out(unit, &mut out);
                }
            }
        }
        // rules that one resource or one event breaks alone: one of its units goes out
        for resource in 0..self.state.busy.len() {
            if !self.state.resource_is_broken(resource) {
                continue;
            }
            for _ in 0..20 {
                let time = self.random.below(self.state.times);
                if self.state.uses(resource, time) != 1 {
                    continue;
                }
                let unit = self.owner(self.state.user(resource, time));
                if !plan.bundles[unit.bundle].fixed {
                    self.take_out(unit, &mut out);
                    break;
                }
            }
        }
        for event in 0..plan.bundle_of.len() {
            let bundle = plan.bundle_of[event];
            if plan.bundles[bundle].fixed || !self.state.event_is_broken(event) {
                continue;
            }
            for piece in 0..self.state.slots_of[event].len() {
                let unit = Unit { bundle, piece };
                let (duration, start) = self.shape(unit);
                if duration > 0 && start >= 0 {
                    self.take_out(unit, &mut out);
                }
            }
        }
        out
    }

    /// What each unit costs without a time, by its slot.
    fn cost_of_absence(&self) -> Vec<i64> {
        let mut absence = vec![0; self.state.lessons.len()];
        for &bundle in &self.live {
            let events = &self.plan.bundles[bundle].events;
            for piece in 0..self.state.slots_of[events[0]].len() {
                let id = self.slot(events[0], piece) as usize;
                let duration = i64::from(self.state.lessons[id].duration);
                let rules = events.iter().flat_map(|&event| self.state.rules.of_event(event));
                let needs_time = rules.filter(|(rule, _)| matches!(rule, EventRule::NeedsTime));
                absence[id] = needs_time.map(|(_, price)| price.of(duration) / MANDATORY).sum();
            }
        }
        absence
    }

    /// Takes one of the units without a time, more often one that is hard to place.
    fn pick_hard_one(&mut self, out: &mut Vec<Unit>) -> Unit {
        let mut pick = self.random.below(out.len());
        for _ in 0..4 {
            let other = self.random.below(out.len());
            if self.hardness(out[other]) > self.hardness(out[pick]) {
                pick = other;
            }
        }
        out.swap_remove(pick)
    }

    fn hardness(&self, unit: Unit) -> i64 {
        let bundle = &self.plan.bundles[unit.bundle];
        let duration = self.shape(unit).0 as usize;
        4 * (duration * bundle.roles) as i64 - bundle.starts[duration].len() as i64
    }
}
