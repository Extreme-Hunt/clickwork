//! Changes to the list of steps, and going back on them.

use crate::model::{Kind, Setup, Source, Step, Trigger};

/// Where a step is: in order, in a group, or at the same time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Order(usize),
    Group(usize, usize),
    Beside(usize),
}

impl Setup {
    fn place(&self, id: u32) -> Option<Place> {
        let at = |steps: &[Step]| steps.iter().position(|step| step.id == id);
        if let Some(i) = at(&self.beside) {
            return Some(Place::Beside(i));
        }
        let in_group = |(i, step): (usize, &Step)| Some(Place::Group(i, at(&step.steps)?));
        at(&self.order)
            .map(Place::Order)
            .or_else(|| self.order.iter().enumerate().find_map(in_group))
    }

    pub fn is_beside(&self, id: u32) -> bool {
        matches!(self.place(id), Some(Place::Beside(_)))
    }

    /// Its number in the list. The first step is 1.
    pub fn number(&self, id: u32) -> Option<usize> {
        self.steps().position(|(step, _)| step.id == id).map(|i| i + 1)
    }

    fn take(&mut self, place: Place) -> Step {
        match place {
            Place::Order(i) => self.order.remove(i),
            Place::Group(i, j) => self.order[i].steps.remove(j),
            Place::Beside(i) => self.beside.remove(i),
        }
    }

    fn put(&mut self, place: Place, step: Step) {
        match place {
            Place::Order(i) => self.order.insert(i, step),
            Place::Group(i, j) => self.order[i].steps.insert(j, step),
            Place::Beside(i) => self.beside.insert(i, step),
        }
    }

    /// Adds a step in order, after the one with the id `after` or the group it is in. Returns its
    /// own id.
    pub fn add(&mut self, step: Step, after: u32) -> u32 {
        let at = match self.place(after) {
            Some(Place::Order(i) | Place::Group(i, _)) => i + 1,
            _ => self.order.len(),
        };
        self.put_new(Place::Order(at), step)
    }

    pub fn add_beside(&mut self, step: Step) -> u32 {
        self.put_new(Place::Beside(self.beside.len()), step)
    }

    pub fn add_to_group(&mut self, step: Step, group: u32) -> Option<u32> {
        let Some(Place::Order(i)) = self.place(group) else { return None };
        Some(self.put_new(Place::Group(i, self.order[i].steps.len()), step))
    }

    fn put_new(&mut self, place: Place, mut step: Step) -> u32 {
        let id = self.next_id();
        step.id = id;
        for (inner, id) in step.steps.iter_mut().zip(id + 1..) {
            inner.id = id;
        }
        self.put(place, step);
        id
    }

    /// Triggers that wait for this step have to be set again.
    pub fn remove(&mut self, id: u32) {
        let Some(place) = self.place(id) else { return };
        let removed = self.take(place);
        let gone = |step: Option<u32>| {
            step.is_some_and(|s| s == id || removed.steps.iter().any(|inner| inner.id == s))
        };
        let groups = self.order.iter_mut().flat_map(|step| &mut step.steps);
        // A step in order can't wait for another one, so only these do.
        for step in self.beside.iter_mut().chain(groups) {
            for trigger in [&mut step.begin_on, &mut step.end_on] {
                if gone(trigger.step) {
                    trigger.step = None;
                }
            }
        }
    }

    /// Puts a copy after it. Returns the id of the copy.
    pub fn duplicate(&mut self, id: u32) -> Option<u32> {
        let place = self.place(id)?;
        let step = self.step(id)?.clone();
        let after = match place {
            Place::Order(i) => Place::Order(i + 1),
            Place::Group(i, j) => Place::Group(i, j + 1),
            Place::Beside(i) => Place::Beside(i + 1),
        };
        Some(self.put_new(after, step))
    }

    /// Moves a step one place up or down, also into a group and out of it. Returns false if it is
    /// at the end already.
    pub fn shift(&mut self, id: u32, up: bool) -> bool {
        let Some(from) = self.place(id) else { return false };
        let is_group = |i: usize| self.order[i].kind == Kind::Group;
        let to = match from {
            Place::Beside(0) if up => return false,
            Place::Beside(i) if up => Place::Beside(i - 1),
            Place::Beside(i) if i + 1 < self.beside.len() => Place::Beside(i + 1),
            Place::Beside(_) => return false,
            Place::Group(i, 0) if up => Place::Order(i),
            Place::Group(i, j) if up => Place::Group(i, j - 1),
            Place::Group(i, j) if j + 1 < self.order[i].steps.len() => Place::Group(i, j + 1),
            Place::Group(i, _) => Place::Order(i + 1),
            Place::Order(0) if up => return false,
            Place::Order(i) if up && is_group(i - 1) && !is_group(i) => {
                Place::Group(i - 1, self.order[i - 1].steps.len())
            }
            Place::Order(i) if up => Place::Order(i - 1),
            Place::Order(i) if i + 1 == self.order.len() => return false,
            // The group moves up when the step above it is taken out.
            Place::Order(i) if is_group(i + 1) && !is_group(i) => Place::Group(i, 0),
            Place::Order(i) => Place::Order(i + 1),
        };
        let step = self.take(from);
        self.put(to, step);
        true
    }

