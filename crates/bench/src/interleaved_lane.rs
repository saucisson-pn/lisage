//! The interleaved attributed lane (task D of the cyclic-lane track):
//! the interleaved counterpart of the cell-encoding residual automaton
//! in cycle.rs - same ring, one variable per pc and one per fork,
//! word pc₀ f₀ pc₁ f₁ … pc_{n−1} f_{n−1}. Lane-local: the blind pool is
//! untouched (C6), the pattern of hsdd_lane.rs / cycle.rs.
//!
//! Model C_philo, ring of n: pc_i ∈ {e,h,t} (eat, hungry, think),
//! fork f_i ∈ {f,m,p} between i−1 and i. Events: t→h always; h→e
//! atomically iff f_i = f and f_{i+1} = f, then f_i := m, f_{i+1} := p;
//! e→t clears both. Seam invariant: f₀ = p ⟺ pc_{n−1} = e. Value orders
//! e<h<t, f<m<p (bases e and f).
//!
//! The machine reads the interleaved word with a channel (line bit set
//! by the couture at cell 0 and checked by the verdict at d=0, the
//! rolling window bit, the counter d = n−1−i — n lives on the entry
//! edge, in no node). Missing arcs are data (⊥), never defaults.

use std::collections::{BTreeSet, HashMap};

/// pc values, in value order e<h<t.
pub const PC_VALUES: [u8; 3] = [0, 1, 2]; // e=0, h=1, t=2
/// fork values, in value order f<m<p.
pub const FORK_VALUES: [u8; 3] = [0, 1, 2]; // f=0, m=1, p=2

/// pc value: eat.
pub const E: u8 = 0;
/// pc value: hungry.
pub const H: u8 = 1;
/// pc value: think.
pub const T: u8 = 2;
/// fork value: free.
pub const F: u8 = 0;
/// fork value: mine (taken by the current cell).
pub const M: u8 = 1;
/// fork value: previous (taken by the previous cell).
pub const P: u8 = 2;

/// A marking: pc per position, fork per position (fork i between
/// i−1 and i).
pub type Marking = (Vec<u8>, Vec<u8>);

/// The initial marking: all thinking, all forks free.
pub fn initial_marking(n: usize) -> Marking {
    (vec![T; n], vec![F; n])
}

/// The events of philosopher i on a marking, P/T semantics. Returns
/// the successor markings.
pub fn successors(marking: &Marking, n: usize, i: usize) -> Vec<Marking> {
    let (pc, fork) = marking;
    let mut out = Vec::new();
    let next = (i + 1) % n;
    match pc[i] {
        T => {
            // t -> h always.
            let mut pc = pc.clone();
            pc[i] = H;
            out.push((pc, fork.clone()));
        }
        H => {
            // h -> e atomically iff f_i = f and f_{i+1} = f.
            if fork[i] == F && fork[next] == F {
                let mut pc = pc.clone();
                let mut fork = fork.clone();
                pc[i] = E;
                fork[i] = M;
                fork[next] = P;
                out.push((pc, fork));
            }
        }
        E => {
            // e -> t clears both forks.
            let mut pc = pc.clone();
            let mut fork = fork.clone();
            pc[i] = T;
            fork[i] = F;
            fork[next] = F;
            out.push((pc, fork));
        }
        _ => {}
    }
    out
}

/// BFS reachable markings (the enumeration oracle).
pub fn reachable_set(n: usize) -> BTreeSet<Marking> {
    let mut seen = BTreeSet::new();
    let mut frontier = vec![initial_marking(n)];
    seen.insert(frontier[0].clone());
    while let Some(marking) = frontier.pop() {
        for i in 0..n {
            for successor in successors(&marking, n, i) {
                if seen.insert(successor.clone()) {
                    frontier.push(successor);
                }
            }
        }
    }
    seen
}

/// The interleaved word of a marking: pc₀ f₀ pc₁ f₁ …
pub fn word_of(marking: &Marking) -> Vec<u8> {
    let (pc, fork) = marking;
    let mut word = Vec::with_capacity(2 * pc.len());
    for i in 0..pc.len() {
        word.push(pc[i]);
        word.push(fork[i]);
    }
    word
}

