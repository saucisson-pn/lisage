//! The saturation kernel by rounds (M2-8, issue #20, specification
//! 7): the additive schema closure of a step transduction over a
//! corpus held in the pool.
//!
//! One round runs the step over the current corpus, images every
//! node, and chains the image into the corpus with the declared merge
//! of M2-7 (issue #19) - the additive API: `next = current + image`.
//! A sterile round (the merge returns the current node itself) is the
//! fixpoint, and the saturation returns it with the number of rounds
//! executed, the sterile one included.
//!
//! The policy selects the levels the step may fire on. Static takes
//! the declared schedule; AutoDetected starts from every level and,
//! after each round, keeps only the levels the image actually moved -
//! the schedule narrows to the fertile levels by observation, and an
//! empty schedule ends the kernel on the current merge (the levels
//! went sterile together, the corpus is closed).
//!
//! The level restriction is a wrapper ([`RestrictedToLevels`]) around
//! the step, not a branch in the kernel: the wrapper forwards the
//! fire to its inner step when the level is scheduled, and rebuilds
//! the identity image of the node otherwise - the same diagram, the
//! arcs pointing at the transduced children. The wrapper marks every
//! level whose image differs from its input, which is exactly what
//! AutoDetected reads, and its fingerprint differs from the inner
//! one, so the two never share a computed table.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::error::CoreError;
use crate::interface::{Controller, CycleGroup, Form, Level, NodeId, Pool};
use crate::observer::Observer;
use crate::step::{EffectMemory, MemoryPolicy, PhiOutContext, StepTransduction, Transducer};
use crate::transduction::{ANCHOR, MapAxis, merge};

/// The safety bound of the round kernel: statement T2 bounds the
/// closure of a bounded schema, so the kernel terminates; the bound
/// only catches a regression (a step that keeps minting sterile
/// rounds would spin forever).
pub const BOUND_ITERATIONS: u32 = 1_000;

/// The fingerprint salt of the restriction wrapper.
const SEL_WRAPPER: u64 = 0x5A7A_0000_0000_0000;

/// The level schedule of the saturation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PolicySaturation {
    /// The declared schedule: the step fires on these levels only.
    Static(Vec<Level>),
    /// The observed schedule: start from every level, keep the
    /// levels whose image moved after each round.
    AutoDetected,
}

/// The parameters of the saturation kernels: the step, the policy,
/// the pool to read and write through, the controller and axis the
/// declared merge needs, the initial corpus, and the number of levels
/// the AutoDetected policy starts from.
pub struct SaturationParameters<'a, T, P, C>
where
    T: StepTransduction,
    P: Pool<Key = T::Key, Payload = T::Payload>,
    C: Controller<Key = T::Key, Payload = T::Payload>,
{
    /// The step transduction fired at every scheduled level.
    pub step: &'a T,
    /// The level schedule.
    pub policy: &'a PolicySaturation,
    /// The pool holding the corpus.
    pub pool: &'a mut P,
    /// The controller of the declared merge.
    pub controller: &'a C,
    /// The map axis of the corpus encoding.
    pub axis: &'a MapAxis<T::Key>,
    /// The initial corpus.
    pub initial: NodeId,
    /// The number of levels AutoDetected starts from.
    pub number_levels: u32,
    /// The trace observer of the kernels, `None` to keep the trace
    /// off (feature behind a flag, default off).
    pub observer: Option<Arc<dyn Observer>>,
}

/// The result of a saturation: the fixpoint node and the iteration
/// count of the kernel - the rounds executed for the round kernel,
/// the local firings for the in-place one (issue #20).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResultSaturation {
    /// The saturated corpus.
    pub node: NodeId,
    /// The kernel iterations: rounds for [`saturate`], local firings
    /// for [`crate::inplace::saturate_in_place`].
    pub iterations: u32,
}

/// The level-restriction wrapper: forwards the fire to the inner step
/// on a scheduled level, rebuilds the identity image otherwise, and
/// records every level whose image moved. The wrapper clones with its
/// inner step, so the kernels mint a fresh one per round.
pub struct RestrictedToLevels<T: StepTransduction> {
    inner: T,
    active: Vec<Level>,
    modified: BTreeSet<Level>,
}

