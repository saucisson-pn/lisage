//! The in-place saturation kernel (M2-8, issue #20, specification
//! 7): the same additive closure as the round kernel, driven
//! locally.
//!
//! The round kernel re-runs the step over the whole corpus after
//! every merge; the in-place kernel saturates the corpus where the
//! events actually move it. The kernel walks the initial corpus
//! depth-first in post-order - a node fires only once its children are
//! saturated, the stateless precondition: the state of a local firing
//! is the node, the channel and the pool, nothing else. At each node
//! it fires the level-local round with the persistent per-level
//! runner (the level's computed table and memory survive the rounds),
//! merges the image into the node with the declared merge, and
//! re-saturates the children the merge rewrote - the loop closes when
//! the level-local round is sterile, and the fixpoint of the subtree
//! is memoized on `(node, h)`.
//!
//! The iteration count is the local firings, not the rounds: every
//! level-local execution of a persistent runner is one fire. The
//! kernel is bounded, and a same-level union that collapses to a
//! terminal ends the fire loop - the covered-unanimous case of the
//! reduction chain preserves the denotation, and a terminal has no
//! children left to re-saturate.
//!
//! The kernel ignores the schedule of [`crate::saturate`]: it derives
//! its own, one runner per level of the corpus, so the two kernels
//! accept the same parameters struct and the same step.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::error::CoreError;
use crate::interface::{Controller, Form, Level, NodeId, Pool};
use crate::observer::Observer;
use crate::saturate::{RestrictedToLevels, ResultSaturation, SaturationParameters};
use crate::step::{MemoryPolicy, StepTransduction, Transducer};
use crate::trace::{TraceEvent, emit_to};
use crate::transduction::{ANCHOR, MapAxis, merge};

/// The safety bound of the in-place kernel, in local firings.
pub const BOUND_FIRES: u32 = 1_000_000;

/// The in-place engine: the step, the merge constants, one persistent
/// runner per level, the subtree-fixpoint memo and the fire counter.
struct InPlace<'a, T, C>
where
    T: StepTransduction,
    C: Controller<Key = T::Key, Payload = T::Payload>,
{
    step: T,
    controller: &'a C,
    axis: &'a MapAxis<T::Key>,
    runners: BTreeMap<u32, Transducer<RestrictedToLevels<T>>>,
    fixpoints: HashMap<(NodeId, T::H), NodeId>,
    fires: u32,
    bound_fires: u32,
    observer: Option<Arc<dyn Observer>>,
}

impl<T, C> InPlace<'_, T, C>
where
    T: StepTransduction + Clone,
    C: Controller<Key = T::Key, Payload = T::Payload>,
{
    /// The persistent runner of one level: created on first fire, the
    /// step cloned once per level, never dropped before the end.
    fn runner(&mut self, level: u32) -> &mut Transducer<RestrictedToLevels<T>> {
        if !self.runners.contains_key(&level) {
            let wrapper = RestrictedToLevels::new(self.step.clone(), vec![Level(level)]);
            let runner = match &self.observer {
                Some(observer) => {
                    Transducer::with_observer(wrapper, MemoryPolicy::PerLevel, Arc::clone(observer))
                }
                None => Transducer::with_policy(wrapper, MemoryPolicy::PerLevel),
            };
            self.runners.insert(level, runner);
        }
        self.runners
            .get_mut(&level)
            .expect("the runner was just created")
    }
}

/// The in-place kernel (M2-8, issue #20): saturates the corpus
/// locally, depth-first, one persistent runner per level. The
/// `policy` and `number_levels` fields of the parameters are ignored:
/// the kernel schedules itself. The result iterations count the
/// local firings.
pub fn saturate_in_place<T, P, C>(
    params: &mut SaturationParameters<'_, T, P, C>,
) -> Result<ResultSaturation, CoreError>
where
    T: StepTransduction + Clone,
    P: Pool<Key = T::Key, Payload = T::Payload>,
    C: Controller<Key = T::Key, Payload = T::Payload>,
{
    let mut engine = InPlace {
        step: params.step.clone(),
        controller: params.controller,
        axis: params.axis,
        runners: BTreeMap::new(),
        fixpoints: HashMap::new(),
        fires: 0,
        bound_fires: BOUND_FIRES,
        observer: params.observer.clone(),
    };
    let h0 = engine.step.h0();
    let node = saturate_subtree(&mut engine, &mut *params.pool, params.initial, h0)?;
    Ok(ResultSaturation {
        node,
        iterations: engine.fires,
    })
}

/// Saturates one subtree: the children first, then the level-local
/// fire loop until sterile. A terminal is its own fixpoint.
fn saturate_subtree<T, P, C>(
    engine: &mut InPlace<'_, T, C>,
    pool: &mut P,
    node: NodeId,
    h: T::H,
) -> Result<NodeId, CoreError>
where
    T: StepTransduction + Clone,
    P: Pool<Key = T::Key, Payload = T::Payload>,
    C: Controller<Key = T::Key, Payload = T::Payload>,
{
    let form = pool
        .resolve(node)
        .expect("the pool resolves interned nodes");
    let Form::Node { level, arcs } = form else {
        return Ok(node);
    };
    if let Some(fixpoint) = engine.fixpoints.get(&(node, h.clone())) {
        return Ok(*fixpoint);
    }
    let mut saturated = BTreeMap::new();
    for (arc, target) in arcs {
        let h_child = engine.step.phi_disp(level, &h, &arc);
        let child = saturate_subtree(engine, pool, target, h_child)?;
        saturated.insert(arc, child);
    }
    let mut current = pool.intern(
        ANCHOR,
        Form::Node {
            level,
            arcs: saturated,
        },
    );
    loop {
        let after = fire_round(engine, pool, level, current, &h)?;
        if after == current {
            break;
        }
        current = after;
    }
    engine.fixpoints.insert((node, h), current);
    Ok(current)
}