/// The machine: does the interleaved word belong to R_n?
/// Channel: line (set by the couture at cell 0, checked by the verdict
/// at d=0), window (rolling prev-eats bit), counter d = n−1−i.
pub fn machine_accept(word: &[u8], n: usize) -> bool {
    if word.len() != 2 * n {
        return false;
    }
    let pc = |i: usize| word[2 * i];
    let fork = |i: usize| word[2 * i + 1];
    // Entry (cell 0): root reads pc₀.
    let (line, mut prev_eats) = match pc(0) {
        E => {
            // The m-echo: expected f₀ = m, then pc(A,1).
            if fork(0) != M {
                return false;
            }
            ('A', true)
        }
        H | T => {
            // The couture, the ONLY branching fork: reads f₀.
            match fork(0) {
                F => ('A', false),
                P => ('B', false),
                _ => return false, // m rejected
            }
        }
        _ => return false,
    };
    for i in 1..n {
        let d = n - 1 - i;
        let current_eats = pc(i) == E;
        // pc rule at cell i.
        match (line, d) {
            (_, 0) if line == 'A' => {
                // Bord: line A requires pc_{n−1} ≠ e.
                if current_eats {
                    return false;
                }
            }
            (_, 0) => {
                // Bord: line B requires pc_{n−1} = e (forced).
                if !current_eats {
                    return false;
                }
            }
            ('B', 1) => {
                // The anchor is adjacent.
                if current_eats {
                    return false;
                }
            }
            _ => {
                // δ = prev_eats ? 1 : 0, recomputed from the incoming
                // fork arc (f_{i−1} = m ⟺ previous eats) — the window
                // bit is exactly that.
                if prev_eats && current_eats {
                    return false; // reads {h,t} -> cb=0
                }
            }
        }
        // Fork rule at cell i: expected = current eats ? m : (prev eats ? p : f).
        let expected = if current_eats {
            M
        } else if prev_eats {
            P
        } else {
            F
        };
        if fork(i) != expected {
            return false;
        }
        if d == 0 {
            return true; // accept (⊤)
        }
        prev_eats = current_eats;
    }
    true
}

/// The machine's (ℕ,+,×) DP fold: |R_n| without enumerating words.
/// Backward DP over (position, line, prev_eats).
pub fn machine_count(n: usize) -> u128 {
    // count(i, line, prev) = number of accepted completions from cell i.
    // line: 0 = A, 1 = B. Iterate positions backward.
    let lines = [false, true]; // false = line A, true = line B
    let mut dp: HashMap<(usize, bool, bool), u128> = HashMap::new();
    // Base: cell n−1 (d=0) is the verdict + fork accept.
    for line_b in lines {
        for prev in [false, true] {
            let mut total = 0u128;
            for pc_v in PC_VALUES {
                let cur = pc_v == E;
                // verdict at d=0: line A requires pc≠e, line B requires pc=e.
                if line_b && !cur {
                    continue;
                }
                if !line_b && cur {
                    continue;
                }
                // fork at d=0: expected = cur ? m : (prev ? p : f), then accept.
                for f_v in FORK_VALUES {
                    let expected = if cur {
                        M
                    } else if prev {
                        P
                    } else {
                        F
                    };
                    if f_v == expected {
                        total += 1;
                    }
                }
            }
            dp.insert((n - 1, line_b, prev), total);
        }
    }
    for i in (1..n - 1).rev() {
        for line_b in lines {
            for prev in [false, true] {
                let mut total = 0u128;
                for pc_v in PC_VALUES {
                    let cur = pc_v == E;
                    let d = n - 1 - i;
                    if line_b && d == 1 && cur {
                        continue; // anchor adjacent: reads {h,t}
                    }
                    if prev && cur {
                        continue; // reads {h,t} -> cb=0
                    }
                    let expected = if cur {
                        M
                    } else if prev {
                        P
                    } else {
                        F
                    };
                    for f_v in FORK_VALUES {
                        if f_v != expected {
                            continue;
                        }
                        if let Some(&sub) = dp.get(&(i + 1, line_b, cur)) {
                            total += sub;
                        }
                    }
                }
                dp.insert((i, line_b, prev), total);
            }
        }
    }
    // Entry (cell 0): root reads pc₀.
    let mut total = 0u128;
    for pc_v in PC_VALUES {
        for f_v in FORK_VALUES {
            let (line_b, prev) = match pc_v {
                E => {
                    if f_v != M {
                        continue;
                    }
                    (false, true)
                }
                _ => match f_v {
                    F => (false, false),
                    P => (true, false),
                    _ => continue,
                },
            };
            if let Some(&sub) = dp.get(&(1, line_b, prev)) {
                total += sub;
            }
        }
    }
    total
}