    /// Moves a step to the end of the other list.
    pub fn set_beside(&mut self, id: u32, beside: bool) {
        if let Some(place) = self.place(id)
            && self.is_beside(id) != beside
        {
            let mut step = self.take(place);
            if !beside {
                only_by_user(&mut step);
            }
            let end = if beside {
                Place::Beside(self.beside.len())
            } else {
                Place::Order(self.order.len())
            };
            self.put(end, step);
        }
    }
}

/// A step in order can only wait for the user, not for the other steps.
fn only_by_user(step: &mut Step) {
    if step.end_on.source != Source::Me {
        step.end_on = Trigger::default();
    }
}

impl Setup {
    /// Makes a setup from a file fit to be edited: every step gets a number of its own.
    pub fn repair(&mut self) {
        let mut used = vec![];
        let groups = self.order.iter_mut().flat_map(|step| {
            only_by_user(step);
            step.steps.iter_mut().for_each(only_by_user);
            let Step { id, steps, .. } = step;
            std::iter::once(id).chain(steps.iter_mut().map(|step| &mut step.id))
        });
        let ids: Vec<&mut u32> =
            groups.chain(self.beside.iter_mut().map(|step| &mut step.id)).collect();
        let highest = ids.iter().map(|id| **id).filter(|id| *id < HIGHEST).max();
        let mut next = highest.unwrap_or(0) + 1;
        for id in ids {
            if *id >= HIGHEST || used.contains(id) {
                *id = next;
                next += 1;
            }
            used.push(*id);
        }
    }
}

/// Far more than anyone needs, and far from where the numbers run out.
const HIGHEST: u32 = 1 << 30;

const MOST: usize = 100;

/// Earlier versions of the setup.
pub struct History {
    past: Vec<Setup>,
    future: Vec<Setup>,
    current: Setup,
    /// The field that the last change was typed in.
    field: Option<u64>,
}

impl History {
    pub fn new(setup: Setup) -> Self {
        Self { past: vec![], future: vec![], current: setup, field: None }
    }

