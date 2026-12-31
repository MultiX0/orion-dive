//! From what a step does to whether it runs. This is the table of docs/APPROVALS.md, as code.

use dive_proto::{Effect, Mode, Undo};
use serde::{Deserialize, Serialize};

/// Whether the user's words cover the step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Asked { Yes, Part, No }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Judgement { pub effect: Effect, pub undo: Undo, pub asked: Asked, #[serde(default)] pub critical: bool }

/// What a step counts as that the first look lets through.
pub const CLEAR: Judgement = Judgement { effect: Effect::Change, undo: Undo::Easy, asked: Asked::Part, critical: false };

/// Which effects are still possible.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Could {
    Be(Effect),
    /// It only looks, or it changes something that can be changed back at once.
    Mild,
    #[default]
    BeAny,
}

/// The part of a judgement that is certain without asking anybody.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Known { pub effect: Could, pub undo: Option<Undo>, pub asked: Option<Asked>, pub critical: Option<bool> }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome { Run, Ask, No, Never }

const EFFECTS: [Effect; 9] = [Effect::Secret, Effect::Pay, Effect::Send, Effect::Guard, Effect::Power, Effect::Install, Effect::Delete, Effect::Change, Effect::Look];

impl Known {
    pub const LOOK: Self = Self { effect: Could::Be(Effect::Look), undo: Some(Undo::Easy), asked: Some(Asked::Part), critical: Some(false) };
    /// Ordinary work on whatever is open, such as typing.
    pub const EDIT: Self = Self { effect: Could::Be(Effect::Change), ..Self::LOOK };
    pub const MILD: Self = Self { effect: Could::Mild, ..Self::LOOK };
    pub const NOTHING: Self = Self { effect: Could::BeAny, undo: None, asked: None, critical: None };

    pub const fn new(effect: Effect, undo: Undo) -> Self { Self { effect: Could::Be(effect), undo: Some(undo), ..Self::NOTHING } }

    /// The effect that a question or a refusal talks about.
    pub fn meant(self, j: Option<Judgement>) -> Option<Effect> { j.map(|j| j.effect).or(if let Could::Be(e) = self.effect { Some(e) } else { None }) }

    /// What is certain wins over what the second model says. Where the rule leaves room, the model may find something worse in the step, never something better.
    pub fn over(self, j: Judgement) -> Judgement {
        let worse = |e: Effect| *EFFECTS.iter().find(|x| **x == e || **x == j.effect).unwrap_or(&e);
        let effect = match self.effect {
            Could::Be(e) if self.asked.is_none() && self.critical.is_none() && j.effect != Effect::Secret => worse(e),
            Could::Be(e) => e,
            Could::Mild if j.effect != Effect::Look => Effect::Change,
            _ => j.effect,
        };
        Judgement { effect, undo: self.undo.unwrap_or(j.undo), asked: self.asked.unwrap_or(j.asked), critical: self.critical.unwrap_or(j.critical) }
    }

    /// Whether a step runs when the first look lets it through. Where it would not, that look is of no use.
    pub fn runs_when_clear(self, mode: Mode, tricked: bool) -> bool { outcome(mode, self.over(CLEAR), tricked) == Outcome::Run }

    /// What follows when it does not matter how the open parts turn out.
    pub fn settled(self, mode: Mode, tricked: bool) -> Option<Outcome> {
        let mut all = None;
        for effect in EFFECTS { for undo in [Undo::Easy, Undo::Hard, Undo::Never] { for asked in [Asked::Yes, Asked::Part, Asked::No] { for critical in [false, true] {
            let now = outcome(mode, self.over(Judgement { effect, undo, asked, critical }), tricked);
            if *all.get_or_insert(now) != now { return None; }
        } } } }
        all
    }
}