impl<T: StepTransduction> RestrictedToLevels<T> {
    /// Wraps the step over the schedule.
    pub fn new(inner: T, active: Vec<Level>) -> Self {
        RestrictedToLevels {
            inner,
            active,
            modified: BTreeSet::new(),
        }
    }

    /// The levels whose image differed from their input so far.
    pub fn modified_levels(&self) -> BTreeSet<Level> {
        self.modified.clone()
    }
}

impl<T: StepTransduction> StepTransduction for RestrictedToLevels<T> {
    type Key = T::Key;
    type Payload = T::Payload;
    type H = T::H;
    type S = T::S;
    type M = T::M;

    fn fingerprint(&self) -> u64 {
        self.inner.fingerprint() ^ SEL_WRAPPER
    }

    fn h0(&self) -> T::H {
        self.inner.h0()
    }

    fn phi_disp(&self, level: Level, h: &T::H, key: &T::Key) -> T::H {
        self.inner.phi_disp(level, h, key)
    }

    fn phi_aggr(
        &self,
        level: Level,
        h: &T::H,
        arcs: &BTreeMap<T::Key, (Option<Level>, T::S)>,
    ) -> T::S {
        self.inner.phi_aggr(level, h, arcs)
    }

    fn psi<P: Pool<Key = T::Key, Payload = T::Payload>>(
        &self,
        pool: &mut P,
        payload: &T::Payload,
        h: &T::H,
    ) -> (NodeId, T::S) {
        self.inner.psi(pool, payload, h)
    }

    fn phi_out<P: Pool<Key = T::Key, Payload = T::Payload>>(
        &mut self,
        pool: &mut P,
        ctx: PhiOutContext<'_, Self>,
    ) -> (NodeId, EffectMemory<T::M>) {
        if self.active.contains(&ctx.level) {
            let input = ctx.input;
            let level = ctx.level;
            let inner_ctx = PhiOutContext {
                level: ctx.level,
                h: ctx.h,
                arcs: ctx.arcs,
                memory: ctx.memory.reborrow(),
                input: ctx.input,
            };
            let (node, effect) = self.inner.phi_out(pool, inner_ctx);
            if node != input {
                self.modified.insert(level);
            }
            (node, effect)
        } else {
            let arcs = ctx
                .arcs
                .into_iter()
                .map(|(key, (node, _))| (key, node))
                .collect();
            let node = pool.intern(
                ANCHOR,
                Form::Node {
                    level: ctx.level,
                    arcs,
                },
            );
            (node, EffectMemory::new())
        }
    }
}

/// The group-translation wrapper (ADR-0114, step 5): translates the
/// event keys through the designated group before the inner step
/// fires - the arc keys of the phi-out context and the dispersed keys
/// of phi-disp read through `group.apply(argument, key)`. The wrapper
/// also carries the counters of the degraded rematerialization in the
/// image operations: `fires` counts the phi-out firings, `degraded`
/// counts the firings whose image is the input node itself (the image
/// was rematerialized instead of moving). The wrapper is a step like
/// [`RestrictedToLevels`], not a branch in the kernels: `saturate` and
/// `saturate_in_place` compose it like any step.
#[derive(Clone)]
pub struct GroupTranslated<T: StepTransduction, G: CycleGroup<Key = T::Key>>
where
    G::Argument: Clone + Send + Sync,
{
    inner: T,
    group: G,
    argument: G::Argument,
    fires: u64,
    degraded: u64,
}

/// The fingerprint salt of the group-translation wrapper.
const SEL_GROUP_TRANSLATION: u64 = 0x6A72_0000_0000_0000;