    /// Notices a change. Everything typed in one field counts as one change.
    pub fn note(&mut self, setup: &Setup, field: Option<u64>) {
        if *setup == self.current {
            return;
        }
        let before = std::mem::replace(&mut self.current, setup.clone());
        if field.is_none() || field != self.field {
            self.past.push(before);
            if self.past.len() > MOST {
                self.past.remove(0);
            }
        }
        self.field = field;
        self.future.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub fn undo(&mut self) -> Option<Setup> {
        let setup = self.past.pop()?;
        self.future.push(std::mem::replace(&mut self.current, setup));
        self.field = None;
        Some(self.current.clone())
    }

    pub fn redo(&mut self) -> Option<Setup> {
        let setup = self.future.pop()?;
        self.past.push(std::mem::replace(&mut self.current, setup));
        self.field = None;
        Some(self.current.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(id: u32) -> Step {
        Step { id, ..Step::default() }
    }

    /// 1, a group 2 with 3 and 4, 5; and 6 and 7 at the same time.
    fn setup() -> Setup {
        let group = Step { kind: Kind::Group, steps: vec![step(3), step(4)], ..step(2) };
        Setup {
            order: vec![step(1), group, step(5)],
            beside: vec![step(6), step(7)],
            ..Setup::default()
        }
    }

    /// "1 2(3 4) 5 | 6 7"
    fn text(setup: &Setup) -> String {
        let one = |step: &Step| {
            let inner: Vec<_> = step.steps.iter().map(|s| s.id.to_string()).collect();
            let group = step.kind == Kind::Group;
            if group { format!("{}({})", step.id, inner.join(" ")) } else { step.id.to_string() }
        };
        let list = |steps: &[Step]| steps.iter().map(one).collect::<Vec<_>>().join(" ");
        format!("{} | {}", list(&setup.order), list(&setup.beside))
    }

    #[test]
    fn a_step_moves_through_groups_and_back() {
        let mut setup = setup();
        for expected in [
            "2(1 3 4) 5 | 6 7",
            "2(3 1 4) 5 | 6 7",
            "2(3 4 1) 5 | 6 7",
            "2(3 4) 1 5 | 6 7",
            "2(3 4) 5 1 | 6 7",
        ] {
            assert!(setup.shift(1, false));
            assert_eq!(text(&setup), expected);
        }
        assert!(!setup.shift(1, false));
        for expected in [
            "2(3 4) 1 5 | 6 7",
            "2(3 4 1) 5 | 6 7",
            "2(3 1 4) 5 | 6 7",
            "2(1 3 4) 5 | 6 7",
            "1 2(3 4) 5 | 6 7",
        ] {
            assert!(setup.shift(1, true));
            assert_eq!(text(&setup), expected);
        }
        assert!(!setup.shift(1, true));
        assert!(setup.shift(2, false) && setup.shift(6, false));
        assert_eq!(text(&setup), "1 5 2(3 4) | 7 6");
        assert!(!setup.shift(2, false) && !setup.shift(6, false) && !setup.shift(99, true));
    }

    #[test]
    fn steps_are_added_and_copied_with_ids_of_their_own() {
        let mut setup = setup();
        assert_eq!(setup.add(step(1), 1), 8);
        assert_eq!(setup.add(step(1), 3), 9, "after the group");
        assert_eq!(setup.add(step(1), 7), 10, "at the end");
        assert_eq!(setup.add_to_group(step(1), 2), Some(11));
        assert_eq!(setup.add_beside(step(1)), 12);
        assert_eq!(text(&setup), "1 8 2(3 4 11) 9 5 10 | 6 7 12");
        assert_eq!(setup.duplicate(2), Some(13));
        assert_eq!(setup.duplicate(6), Some(17));
        assert_eq!(text(&setup), "1 8 2(3 4 11) 13(14 15 16) 9 5 10 | 6 17 7 12");
        assert_eq!(setup.number(13), Some(7));
    }

    #[test]
    fn removing_a_step_clears_the_triggers_that_wait_for_it() {
        let mut setup = setup();
        let waits = |id| Trigger { source: Source::StepEnd, step: Some(id), ..Trigger::default() };
        setup.beside[0].begin_on = waits(5);
        setup.beside[0].end_on = waits(4);
        setup.beside[1].begin_on = waits(1);
        setup.remove(5);
        setup.remove(2);
        assert_eq!(text(&setup), "1 | 6 7");
        assert_eq!((setup.beside[0].begin_on.step, setup.beside[0].end_on.step), (None, None));
        assert_eq!(setup.beside[1].begin_on.step, Some(1));
    }

    #[test]
    fn a_step_changes_sides() {
        let mut setup = setup();
        setup.set_beside(4, true);
        setup.set_beside(6, false);
        setup.set_beside(1, false);
        assert_eq!(text(&setup), "1 2(3) 5 6 | 7 4");
    }

    #[test]
    fn a_file_with_wrong_numbers_is_repaired() {
        let mut setup = setup();
        setup.repair();
        assert_eq!(text(&setup), "1 2(3 4) 5 | 6 7", "nothing to repair");
        setup.order[1].steps[0].id = 1;
        setup.beside[0].id = u32::MAX;
        setup.beside[1].id = 1;
        setup.order[2].end_on.source = Source::Sequence;
        setup.repair();
        assert_eq!(text(&setup), "1 2(6 4) 5 | 7 8");
        assert_eq!(setup.order[2].end_on, Trigger::default());
        assert_eq!(setup.next_id(), 9);
    }

    #[test]
    fn every_change_can_be_undone() {
        let with = |rounds| Setup { rounds, ..Setup::default() };
        let mut history = History::new(with(1));
        assert_eq!((history.undo(), history.redo()), (None, None));
        history.note(&with(2), None);
        // Typed as 3, 35, 350.
        for rounds in [3, 35, 350] {
            history.note(&with(rounds), Some(9));
        }
        history.note(&with(4), Some(8));
        assert_eq!(history.undo(), Some(with(350)));
        assert_eq!(history.undo(), Some(with(2)));
        assert_eq!(history.redo(), Some(with(350)));
        history.note(&with(5), Some(9));
        assert!(!history.can_redo(), "a new change replaces what was undone");
        assert_eq!(history.undo(), Some(with(350)));
        for rounds in 1000..1500 {
            history.note(&with(rounds), None);
        }
        assert_eq!(std::iter::from_fn(|| history.undo()).count(), MOST);
    }
}
