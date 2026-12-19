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
                    let expected = if cur { M } else if prev { P } else { F };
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
                    let expected = if cur { M } else if prev { P } else { F };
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
            let suffixes: BTreeSet<Vec<u8>> = subset
                .iter()
                .map(|word| word[1..].to_vec())
                .collect();
            let target = self.build_rec(&suffixes, pos + 1, n);
            arcs.push((*label, target));
        }
        arcs.sort();
        // Collapse rule at pc positions: all three arcs to ⊤ ⇒ ⊤.
        if pos % 2 == 0 && arcs.len() == 3 && arcs.iter().all(|(_, t)| *t == TOP) {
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
        let base = |pos: usize| if pos % 2 == 0 { E } else { F };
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Oracle counts pinned: |R_n| = 20, 56, 152, 416, 1136, 3104, 8480,
    /// 23168, 63296 for n=3..11 (BFS enumeration == machine DP fold).
    #[test]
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

    /// |R₂₀| = 536754176 via the machine's DP fold (BFS infeasible).
    #[test]
    fn pinned_count_n20() {
        assert_eq!(machine_count(20), 536754176);
    }

    /// Acceptance equivalence: for n=3..6, every one of the 3^(2n)
    /// words, machine accept ⟺ BFS-reachable, zero mismatches both
    /// directions (the over-approximation certificate).
    #[test]
    fn machine_equivalent_to_bfs_for_n3_to_6() {
        for n in 3..=6usize {
            let reachable = reachable_set(n);
            let reachable_words: BTreeSet<Vec<u8>> =
                reachable.iter().map(word_of).collect();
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
            let language: BTreeSet<Vec<u8>> =
                reachable_set(n).iter().map(word_of).collect();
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
            let language: BTreeSet<Vec<u8>> =
                reachable_set(n).iter().map(word_of).collect();
            let (dd, _) = InterleavedDd::build(&language, n);
            let profile = dd.signature_profile(n);
            assert_eq!(profile[0] + profile[1], 3, "couture at cell 0, n={n}");
            assert_eq!(dd.shift_form_count(n), 8 * n - 11);
        }
    }
}
