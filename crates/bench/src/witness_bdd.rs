//! The internal mini-BDD witness (M2-15, issue #27, statement C6): a
//! small BDD engine written on purpose for the witness role, sharing
//! no code with the kernel - its own unique table, recursive Shannon
//! construction, own node count. The pinned cross-check constants of
//! the charges (BDD node count, satisfying assignments) are enforced
//! in CI through this witness; the containerized external witnesses
//! (CUDD, Sylvan, OxiDD, libDDD - ADR-0107) replay the same counts
//! outside CI, and the kernel-side differential is enforced in CI
//! since the classic BDD instance of M2-16 (issue #28).

use std::collections::HashMap;

/// Index of the false terminal.
pub const TERMINAL_FALSE: u32 = 0;
/// Index of the true terminal.
pub const TERMINAL_TRUE: u32 = 1;

/// Mini-BDD: nodes `(variable, low, high)` in a table, terminals at
/// indices 0 and 1. Independent of the kernel by construction: the
/// node count it returns is the cross-check value the external
/// witnesses must reproduce.
pub struct MiniBdd {
    /// Node table; the two first entries are the terminals
    /// (`(u32::MAX, 0, 0)` and `(u32::MAX, 1, 1)`).
    nodes: Vec<(u32, u32, u32)>,
    /// Unique table: one entry per shared node.
    unique: HashMap<(u32, u32, u32), u32>,
}

impl MiniBdd {
    /// Fresh witness, terminals pre-installed.
    pub fn new() -> Self {
        MiniBdd {
            nodes: vec![
                (u32::MAX, TERMINAL_FALSE, TERMINAL_FALSE),
                (u32::MAX, TERMINAL_TRUE, TERMINAL_TRUE),
            ],
            unique: HashMap::new(),
        }
    }

    /// `mk(variable, low, high)`: shared and collapsed (`low == high`
    /// returns `low`).
    fn make_node(&mut self, variable: u32, low: u32, high: u32) -> u32 {
        if low == high {
            return low;
        }
        let key = (variable, low, high);
        if let Some(&index) = self.unique.get(&key) {
            return index;
        }
        let index = self.nodes.len() as u32;
        self.nodes.push(key);
        self.unique.insert(key, index);
        index
    }

    /// Builds the BDD of a truth table (`table[index]`, bit l of
    /// `index` = variable l, variable 0 at the root) by recursive
    /// Shannon expansion.
    ///
    /// # Panics
    ///
    /// Panics when the table does not carry exactly `2^n` values
    /// (an internal invariant, never a user input).
    pub fn build_table(&mut self, number_variables: u32, table: &[bool]) -> u32 {
        assert_eq!(table.len(), 1usize << number_variables);
        self.build(0, number_variables, table)
    }

    fn build(&mut self, variable: u32, number_variables: u32, table: &[bool]) -> u32 {
        if variable == number_variables {
            return if table[0] {
                TERMINAL_TRUE
            } else {
                TERMINAL_FALSE
            };
        }
        // Bit l of the index = variable l: the even entries are the
        // low arc (variable = 0), the odd ones the high arc.
        let low_table: Vec<bool> = table.iter().step_by(2).copied().collect();
        let high_table: Vec<bool> = table.iter().skip(1).step_by(2).copied().collect();
        let low = self.build(variable + 1, number_variables, &low_table);
        let high = self.build(variable + 1, number_variables, &high_table);
        self.make_node(variable, low, high)
    }

    /// Number of nodes reachable from `root`, terminals included (the
    /// cross-check convention of the confrontation, documented in
    /// ADR-0107).
    pub fn count_nodes(&self, root: u32) -> u64 {
        let mut visit = std::collections::BTreeSet::new();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            if !visit.insert(node) {
                continue;
            }
            let (variable, low, high) = self.nodes[node as usize];
            if variable != u32::MAX {
                stack.push(low);
                stack.push(high);
            }
        }
        visit.len() as u64
    }

    /// Evaluates the BDD at `root` on an assignment (bit l of
    /// `assignment` = variable l).
    pub fn evaluate(&self, root: u32, assignment: u64) -> bool {
        let mut node = root;
        loop {
            let (variable, low, high) = self.nodes[node as usize];
            if variable == u32::MAX {
                return high == TERMINAL_TRUE;
            }
            let bit = (assignment >> variable) & 1;
            node = if bit == 0 { low } else { high };
        }
    }
}

impl Default for MiniBdd {
    fn default() -> Self {
        Self::new()
    }
}