// ---------------------------------------------------------------------------
// The flat interleaved DD: suffix-set hash-consing over the word order,
// collapse rule "all three arcs to ⊤ ⇒ ⊤" at pc positions.
// ---------------------------------------------------------------------------

/// A DD node id.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct NodeId(pub u64);

/// Terminal: 0 = ⊥, 1 = ⊤.
pub const BOTTOM: NodeId = NodeId(0);
pub const TOP: NodeId = NodeId(1);

/// The flat interleaved DD of a language (a set of words of length 2n).
pub struct InterleavedDd {
    /// Node forms: (position, arcs (label, successor)); terminals are
    /// NodeId 0/1 and never stored in the table.
    forms: Vec<(usize, Vec<(u8, NodeId)>)>,
    by_form: HashMap<(usize, Vec<(u8, NodeId)>), NodeId>,
}

impl InterleavedDd {
    /// Build the minimal interleaved DD of `language` (words of length 2n),
    /// with the collapse rule at pc positions (even positions).
    pub fn build(language: &BTreeSet<Vec<u8>>, n: usize) -> (InterleavedDd, NodeId) {
        let mut dd = InterleavedDd {
            forms: Vec::new(),
            by_form: HashMap::new(),
        };
        let root = dd.build_rec(language, 0, n);
        (dd, root)
    }

    fn build_rec(&mut self, words: &BTreeSet<Vec<u8>>, pos: usize, n: usize) -> NodeId {
        if words.is_empty() {
            return BOTTOM;
        }
        if pos == 2 * n {
            return TOP;
        }
        // Group by the label at pos.
        let mut groups: HashMap<u8, BTreeSet<Vec<u8>>> = HashMap::new();
        for word in words {
            debug_assert!(word.len() == 2 * n - pos, "suffix length at pos {pos}");
            groups.entry(word[0]).or_default().insert(word.clone());
        }
        let mut arcs: Vec<(u8, NodeId)> = Vec::new();
        for (label, subset) in &groups {
            let suffixes: BTreeSet<Vec<u8>> =
                subset.iter().map(|word| word[1..].to_vec()).collect();
            let target = self.build_rec(&suffixes, pos + 1, n);
            arcs.push((*label, target));
        }
        arcs.sort();
        // Collapse rule at pc positions: all three arcs to ⊤ ⇒ ⊤.
        if pos.is_multiple_of(2) && arcs.len() == 3 && arcs.iter().all(|(_, t)| *t == TOP) {
            return TOP;
        }
        let form = (pos, arcs);
        if let Some(id) = self.by_form.get(&form) {
            return *id;
        }
        let id = NodeId(self.forms.len() as u64 + 2);
        self.forms.push(form.clone());
        self.by_form.insert(form, id);
        id
    }

    /// Internal node count (the storage measure).
    pub fn internal_nodes(&self) -> usize {
        self.forms.len()
    }

    /// The shift: per node δ = min(present labels) − base(pos), arcs
    /// relabeled by −δ, δ an attribute NOT in the hash key. Returns
    /// the form count.
    pub fn shift_form_count(&self, n: usize) -> usize {
        let base = |pos: usize| if pos.is_multiple_of(2) { E } else { F };
        let mut forms: HashMap<(usize, Vec<(u8, NodeId)>), u8> = HashMap::new();
        for (pos, arcs) in &self.forms {
            let delta = arcs.iter().map(|(label, _)| *label).min().unwrap() - base(*pos);
            let relabeled: Vec<(u8, NodeId)> = arcs
                .iter()
                .map(|(label, target)| (label - delta, *target))
                .collect();
            forms.insert((*pos, relabeled), delta);
        }
        let _ = n;
        forms.len()
    }

