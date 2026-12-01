//! The step list, built from `data/flow.toml` for the chosen goal and screens. No screen is named here except by the
//! conditions the data file asks for.

use crate::data::StepDef;

/// One place in the flow: a step, and the screen it is for when the step repeats per screen.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pos {
    pub step: String,
    pub display: Option<usize>,
}

impl Pos {
    pub fn new(step: &str, display: Option<usize>) -> Pos {
        Pos {
            step: step.to_string(),
            display,
        }
    }
}

/// What the flow needs to know about the session to decide which steps apply.
pub trait FlowContext {
    /// The chosen goal: "accurate", "match" or "best". None until chosen.
    fn goal(&self) -> Option<&str>;
    /// Screens to calibrate, in order (the reference screen, once known, is not among them).
    fn work_displays(&self) -> Vec<usize>;
    /// Every connected screen that was ticked, the reference included.
    fn all_displays(&self) -> Vec<usize>;
    /// A named condition about one screen.
    fn condition(&self, name: &str, display: usize) -> bool;
    /// Batch mode: every screen in one go, the person only moving the colorimeter.
    fn batch(&self) -> bool {
        false
    }
}

pub struct Flow {
    steps: Vec<StepDef>,
}

impl Flow {
    pub fn new(steps: Vec<StepDef>) -> Flow {
        Flow { steps }
    }

    pub fn steps(&self) -> &[StepDef] {
        &self.steps
    }

    /// Every position on the path chosen so far, in order.
    pub fn list(&self, cx: &dyn FlowContext) -> Vec<Pos> {
        let mut out = Vec::new();
        let steps: Vec<&StepDef> = self
            .steps
            .iter()
            .filter(|s| {
                (s.goals.is_empty() || cx.goal().is_some_and(|g| s.goals.iter().any(|x| x == g)))
                    && !cx
                        .goal()
                        .is_some_and(|g| s.skip_goals.iter().any(|x| x == g))
            })
            .collect();
        let mut i = 0;
        while i < steps.len() {
            let s = steps[i];
            if !s.per_display {
                out.push(Pos::new(&s.id, None));
                i += 1;
                continue;
            }
            // A run of per-screen steps repeats as a whole for each screen: all of screen 1, then all of screen 2.
            let mut j = i;
            while j < steps.len() && steps[j].per_display && steps[j].all_screens == s.all_screens {
                j += 1;
            }
            let screens = if s.all_screens {
                cx.all_displays()
            } else {
                cx.work_displays()
            };
            let run = &steps[i..j];
            // Batch mode: what needs no colorimeter is done for every screen first, then the colorimeter goes from
            // screen to screen and each screen's measuring steps follow one another.
            let batch = cx.batch() && !s.all_screens;
            let shown = |st: &StepDef, d: usize| {
                st.when.as_deref().is_none_or(|w| cx.condition(w, d))
                    && !(batch && st.skip_in_batch)
            };
            if batch {
                for prepare in [true, false] {
                    for &d in &screens {
                        for st in run.iter().filter(|st| st.prepare == prepare) {
                            if shown(st, d) {
                                out.push(Pos::new(&st.id, Some(d)));
                            }
                        }
                    }
                }
            } else {
                for &d in &screens {
                    for st in run {
                        if shown(st, d) {
                            out.push(Pos::new(&st.id, Some(d)));
                        }
                    }
                }
            }
            i = j;
        }
        out
    }

    /// 1-based index of `pos` in the list. A position the list no longer holds (a condition changed) counts as the
    /// last step before it.
    pub fn index_of(&self, cx: &dyn FlowContext, pos: &Pos) -> (usize, usize) {
        let list = self.list(cx);
        let n = list.len();
        if let Some(i) = list.iter().position(|p| p == pos) {
            return (i + 1, n);
        }
        // Not on the list any more: count the steps of the same screen that come before it in the data file.
        let order = |p: &Pos| {
            self.steps
                .iter()
                .position(|d| d.id == p.step)
                .unwrap_or(usize::MAX)
        };
        let me = order(pos);
        let before = list
            .iter()
            .take_while(|p| p.display != pos.display || order(p) <= me)
            .count();
        (before.max(1), n)
    }

    pub fn next(&self, cx: &dyn FlowContext, pos: &Pos) -> Option<Pos> {
        self.neighbour(cx, pos, true)
    }

    pub fn prev(&self, cx: &dyn FlowContext, pos: &Pos) -> Option<Pos> {
        self.neighbour(cx, pos, false)
    }

    fn neighbour(&self, cx: &dyn FlowContext, pos: &Pos, forward: bool) -> Option<Pos> {
        let list = self.list(cx);
        let (i, _) = self.index_of(cx, pos);
        let exact = list.iter().any(|p| p == pos);
        let i = i - 1; // 0-based index of pos, or of the last step before it
        if forward {
            list.get(i + 1).cloned()
        } else if exact {
            i.checked_sub(1).and_then(|j| list.get(j).cloned())
        } else {
            list.get(i).cloned()
        }
    }
}