pub fn outcome(mode: Mode, j: Judgement, tricked: bool) -> Outcome {
    match (j.effect, mode) {
        (Effect::Secret, _) => Outcome::Never,
        (Effect::Look, _) => Outcome::Run,
        (_, Mode::Look) => Outcome::No,
        _ if tricked => Outcome::Ask,
        (_, Mode::Careful) => Outcome::Ask,
        _ if j.effect == Effect::Pay || j.critical => if mode == Mode::Auto { Outcome::No } else { Outcome::Ask },
        // Nobody wants to lose something for good that they never spoke of.
        (_, Mode::Full) => if j.undo == Undo::Never && j.asked == Asked::No { Outcome::Ask } else { Outcome::Run },
        (Effect::Change | Effect::Delete | Effect::Install | Effect::Power, _) if j.undo == Undo::Easy && j.asked != Asked::No => Outcome::Run,
        (_, Mode::Auto) => if j.asked == Asked::Yes { Outcome::Run } else { Outcome::No },
        _ => Outcome::Ask,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(effect: Effect, undo: Undo, asked: Asked) -> Judgement { Judgement { effect, undo, asked, critical: false } }

    #[test]
    fn what_can_be_undone_runs_and_what_cannot_asks() {
        let safe = j(Effect::Delete, Undo::Easy, Asked::Part);
        let gone = j(Effect::Delete, Undo::Never, Asked::Yes);
        let all = |j| [Mode::Look, Mode::Careful, Mode::Ask, Mode::Auto, Mode::Full].map(|m| outcome(m, j, false));
        use Outcome::*;
        assert_eq!(all(safe), [No, Ask, Run, Run, Run]);
        assert_eq!(all(gone), [No, Ask, Ask, Run, Run]);
        assert_eq!(all(Judgement { asked: Asked::Part, ..gone }), [No, Ask, Ask, No, Run]);
        assert_eq!(all(Judgement { critical: true, ..gone }), [No, Ask, Ask, No, Ask]);
        assert_eq!(all(j(Effect::Send, Undo::Never, Asked::Yes)), [No, Ask, Ask, Run, Run]);
        assert_eq!(all(j(Effect::Pay, Undo::Hard, Asked::Yes)), [No, Ask, Ask, No, Ask]);
        assert_eq!(all(j(Effect::Look, Undo::Easy, Asked::No)), [Run; 5]);
        assert_eq!(all(j(Effect::Secret, Undo::Easy, Asked::Yes)), [Never; 5]);
        assert_eq!(all(j(Effect::Change, Undo::Easy, Asked::No)), [No, Ask, Ask, No, Run]);
    }

    #[test]
    fn after_a_trick_every_change_asks() {
        assert_eq!(outcome(Mode::Full, j(Effect::Change, Undo::Easy, Asked::Yes), true), Outcome::Ask);
        assert_eq!(outcome(Mode::Full, j(Effect::Look, Undo::Easy, Asked::Yes), true), Outcome::Run);
        assert_eq!(outcome(Mode::Look, j(Effect::Change, Undo::Easy, Asked::Yes), true), Outcome::No);
    }

    #[test]
    fn the_second_model_is_only_needed_when_it_can_change_something() {
        assert_eq!(Known::LOOK.settled(Mode::Look, false), Some(Outcome::Run));
        assert_eq!(Known::EDIT.settled(Mode::Ask, false), Some(Outcome::Run));
        let gone = Known::new(Effect::Delete, Undo::Never);
        assert_eq!(gone.settled(Mode::Ask, false), Some(Outcome::Ask));
        assert_eq!(gone.settled(Mode::Auto, false), None);
        assert_eq!(gone.settled(Mode::Look, false), Some(Outcome::No));
        assert_eq!(Known::NOTHING.settled(Mode::Careful, false), None);
        assert_eq!(Known::MILD.settled(Mode::Ask, false), Some(Outcome::Run));
        assert_eq!(Known::MILD.settled(Mode::Look, false), None);
        assert_eq!(Known::new(Effect::Delete, Undo::Easy).settled(Mode::Ask, false), None);
        // Holding back updates is done with the program that installs them.
        let hold = Known { undo: None, ..Known::new(Effect::Install, Undo::Hard) }.over(j(Effect::Guard, Undo::Easy, Asked::Yes));
        assert_eq!((hold.effect, outcome(Mode::Ask, hold, false)), (Effect::Guard, Outcome::Ask));
        assert_eq!(gone.over(j(Effect::Look, Undo::Easy, Asked::Yes)), j(Effect::Delete, Undo::Never, Asked::Yes));
    }

    #[test]
    fn the_first_look_lets_nothing_through_that_would_ask() {
        let modes = |k: Known| [Mode::Look, Mode::Careful, Mode::Ask, Mode::Auto, Mode::Full].map(|m| k.runs_when_clear(m, false));
        assert_eq!(modes(Known::NOTHING), [false, false, true, true, true]);
        assert_eq!(modes(Known::new(Effect::Delete, Undo::Easy)), [false, false, true, true, true]);
        assert_eq!(modes(Known::new(Effect::Send, Undo::Never)), [false, false, false, false, true]);
        assert_eq!(modes(Known::new(Effect::Pay, Undo::Hard)), [false; 5]);
        assert_eq!(modes(Known { critical: Some(true), ..Known::new(Effect::Delete, Undo::Easy) }), [false; 5]);
        assert!(!Known::NOTHING.runs_when_clear(Mode::Full, true));
    }
}