    /// New signatures per level (distance from the anchor), building per
    /// distance — the convergence profile measure.
    pub fn signature_profile(&self, n: usize) -> Vec<usize> {
        // Per position, how many forms are NEW (not seen at a smaller
        // distance). Levels counted from the anchor (pos 2n−1 down to 0).
        let mut seen: HashMap<(usize, Vec<(u8, NodeId)>), ()> = HashMap::new();
        let mut profile = vec![0usize; 2 * n];
        for pos in (0..2 * n).rev() {
            let mut new_here = 0usize;
            for (p, arcs) in &self.forms {
                if *p == pos && seen.insert((*p, arcs.clone()), ()).is_none() {
                    new_here += 1;
                }
            }
            profile[pos] = new_here;
        }
        profile
    }
}

// ---------------------------------------------------------------------------
// Enumeration-free construction (goal 1): the saturator. The event list is
// data - the next model card reuses it unchanged. Events over the
// interleaved word positions: variable 2i is pc_i, 2i+1 is fork_i.
// Bottom-up saturation: at each level (position), fire every event whose
// top variable (smallest position of its support) is there, recursively,
// until no event fires anywhere. The wrap event (take_{n-1}/release_{n-1}
// spans positions 2n-2, 2n-1, 1) is anchored at the top level and re-enters
// at level 1: it is the seam, its share measured separately.
// ---------------------------------------------------------------------------

use crate::hsdd_lane::{
    HsddId, HsddNode, HsddTable, Valuation, conjoin_literal, count_combinations, image, union,
};

/// A P/T event over the interleaved word positions, as data:
/// pre literals the input must satisfy, post literals the image carries.
#[derive(Clone, Debug)]
pub struct Event {
    /// Pre literals (position, value).
    pub pre: Vec<(u64, u64)>,
    /// Post literals (position, value).
    pub post: Vec<(u64, u64)>,
}

impl Event {
    /// The top variable: the smallest position of the support.
    pub fn top(&self) -> u64 {
        self.pre
            .iter()
            .chain(self.post.iter())
            .map(|(position, _)| *position)
            .min()
            .expect("non-empty event")
    }
}

/// The philosophers events, model-agnostic data. Per philosopher i:
/// hungry_i (t->h, touches only pc_i), take_i (h->e, requires f_i=f and
/// f_{i+1}=f, then f_i:=m, f_{i+1}:=p), release_i (e->t, clears both).
/// take_{n-1} and release_{n-1} wrap around to position 1 (the seam).
pub fn philosophers_events(n: u64) -> Vec<Event> {
    let mut events = Vec::new();
    for i in 0..n {
        let pc = 2 * i;
        let fork = 2 * i + 1;
        let next_fork = 2 * ((i + 1) % n) + 1;
        events.push(Event {
            pre: vec![(pc, u64::from(T))],
            post: vec![(pc, u64::from(H))],
        });
        events.push(Event {
            pre: vec![
                (pc, u64::from(H)),
                (fork, u64::from(F)),
                (next_fork, u64::from(F)),
            ],
            post: vec![
                (pc, u64::from(E)),
                (fork, u64::from(M)),
                (next_fork, u64::from(P)),
            ],
        });
        events.push(Event {
            pre: vec![(pc, u64::from(E))],
            post: vec![
                (pc, u64::from(T)),
                (fork, u64::from(F)),
                (next_fork, u64::from(F)),
            ],
        });
    }
    events
}

/// Whether the interleaved-saturate bench also measures the in-repo
/// hsdd hom-fixpoint lane at size n: capped at n <= 24, its cost grows
/// super-linearly while the saturate lane is the one measured to n = 32.
pub fn hsdd_bench_cap(n: u64) -> bool {
    n <= 24
}

/// Per-level saturation work counters: firings per position, with the
/// wrap events (top == 2n-2 and touching position 1) counted separately.
#[derive(Clone, Debug, Default)]
pub struct SaturationStats {
    /// Firings per position.
    pub firings_per_level: Vec<u64>,
    /// Firings of the wrap (seam) events.
    pub wrap_firings: u64,
}