impl<T: StepTransduction, G: CycleGroup<Key = T::Key>> GroupTranslated<T, G>
where
    G::Argument: Clone + Send + Sync,
{
    /// Wraps the step with the designated group and the translation
    /// argument applied to every event key.
    pub fn new(inner: T, group: G, argument: G::Argument) -> Self {
        GroupTranslated {
            inner,
            group,
            argument,
            fires: 0,
            degraded: 0,
        }
    }

    /// The phi-out firings so far.
    pub fn fires(&self) -> u64 {
        self.fires
    }

    /// The degraded rematerializations so far: firings whose image is
    /// the input node.
    pub fn degraded(&self) -> u64 {
        self.degraded
    }

    /// The translated key of an event key.
    fn translate(&self, key: &T::Key) -> T::Key {
        self.group.apply(&self.argument, key)
    }
}

impl<T: StepTransduction, G: CycleGroup<Key = T::Key>> StepTransduction for GroupTranslated<T, G>
where
    G::Argument: Clone + Send + Sync,
{
    type Key = T::Key;
    type Payload = T::Payload;
    type H = T::H;
    type S = T::S;
    type M = T::M;

    fn fingerprint(&self) -> u64 {
        self.inner.fingerprint() ^ SEL_GROUP_TRANSLATION
    }

    fn h0(&self) -> T::H {
        self.inner.h0()
    }

    fn phi_disp(&self, level: Level, h: &T::H, key: &T::Key) -> T::H {
        self.inner.phi_disp(level, h, &self.translate(key))
    }

    fn phi_aggr(
        &self,
        level: Level,
        h: &T::H,
        arcs: &BTreeMap<T::Key, (Option<Level>, T::S)>,
    ) -> T::S {
        self.inner.phi_aggr(level, h, arcs)
    }

    fn psi<P: Pool<Key = T::Key, Payload = T::Payload>>(
        &self,
        pool: &mut P,
        payload: &T::Payload,
        h: &T::H,
    ) -> (NodeId, T::S) {
        self.inner.psi(pool, payload, h)
    }

    fn phi_out<P: Pool<Key = T::Key, Payload = T::Payload>>(
        &mut self,
        pool: &mut P,
        ctx: PhiOutContext<'_, Self>,
    ) -> (NodeId, EffectMemory<T::M>) {
        self.fires += 1;
        let translated: BTreeMap<T::Key, (NodeId, T::S)> = ctx
            .arcs
            .into_iter()
            .map(|(key, value)| (self.translate(&key), value))
            .collect();
        let inner_ctx = PhiOutContext {
            level: ctx.level,
            h: ctx.h,
            arcs: translated,
            memory: ctx.memory.reborrow(),
            input: ctx.input,
        };
        let (node, effect) = self.inner.phi_out(pool, inner_ctx);
        if node == ctx.input {
            self.degraded += 1;
        }
        (node, effect)
    }
}