/// Fires one level-local round: the persistent runner of the level
/// over the current node, the image chained by the declared merge,
/// the merged children re-saturated when the merge moved them.
fn fire_round<T, P, C>(
    engine: &mut InPlace<'_, T, C>,
    pool: &mut P,
    level: Level,
    current: NodeId,
    h: &T::H,
) -> Result<NodeId, CoreError>
where
    T: StepTransduction + Clone,
    P: Pool<Key = T::Key, Payload = T::Payload>,
    C: Controller<Key = T::Key, Payload = T::Payload>,
{
    engine.fires += 1;
    if engine.fires > engine.bound_fires {
        return Err(CoreError::NonTermination {
            bound: engine.bound_fires,
        });
    }
    let runner = engine.runner(level.0);
    let (image, _) = runner.run_same_pool_from(pool, current, h.clone());
    let after = merge(pool, engine.controller, engine.axis, current, image);
    if let Some(observer) = &engine.observer {
        emit_to(
            observer.as_ref(),
            TraceEvent::LocalFire {
                number: engine.fires,
                level: level.0,
                before: current,
                image,
                merged: after,
                span: None,
            },
        );
    }
    if after == current {
        return Ok(current);
    }
    let form = pool
        .resolve(after)
        .expect("the pool resolves interned nodes");
    let Form::Node { level, arcs } = form else {
        // A same-level union can collapse to a terminal - the
        // covered-unanimous case of the reduction chain. The
        // denotation is preserved and a terminal has nothing left to
        // re-saturate.
        return Ok(after);
    };
    let mut resaturated = BTreeMap::new();
    for (arc, target) in arcs {
        let h_child = engine.step.phi_disp(level, h, &arc);
        let child = saturate_subtree(engine, pool, target, h_child)?;
        resaturated.insert(arc, child);
    }
    Ok(pool.intern(
        ANCHOR,
        Form::Node {
            level,
            arcs: resaturated,
        },
    ))
}

#[cfg(test)]
mod tests {
    use crate::saturate::{PolicySaturation, saturate};
    use crate::step::test_universe::{
        IncKeys, IncReading, IncStep, inc_axis, inc_initial, inc_pool,
    };
    use crate::transduction::count;

    use super::*;

    #[test]
    fn the_in_place_kernel_interns_the_rounds_fixpoint() {
        let axis = inc_axis();
        let mut pool = inc_pool();
        let initial = inc_initial(&mut pool);
        let step = IncStep::new();
        let controller = IncReading { keys: IncKeys };
        let policy = PolicySaturation::Static(vec![Level(1)]);
        let mut params = SaturationParameters {
            step: &step,
            policy: &policy,
            pool: &mut pool,
            controller: &controller,
            axis: &axis,
            initial,
            number_levels: 2,
            observer: None,
        };
        let node_rounds = saturate(&mut params)
            .expect("the round kernel saturates")
            .node;
        let mut params = SaturationParameters {
            step: &step,
            policy: &policy,
            pool: &mut pool,
            controller: &controller,
            axis: &axis,
            initial,
            number_levels: 2,
            observer: None,
        };
        let result = saturate_in_place(&mut params).expect("the in-place kernel saturates");
        assert_eq!(
            result.node, node_rounds,
            "the two kernels intern the same fixpoint in the same pool"
        );
        assert_eq!(count(&pool, &controller, &axis, result.node), 2);
        assert!(result.iterations >= 1, "the kernel fired at least once");
    }

    #[test]
    fn the_fire_bound_is_exclusive_and_enforced_at_bound_plus_one() {
        let axis = inc_axis();
        let mut pool = inc_pool();
        let initial = inc_initial(&mut pool);
        let step = IncStep::new();
        let controller = IncReading { keys: IncKeys };
        let mut engine = InPlace {
            step: step.clone(),
            controller: &controller,
            axis: &axis,
            runners: BTreeMap::new(),
            fixpoints: HashMap::new(),
            fires: 0,
            bound_fires: 3,
            observer: None,
        };
        // Landing exactly on the bound is allowed: the check is `>`.
        engine.fires = engine.bound_fires - 1;
        fire_round(&mut engine, &mut pool, Level(1), initial, &step.h0())
            .expect("a fire landing exactly on the bound is allowed");
        assert_eq!(engine.fires, engine.bound_fires);
        // One fire past the bound is the typed non-termination error.
        let error = fire_round(&mut engine, &mut pool, Level(1), initial, &step.h0())
            .expect_err("one fire past the bound refuses");
        assert!(
            matches!(error, CoreError::NonTermination { bound: 3 }),
            "the typed error carries the bound: {error}"
        );
    }

    #[test]
    fn a_terminal_root_fires_nothing() {
        let axis = inc_axis();
        let mut pool = inc_pool();
        let bottom = pool.intern(ANCHOR, Form::Terminal(false));
        let step = IncStep::new();
        let controller = IncReading { keys: IncKeys };
        let policy = PolicySaturation::Static(vec![Level(1)]);
        let mut params = SaturationParameters {
            step: &step,
            policy: &policy,
            pool: &mut pool,
            controller: &controller,
            axis: &axis,
            initial: bottom,
            number_levels: 2,
            observer: None,
        };
        let result = saturate_in_place(&mut params).expect("a terminal saturates");
        assert_eq!(result.node, bottom, "a terminal is its own fixpoint");
        assert_eq!(result.iterations, 0, "a terminal root fires no round");
    }
}