/// Saturate the flat interleaved DD from the initial marking, bottom-up,
/// without any enumeration. Returns the table, the root, and the stats.
pub fn saturate(events: &[Event], n: u64) -> (HsddTable, HsddId, SaturationStats) {
    let number_positions = 2 * n;
    let mut table = HsddTable::new((0..number_positions).collect());
    // Initial marking: all thinking, all forks free. conjoin_literal
    // puts the first conjoined variable at the root, so conjoin in
    // ASCENDING position order to get pc0 f0 pc1 f1 ...
    let mut current = table.one();
    for i in 0..n {
        current = conjoin_literal(&mut table, current, 2 * i, u64::from(T));
        current = conjoin_literal(&mut table, current, 2 * i + 1, u64::from(F));
    }
    let mut stats = SaturationStats {
        firings_per_level: vec![0; number_positions as usize],
        wrap_firings: 0,
    };
    // Bottom-up passes until global fixpoint.
    loop {
        let mut changed = false;
        for pos in (0..number_positions).rev() {
            for event in events {
                if event.top() != pos {
                    continue;
                }
                let fired = image(&mut table, current, &event.pre, &event.post);
                if fired != table.zero() {
                    let added = union(&mut table, current, fired);
                    if added != current {
                        current = added;
                        stats.firings_per_level[pos as usize] += 1;
                        // The seam events are the wrap events: their support
                        // spans both position 1 and the last cell (2n-1).
                        let support: Vec<u64> = event
                            .pre
                            .iter()
                            .chain(event.post.iter())
                            .map(|(p, _)| *p)
                            .collect();
                        if support.contains(&1) && support.contains(&(number_positions - 1)) {
                            stats.wrap_firings += 1;
                        }
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    (table, current, stats)
}

/// The canonical form key set of a DAG under BOTH collapse rules (at pc
/// positions all three arcs to TOP => TOP; anywhere all arcs to BOT =>
/// BOT). Keys are structural: each node's key is (position, sorted arcs
/// with child keys), so two minimal DAGs over the same order with equal
/// key sets represent the same language - no enumeration, and the sets
/// are comparable across tables (no local ranks).
pub fn canonical_key_set(table: &HsddTable, root: HsddId) -> BTreeSet<u64> {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    fn hash_of(id: u64, pos: u64, arcs: &[(BTreeSet<u64>, u64)]) -> u64 {
        let mut hasher = DefaultHasher::new();
        id.hash(&mut hasher);
        pos.hash(&mut hasher);
        arcs.hash(&mut hasher);
        hasher.finish()
    }
    // rec returns the structural hash of the node's canonical form.
    fn rec(
        table: &HsddTable,
        id: HsddId,
        memo: &mut HashMap<HsddId, u64>,
        keys: &mut BTreeSet<u64>,
    ) -> u64 {
        if id == HsddId(0) {
            return hash_of(0, u64::MAX, &[]);
        }
        if id == HsddId(1) {
            return hash_of(1, u64::MAX, &[]);
        }
        if let Some(h) = memo.get(&id) {
            return *h;
        }
        let HsddNode::Node { vars, arcs } = table.get(id).expect("live").clone() else {
            return hash_of(0, u64::MAX, &[]);
        };
        let pos = vars[0];
        // Normalize multi-value flat arcs into singleton arcs so the
        // key is invariant under set-vs-singleton encoding differences.
        let mut canon_arcs: Vec<(BTreeSet<u64>, u64)> = Vec::new();
        for (valuation, target) in &arcs {
            let child = rec(table, *target, memo, keys);
            match valuation {
                Valuation::Flat(values) => {
                    for value in values {
                        canon_arcs.push((BTreeSet::from([*value]), child));
                    }
                }
                Valuation::Hier(_) => canon_arcs.push((BTreeSet::from([u64::MAX]), child)),
            }
        }
        canon_arcs.sort();
        // Collapse rules: at pc positions (even), all three arcs to
        // TOP => TOP; anywhere, all arcs to BOT => BOT.
        let top = hash_of(1, u64::MAX, &[]);
        let bottom = hash_of(0, u64::MAX, &[]);
        if pos % 2 == 0 && canon_arcs.len() == 3 && canon_arcs.iter().all(|(_, t)| *t == top) {
            return top;
        }
        if canon_arcs.iter().all(|(_, t)| *t == bottom) {
            return bottom;
        }
        let h = hash_of(0, pos, &canon_arcs);
        keys.insert(h);
        memo.insert(id, h);
        h
    }
    let mut memo = HashMap::new();
    let mut keys = BTreeSet::new();
    rec(table, root, &mut memo, &mut keys);
    keys
}

/// The machine-unfolded DD: the 8-state machine spec unfolded over the
/// word order, extensional hash-consing, both collapse rules. The
/// state at a pc position is (line, prev); at a fork position
/// (line, prev, cur). Built bottom-up from the last position.
pub fn machine_dd(n: u64) -> (HsddTable, HsddId) {
    let number_positions = 2 * n;
    let mut table = HsddTable::new((0..number_positions).collect());
    // node cache: (position, state code) -> id. State code:
    // line*4 + prev*2 + cur (cur only meaningful at fork positions).
    let mut cache: HashMap<(u64, u8), HsddId> = HashMap::new();
    // Build from the last position backward. At fork position of cell
    // n-1 (d=0): the verdict + fork check, then TOP.
    fn fork_node(
        table: &mut HsddTable,
        cache: &mut HashMap<(u64, u8), HsddId>,
        n: u64,
        i: u64,
        line: u8,
        prev: bool,
        cur: bool,
    ) -> HsddId {
        let d = n - 1 - i;
        let pos = 2 * i + 1;
        let code = line * 4 + u8::from(prev) * 2 + u8::from(cur);
        if let Some(id) = cache.get(&(pos, code)) {
            return *id;
        }
        let expected = if cur {
            M
        } else if prev {
            P
        } else {
            F
        };
        let successor = if d == 0 {
            table.one() // accept
        } else {
            pc_node(table, cache, n, i + 1, line, cur)
        };
        let id = table.intern(HsddNode::Node {
            vars: vec![pos],
            arcs: vec![(
                Valuation::Flat([u64::from(expected)].into_iter().collect()),
                successor,
            )],
        });
        cache.insert((pos, code), id);
        id
    }
    fn pc_node(
        table: &mut HsddTable,
        cache: &mut HashMap<(u64, u8), HsddId>,
        n: u64,
        i: u64,
        line: u8,
        prev: bool,
    ) -> HsddId {
        let pos = 2 * i;
        let code = line * 4 + u8::from(prev) * 2;
        if let Some(id) = cache.get(&(pos, code)) {
            return *id;
        }
        let d = n - 1 - i;
        // Allowed pc values and the couture/verdict rules of the spec.
        let mut arcs: Vec<(u8, HsddId)> = Vec::new();
        let allowed: Vec<u8>;
        if i == 0 {
            // Entry: e -> m-echo -> pc(A,1); h,t -> couture (f0 decides
            // the line), handled at the fork position.
            allowed = vec![E, H, T];
        } else if d == 0 {
            if line == 0 {
                allowed = vec![H, T]; // line A: pc_{n-1} != e
            } else {
                allowed = vec![E]; // line B: pc_{n-1} = e (forced)
            }
        } else if d == 1 && line == 1 {
            allowed = vec![H, T]; // anchor adjacent
        } else if prev {
            allowed = vec![H, T];
        } else {
            allowed = vec![E, H, T];
        }
        for value in allowed {
            let cur = value == E;
            let target = if i == 0 {
                // Entry fork: e -> m-echo (line A, prev=true after);
                // h,t -> couture decided by f0: both lines possible.
                if value == E {
                    fork_node(table, cache, n, 0, 0, false, true)
                } else {
                    // couture: f0=f -> line A, f0=p -> line B; the fork
                    // node at pos 1 handles both lines via two states.
                    fork_node_couture(table, cache, n)
                }
            } else {
                fork_node(table, cache, n, i, line, prev, cur)
            };
            arcs.push((value, target));
        }
        let id = table.intern(HsddNode::Node {
            vars: vec![pos],
            arcs: arcs
                .into_iter()
                .map(|(v, t)| (Valuation::Flat([u64::from(v)].into_iter().collect()), t))
                .collect(),
        });
        cache.insert((pos, code), id);
        id
    }
    // The couture fork node at position 1: f0=f -> line A, f0=p -> line B,
    // m rejected; prev=false, cur=false.
    fn fork_node_couture(
        table: &mut HsddTable,
        cache: &mut HashMap<(u64, u8), HsddId>,
        n: u64,
    ) -> HsddId {
        let pos = 1u64;
        if let Some(id) = cache.get(&(pos, 99)) {
            return *id;
        }
        let to_a = pc_node(table, cache, n, 1, 0, false);
        let to_b = pc_node(table, cache, n, 1, 1, false);
        let id = table.intern(HsddNode::Node {
            vars: vec![pos],
            arcs: vec![
                (Valuation::Flat([u64::from(F)].into_iter().collect()), to_a),
                (Valuation::Flat([u64::from(P)].into_iter().collect()), to_b),
            ],
        });
        cache.insert((pos, 99), id);
        id
    }
    let root = pc_node(&mut table, &mut cache, n, 0, 0, false);
    (table, root)
}

/// The DAG fold (model count, linear in DD size) of a saturated table.
pub fn dag_fold(table: &HsddTable, root: HsddId) -> u128 {
    count_combinations(table, root)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Oracle counts pinned: |R_n| = 20, 56, 152, 416, 1136, 3104, 8480,
    /// 23168, 63296 for n=3..11 (BFS enumeration == machine DP fold).
    /// DEV-ONLY regression: the enumeration half is ignored in CI.
    #[test]
    fn hsdd_bench_cap_includes_24_and_excludes_25() {
        // Kills the <= -> > mutant in the bench cap.
        assert!(hsdd_bench_cap(24));
        assert!(!hsdd_bench_cap(25));
    }

    #[test]
    #[ignore = "dev-time regression only: no CI gate may depend on enumeration"]
    fn pinned_counts_match_bfs_and_machine() {
        let pinned = [
            (3usize, 20u128),
            (4, 56),
            (5, 152),
            (6, 416),
            (7, 1136),
            (8, 3104),
            (9, 8480),
            (10, 23168),
            (11, 63296),
        ];
        for (n, expected) in pinned {
            let bfs = reachable_set(n);
            assert_eq!(bfs.len() as u128, expected, "BFS |R_{n}|");
            assert_eq!(machine_count(n), expected, "machine DP |R_{n}|");
        }
    }

    /// CI certificate, enumeration-free: pinned |R_n| via the
    /// machine DP fold alone, including the new pin |R_13| = 472448.
    #[test]
    fn pinned_counts_machine_dp_only() {
        let pinned = [
            (3usize, 20u128),
            (4, 56),
            (5, 152),
            (6, 416),
            (7, 1136),
            (8, 3104),
            (9, 8480),
            (10, 23168),
            (11, 63296),
            (13, 472448),
        ];
        for (n, expected) in pinned {
            assert_eq!(machine_count(n), expected, "machine DP |R_{n}|");
        }
    }

    /// Certificate (a): fixpoint. After saturation, attempt every event
    /// class once more at every level: zero modifications; the initial
    /// marking is accepted by the machine.
    #[test]
    fn certificate_fixpoint_zero_modifications() {
        for n in 3..=8u64 {
            let events = philosophers_events(n);
            let (mut table, root, _stats) = saturate(&events, n);
            for pos in (0..2 * n).rev() {
                for event in &events {
                    if event.top() != pos {
                        continue;
                    }
                    let fired = image(&mut table, root, &event.pre, &event.post);
                    let added = union(&mut table, root, fired);
                    assert_eq!(added, root, "fixpoint: event modified at pos {pos}, n={n}");
                }
            }
            let initial = word_of(&initial_marking(n as usize));
            assert!(
                machine_accept(&initial, n as usize),
                "initial accepted, n={n}"
            );
        }
    }

    /// Certificate (b): canonical identity. The saturated DD and the
    /// machine-unfolded DD, both under both collapse rules, have equal
    /// canonical key sets (arc-for-arc identity) - language equality
    /// without enumerating a single marking.
    #[test]
    fn certificate_canonical_identity() {
        for n in 3..=8u64 {
            let events = philosophers_events(n);
            let (sat_table, sat_root, _stats) = saturate(&events, n);
            let (mach_table, mach_root) = machine_dd(n);
            let sat_keys = canonical_key_set(&sat_table, sat_root);
            let mach_keys = canonical_key_set(&mach_table, mach_root);
            assert_eq!(
                sat_keys,
                mach_keys,
                "canonical identity fails at n={n} (a finding, not tuned): sat {} vs machine {}",
                sat_keys.len(),
                mach_keys.len()
            );
        }
    }

    /// Certificate (c): double count. The DAG fold of the saturated DD
    /// (linear in DD size) equals the machine DP (polynomial in n), at
    /// every n tested - at n=20 both give 536754176, zero enumeration.
    #[test]
    fn certificate_double_count() {
        for n in 3..=12u64 {
            let events = philosophers_events(n);
            let (table, root, _stats) = saturate(&events, n);
            assert_eq!(
                dag_fold(&table, root),
                machine_count(n as usize),
                "DAG fold == machine DP at n={n}"
            );
        }
        let events = philosophers_events(20);
        let (table, root, _stats) = saturate(&events, 20);
        assert_eq!(dag_fold(&table, root), 536754176, "n=20 DAG fold");
        assert_eq!(machine_count(20), 536754176, "n=20 machine DP");
    }

    /// Falsifiable predictions of goal 1: DD size stays 10n-14 at every
    /// n (collapsed canonical form), and the per-level saturation work
    /// stays bounded in n.
    #[test]
    fn prediction_dd_size_and_level_work() {
        for n in 3..=10u64 {
            let events = philosophers_events(n);
            let (table, root, stats) = saturate(&events, n);
            let keys = canonical_key_set(&table, root);
            assert_eq!(
                keys.len() as u64,
                10 * n - 14,
                "DD size law at n={n} (falsifiable: report, do not tune)"
            );
            let total: u64 = stats.firings_per_level.iter().sum();
            assert!(
                total <= 40 * n,
                "per-level work bounded: {total} firings at n={n} (bound 40n)"
            );
        }
    }

    /// |R₂₀| = 536754176 via the machine's DP fold (BFS infeasible).
    #[test]
    fn pinned_count_n20() {
        assert_eq!(machine_count(20), 536754176);
    }

    /// Acceptance equivalence: for n=3..6, every one of the 3^(2n)
    /// words, machine accept ⟺ BFS-reachable, zero mismatches both
    /// directions (the over-approximation certificate).
    #[test]
    #[ignore = "dev-time regression only: no CI gate may depend on enumeration"]
    fn machine_equivalent_to_bfs_for_n3_to_6() {
        for n in 3..=6usize {
            let reachable = reachable_set(n);
            let reachable_words: BTreeSet<Vec<u8>> = reachable.iter().map(word_of).collect();
            let total = 3usize.pow(2 * n as u32);
            let mut word = vec![0u8; 2 * n];
            for _ in 0..total {
                let accepted = machine_accept(&word, n);
                let in_r = reachable_words.contains(&word);
                assert_eq!(accepted, in_r, "word {word:?} at n={n}");
                // increment odometer
                let mut carry = 2 * n;
                while carry > 0 {
                    carry -= 1;
                    word[carry] += 1;
                    if word[carry] < 3 {
                        break;
                    }
                    word[carry] = 0;
                }
            }
        }
    }

    /// Node laws: flat interleaved DD has 10n−14 internal nodes for
    /// n=3..8 (measured exactly). The shift gives 8n−11 shifted forms:
    /// the 8n−15 line-free pool plus the 4-entry anchor table at the
    /// bord (the bord verdicts of the correspondence note). The
    /// upstream "n=3 all-bord: 11" reads as the line-free part only;
    /// measured total at n=3 is 13 - discrepancy documented in the
    /// worklog, not tuned around.
    #[test]
    fn node_and_form_laws() {
        for n in 3..=8usize {
            let language: BTreeSet<Vec<u8>> = reachable_set(n).iter().map(word_of).collect();
            let (dd, root) = InterleavedDd::build(&language, n);
            assert!(root != BOTTOM);
            let expected_nodes = 10 * n - 14;
            assert_eq!(
                dd.internal_nodes(),
                expected_nodes,
                "flat internal nodes at n={n}"
            );
            let forms = dd.shift_form_count(n);
            let expected_forms = 8 * n - 11; // 8n-15 line-free + 4 anchor table
            assert_eq!(forms, expected_forms, "shift forms at n={n}");
        }
    }

    /// Signature convergence: the shifted-form pool per cell level,
    /// measured and reported (the upstream [6,4,0,…] profile is the
    /// prototype's machine-state counting; this lane measures DD
    /// forms - the count is reported as measured in the worklog).
    /// Invariant asserted here: the pool is bounded by the form law
    /// (8n−11 total) and the couture sits at cell 0.
    #[test]
    fn signature_convergence_measured() {
        for n in 4..=8usize {
            let language: BTreeSet<Vec<u8>> = reachable_set(n).iter().map(word_of).collect();
            let (dd, _) = InterleavedDd::build(&language, n);
            let profile = dd.signature_profile(n);
            assert_eq!(profile[0] + profile[1], 3, "couture at cell 0, n={n}");
            assert_eq!(dd.shift_form_count(n), 8 * n - 11);
        }
    }
}