/// The round kernel (M2-8, issue #20): saturates the corpus by
/// image-then-merge rounds until a sterile round returns the current
/// node, or an empty AutoDetected schedule ends on the current merge.
pub fn saturate<T, P, C>(
    params: &mut SaturationParameters<'_, T, P, C>,
) -> Result<ResultSaturation, CoreError>
where
    T: StepTransduction + Clone,
    P: Pool<Key = T::Key, Payload = T::Payload>,
    C: Controller<Key = T::Key, Payload = T::Payload>,
{
    let mut active: Vec<Level> = match params.policy {
        PolicySaturation::Static(levels) => levels.clone(),
        PolicySaturation::AutoDetected => (0..params.number_levels).map(Level).collect(),
    };
    let mut current = params.initial;
    let mut iterations = 0u32;
    loop {
        iterations += 1;
        if iterations > BOUND_ITERATIONS {
            return Err(CoreError::NonTermination {
                bound: BOUND_ITERATIONS,
            });
        }
        let wrapper = RestrictedToLevels::new(params.step.clone(), active.clone());
        let mut runner = match &params.observer {
            Some(observer) => {
                Transducer::with_observer(wrapper, MemoryPolicy::PerLevel, Arc::clone(observer))
            }
            None => Transducer::with_policy(wrapper, MemoryPolicy::PerLevel),
        };
        let (image, _) = runner.run_same_pool(&mut *params.pool, current);
        let next = merge(
            &mut *params.pool,
            params.controller,
            params.axis,
            current,
            image,
        );
        if next == current {
            return Ok(ResultSaturation {
                node: current,
                iterations,
            });
        }
        if matches!(params.policy, PolicySaturation::AutoDetected) {
            let modified = runner.step().modified_levels();
            active.retain(|level| modified.contains(level));
            if active.is_empty() {
                return Ok(ResultSaturation {
                    node: next,
                    iterations,
                });
            }
        }
        current = next;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use crate::observer::CoreEvent;
    use crate::step::test_universe::{IncStep, inc_axis, inc_initial, inc_pool};
    use crate::trace::TraceEvent;
    use crate::transduction::MapKeyAxis;
    use crate::transduction::count;

    use super::*;

    /// Keys of the wide increment universe: cardinality a thousand at
    /// the value level.
    #[derive(Clone)]
    struct WideKeys;

    impl crate::interface::KeyAlgebra for WideKeys {
        type Key = u16;

        fn normal_form(&self, key: &u16) -> u16 {
            *key
        }

        fn cardinality(&self, _level: Level) -> u64 {
            1000
        }

        fn default(&self, _level: Level) -> u16 {
            0
        }
    }

    /// Reading controller of the wide universe.
    #[derive(Clone)]
    struct WideReading {
        keys: WideKeys,
    }

    impl crate::interface::Controller for WideReading {
        type Key = u16;
        type Payload = bool;
        type Argument = ();
        type Keys = WideKeys;

        fn fingerprint(&self) -> crate::interface::Fingerprint {
            crate::interface::Fingerprint::compose(true, true, false, None, 0, None)
        }

        fn keys(&self) -> &WideKeys {
            &self.keys
        }

        fn default_payload(&self) -> bool {
            false
        }
    }

    /// The wide increment universe: a thousand values, so the
    /// increment closure takes exactly BOUND_ITERATIONS rounds.
    fn wide_axis() -> MapAxis<u16> {
        MapAxis::new(vec![MapKeyAxis {
            presence: Level(0),
            present: 1,
            absent: 0,
            value: Level(1),
            values: (0..1000u16).collect(),
        }])
    }

    /// The increment step over the wide universe, clamped at its top.
    #[derive(Clone)]
    struct WideIncStep {
        axis: MapAxis<u16>,
        controller: WideReading,
    }

    impl StepTransduction for WideIncStep {
        type Key = u16;
        type Payload = bool;
        type H = ();
        type S = ();
        type M = ();

        fn fingerprint(&self) -> u64 {
            0xA11D_0000_0000_0001
        }

        fn h0(&self) {}

        fn phi_disp(&self, _level: Level, _h: &(), _key: &u16) {}

        fn phi_aggr(&self, _level: Level, _h: &(), _arcs: &BTreeMap<u16, (Option<Level>, ())>) {}

        fn psi<P: Pool<Key = u16, Payload = bool>>(
            &self,
            pool: &mut P,
            payload: &bool,
            _h: &(),
        ) -> (NodeId, ()) {
            (pool.intern(ANCHOR, Form::Terminal(*payload)), ())
        }

        fn phi_out<P: Pool<Key = u16, Payload = bool>>(
            &mut self,
            pool: &mut P,
            ctx: PhiOutContext<'_, Self>,
        ) -> (NodeId, EffectMemory<()>) {
            let mut outputs: BTreeMap<u16, NodeId> = ctx
                .arcs
                .iter()
                .map(|(key, (node, _))| (*key, *node))
                .collect();
            if ctx.level == self.axis.entry(0).value {
                let form = pool
                    .resolve(ctx.input)
                    .expect("the pool resolves interned nodes");
                if let Form::Node { arcs, .. } = form {
                    for (value, child) in arcs {
                        if value < 999 {
                            match outputs.get(&(value + 1)).copied() {
                                Some(previous) => {
                                    let joined =
                                        merge(pool, &self.controller, &self.axis, previous, child);
                                    outputs.insert(value + 1, joined);
                                }
                                None => {
                                    outputs.insert(value + 1, child);
                                }
                            }
                        }
                    }
                }
            }
            let node = pool.intern(
                ANCHOR,
                Form::Node {
                    level: ctx.level,
                    arcs: outputs.into(),
                },
            );
            (node, EffectMemory::new())
        }
    }

    #[test]
    fn a_closure_of_exactly_the_bound_terminates() {
        let axis = wide_axis();
        let mut pool = crate::arena::Arena::new(
            crate::interface::ControllerId(0),
            WideReading { keys: WideKeys },
            Box::new(crate::observer::NoOperationObserver),
        );
        let top = pool.intern(ANCHOR, Form::Terminal(true));
        let value = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(1),
                arcs: [(0u16, top)].into_iter().collect(),
            },
        );
        let initial = pool.intern(
            ANCHOR,
            Form::Node {
                level: Level(0),
                arcs: [(1u16, value)].into_iter().collect(),
            },
        );
        let step = WideIncStep {
            axis: axis.clone(),
            controller: WideReading { keys: WideKeys },
        };
        let controller = WideReading { keys: WideKeys };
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
        let result = saturate(&mut params).expect("the bound-exact closure terminates");
        assert_eq!(
            result.iterations, BOUND_ITERATIONS,
            "the closure of {{0}} over a thousand values takes exactly the bound rounds"
        );
    }

    #[test]
    fn the_wrapper_salts_the_fingerprint() {
        let inner = IncStep::new();
        let wrapper = RestrictedToLevels::new(inner.clone(), vec![Level(1)]);
        assert_eq!(
            wrapper.fingerprint(),
            inner.fingerprint() ^ SEL_WRAPPER,
            "the wrapper mixes its salt into the inner fingerprint"
        );
        assert_ne!(
            wrapper.fingerprint(),
            inner.fingerprint(),
            "the wrapper never shares a memo table with the bare step"
        );
    }

    #[test]
    fn the_modified_levels_track_the_fired_levels() {
        let mut pool = inc_pool();
        let initial = inc_initial(&mut pool);
        let wrapper = RestrictedToLevels::new(IncStep::new(), vec![Level(1)]);
        let mut runner = Transducer::with_policy(wrapper, MemoryPolicy::PerLevel);
        let _ = runner.run_same_pool(&mut pool, initial);
        let modified = runner.step().modified_levels();
        assert!(
            modified.contains(&Level(1)),
            "the active value level fired and its image differs"
        );
        assert!(
            !modified.contains(&Level(0)),
            "the inactive presence level is rebuilt unchanged"
        );
    }

    #[test]
    fn the_static_policy_reaches_the_increment_closure() {
        let axis = inc_axis();
        let mut pool = inc_pool();
        let initial = inc_initial(&mut pool);
        let step = IncStep::new();
        let controller = crate::step::test_universe::IncReading {
            keys: crate::step::test_universe::IncKeys,
        };
        let policy = PolicySaturation::Static(vec![Level(1)]);
        let mut params = SaturationParameters {
            observer: None,
            step: &step,
            policy: &policy,
            pool: &mut pool,
            controller: &controller,
            axis: &axis,
            initial,
            number_levels: 2,
        };
        let result = saturate(&mut params).expect("the increment closure saturates");
        assert_eq!(
            count(&pool, &controller, &axis, result.node),
            2,
            "the closure of {{0}} under the increment is {{0, 1}}"
        );
        let form = pool
            .resolve(result.node)
            .expect("the pool resolves interned nodes");
        let Form::Node { level, arcs } = form else {
            panic!("the presence guard keeps the root a node");
        };
        assert_eq!(level, Level(0), "the root stays at the presence level");
        assert!(
            arcs.contains_key(&1),
            "the present edge survived the closure"
        );
        let child = pool
            .resolve(arcs[&1])
            .expect("the pool resolves interned nodes");
        assert!(
            matches!(child, Form::Terminal(true)),
            "the value node covered-unanimous collapsed to the terminal"
        );
    }

    #[test]
    fn the_auto_detected_policy_matches_static() {
        let axis = inc_axis();
        let mut pool = inc_pool();
        let initial = inc_initial(&mut pool);
        let step = IncStep::new();
        let controller = crate::step::test_universe::IncReading {
            keys: crate::step::test_universe::IncKeys,
        };
        let static_policy = PolicySaturation::Static(vec![Level(1)]);
        let mut params = SaturationParameters {
            observer: None,
            step: &step,
            policy: &static_policy,
            pool: &mut pool,
            controller: &controller,
            axis: &axis,
            initial,
            number_levels: 2,
        };
        let node_static = saturate(&mut params)
            .expect("the static schedule saturates")
            .node;
        let auto_policy = PolicySaturation::AutoDetected;
        let mut params = SaturationParameters {
            observer: None,
            step: &step,
            policy: &auto_policy,
            pool: &mut pool,
            controller: &controller,
            axis: &axis,
            initial,
            number_levels: 2,
        };
        let result_auto = saturate(&mut params).expect("the detected schedule saturates");
        assert_eq!(
            result_auto.node, node_static,
            "the observed schedule narrows to the same fixpoint"
        );
        assert!(
            result_auto.iterations >= 1,
            "the kernel ran at least one round"
        );
    }

    #[test]
    fn a_terminal_initial_is_its_own_fixpoint() {
        let axis = inc_axis();
        let mut pool = inc_pool();
        let top = pool.intern(ANCHOR, Form::Terminal(true));
        let bottom = pool.intern(ANCHOR, Form::Terminal(false));
        let step = IncStep::new();
        let controller = crate::step::test_universe::IncReading {
            keys: crate::step::test_universe::IncKeys,
        };
        for initial in [top, bottom] {
            let policy = PolicySaturation::Static(vec![Level(1)]);
            let mut params = SaturationParameters {
                observer: None,
                step: &step,
                policy: &policy,
                pool: &mut pool,
                controller: &controller,
                axis: &axis,
                initial,
                number_levels: 2,
            };
            let result = saturate(&mut params).expect("a terminal saturates");
            assert_eq!(result.node, initial, "a terminal reads through unchanged");
            assert_eq!(result.iterations, 1, "the first round is sterile");
        }
    }

    struct ChannelCounter {
        counts: Mutex<(u32, u32, u32)>,
    }

    impl Observer for ChannelCounter {
        fn on_event(&self, _event: &CoreEvent) {}

        fn on_trace(&self, event: &TraceEvent) {
            let mut counts = self.counts.lock().expect("counter lock poisoned");
            match event {
                TraceEvent::Synthesized { .. } => counts.0 += 1,
                TraceEvent::VisitExit { .. } => counts.1 += 1,
                TraceEvent::MemoryState { .. } => counts.2 += 1,
                _ => {}
            }
        }
    }

    #[test]
    fn the_observed_rounds_keep_the_s_channel_and_the_result() {
        let axis = inc_axis();
        let mut pool = inc_pool();
        let initial = inc_initial(&mut pool);
        let step = IncStep::new();
        let controller = crate::step::test_universe::IncReading {
            keys: crate::step::test_universe::IncKeys,
        };
        let policy = PolicySaturation::Static(vec![Level(1)]);
        let mut plain = SaturationParameters {
            observer: None,
            step: &step,
            policy: &policy,
            pool: &mut pool,
            controller: &controller,
            axis: &axis,
            initial,
            number_levels: 2,
        };
        let node_plain = saturate(&mut plain)
            .expect("the unobserved saturation terminates")
            .node;
        let counter = Arc::new(ChannelCounter {
            counts: Mutex::new((0, 0, 0)),
        });
        let observer: Arc<dyn Observer> = Arc::clone(&counter) as Arc<dyn Observer>;
        let mut params = SaturationParameters {
            observer: Some(observer),
            step: &step,
            policy: &policy,
            pool: &mut pool,
            controller: &controller,
            axis: &axis,
            initial,
            number_levels: 2,
        };
        let result = saturate(&mut params).expect("the observed saturation terminates");
        assert_eq!(
            result.node, node_plain,
            "the observer never changes the fixpoint"
        );
        let (synthesized, visit_exits, memory_states) =
            *counter.counts.lock().expect("counter lock poisoned");
        assert_eq!(
            synthesized, visit_exits,
            "the S channel matches the completed visits"
        );
        assert!(synthesized > 0, "the rounds synthesized on the way");
        assert_eq!(
            memory_states, result.iterations,
            "one memory state per round"
        );
    }
    /// The two-element group of the increment universe (Z_2, the key
    /// complement) for the translation wrapper.
    #[derive(Clone)]
    struct FlipGroup;

    impl crate::interface::CycleGroup for FlipGroup {
        type Key = u8;
        type Argument = bool;

        fn identity(&self) -> u64 {
            0xF119_0000_0000_0001
        }

        fn apply(&self, argument: &bool, key: &u8) -> u8 {
            if *argument { 1 - *key } else { *key }
        }

        fn compose(&self, left: &bool, right: &bool) -> bool {
            *left ^ *right
        }

        fn neutral(&self) -> bool {
            false
        }

        fn is_neutral(&self, argument: &bool) -> bool {
            !*argument
        }

        fn invert(&self, argument: &bool) -> Option<bool> {
            Some(*argument)
        }

        fn section_arcs(
            &self,
            argument: &bool,
            arcs: &BTreeMap<u8, NodeId>,
        ) -> BTreeMap<u8, NodeId> {
            arcs.iter()
                .map(|(key, target)| (self.apply(argument, key), *target))
                .collect()
        }

        fn rebase(&self, arcs: &BTreeMap<u8, NodeId>) -> (bool, BTreeMap<u8, NodeId>) {
            let flipped = self.section_arcs(&true, arcs);
            if crate::reduction::lexicographically_before(&flipped, arcs) {
                (true, flipped)
            } else {
                (false, arcs.clone())
            }
        }
    }

    #[test]
    fn the_group_translation_with_the_neutral_argument_keeps_the_fixpoint() {
        let mut pool = inc_pool();
        let initial = inc_initial(&mut pool);
        let plain = IncStep::new();
        let controller = crate::step::test_universe::IncReading {
            keys: crate::step::test_universe::IncKeys,
        };
        let policy = PolicySaturation::Static(vec![Level(1)]);
        let axis = inc_axis();
        let mut plain_params = SaturationParameters {
            step: &plain,
            policy: &policy,
            pool: &mut pool,
            controller: &controller,
            axis: &axis,
            initial,
            number_levels: 2,
            observer: None,
        };
        let expected = saturate(&mut plain_params).expect("the plain step terminates");

        let mut pool2 = inc_pool();
        let initial2 = inc_initial(&mut pool2);
        let wrapped = GroupTranslated::new(IncStep::new(), FlipGroup, false);
        assert_eq!(
            wrapped.fingerprint(),
            plain.fingerprint() ^ SEL_GROUP_TRANSLATION,
            "the wrapper mixes its salt into the inner fingerprint"
        );
        let policy2 = PolicySaturation::Static(vec![Level(1)]);
        let mut wrapped_params = SaturationParameters {
            step: &wrapped,
            policy: &policy2,
            pool: &mut pool2,
            controller: &controller,
            axis: &axis,
            initial: initial2,
            number_levels: 2,
            observer: None,
        };
        let got = saturate(&mut wrapped_params).expect("the wrapped step terminates");
        assert_eq!(
            got.node, expected.node,
            "the neutral translation leaves the fixpoint unchanged"
        );
    }

    #[test]
    fn the_group_translation_counts_the_firings_and_the_degraded_ones() {
        let mut pool = inc_pool();
        let initial = inc_initial(&mut pool);
        let wrapper = GroupTranslated::new(IncStep::new(), FlipGroup, true);
        let mut runner = Transducer::with_policy(wrapper, MemoryPolicy::PerLevel);
        let _ = runner.run_same_pool(&mut pool, initial);
        let step = runner.step();
        assert!(step.fires() > 0, "the wrapper fired");
        assert!(
            step.degraded() <= step.fires(),
            "the degraded rematerializations are a subset of the firings"
        );
    }
}
