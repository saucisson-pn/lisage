//! Vtree (Darwiche): tree-structured order over variables - a
//! framework parameter, not a mechanism (proposal section 1.2,
//! M5-3): sentential SDDs install with a vtree as order
//! (decomposition constraint: every variable of the left subtree
//! precedes every variable of the right subtree) and a local anchor
//! per node (controller tour as instance pattern).
//!
//! Re-carried from the original repository, adapted to this
//! workspace: the variables are bare `u64` ordinals - the atoms of
//! `lisage-lang` stay out, the algebra carries the order, not the
//! value vocabulary, and the sentential installation of M2-16
//! (issue #28) derives its levels from it.

/// Typed error of the vtree construction.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ErrorVtree {
    /// The same variable appears in two distinct leaves: a vtree is
    /// a decomposition, each variable appears only once.
    DuplicateVariable(u64),
}

impl std::fmt::Display for ErrorVtree {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErrorVtree::DuplicateVariable(variable) => {
                write!(formatter, "variable {variable} duplicated in the vtree")
            }
        }
    }
}

impl std::error::Error for ErrorVtree {}

/// Vtree: binary tree whose leaves carry the variables.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Vtree {
    /// Leaf: one variable.
    Leaf(u64),
    /// Internal node: left subtree before right subtree.
    Node {
        /// Subtree of the left variables.
        left: Box<Vtree>,
        /// Subtree of the right variables.
        right: Box<Vtree>,
    },
}

impl Vtree {
    /// Builds a leaf.
    pub fn leaf(variable: u64) -> Self {
        Vtree::Leaf(variable)
    }

    /// Builds an internal node.
    pub fn node(left: Vtree, right: Vtree) -> Self {
        Vtree::Node {
            left: Box::new(left),
            right: Box::new(right),
        }
    }

    /// Variables of the vtree in the induced flat order: left
    /// subtree before right subtree, recursively.
    pub fn order_plat(&self) -> Vec<u64> {
        match self {
            Vtree::Leaf(variable) => vec![*variable],
            Vtree::Node { left, right } => {
                let mut order = left.order_plat();
                order.extend(right.order_plat());
                order
            }
        }
    }

    /// Number of variables (size of the tree).
    pub fn number_variables(&self) -> usize {
        self.order_plat().len()
    }

    /// Depth of the tree (leaf = 1).
    pub fn depth(&self) -> usize {
        match self {
            Vtree::Leaf(_) => 1,
            Vtree::Node { left, right } => 1 + left.depth().max(right.depth()),
        }
    }

    /// Validates the vtree: each variable appears only once.
    pub fn validate(&self) -> Result<(), ErrorVtree> {
        let mut views = Vec::new();
        self.collect_duplicates(&mut views)?;
        Ok(())
    }

    /// Collects the first variable seen twice, if any.
    fn collect_duplicates(&self, views: &mut Vec<u64>) -> Result<(), ErrorVtree> {
        match self {
            Vtree::Leaf(variable) => {
                if views.contains(variable) {
                    return Err(ErrorVtree::DuplicateVariable(*variable));
                }
                views.push(*variable);
                Ok(())
            }
            Vtree::Node { left, right } => {
                left.collect_duplicates(views)?;
                right.collect_duplicates(views)
            }
        }
    }

    /// Order constraints of the vtree: for each internal node,
    /// every left variable precedes every right variable.
    pub fn constraints_order(&self) -> Vec<(u64, u64)> {
        let mut constraints = Vec::new();
        self.collect_constraints(&mut constraints);
        constraints
    }

    /// Accumulates the (left, right) constraints of each internal
    /// node.
    fn collect_constraints(&self, constraints: &mut Vec<(u64, u64)>) {
        if let Vtree::Node { left, right } = self {
            for variable_left in left.order_plat() {
                for variable_right in right.order_plat() {
                    constraints.push((variable_left, variable_right));
                }
            }
            left.collect_constraints(constraints);
            right.collect_constraints(constraints);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ErrorVtree;
    use super::Vtree;

    /// The pinned vtree of the sentential installation: ((0, 1),
    /// (2, 3)).
    fn pinned() -> Vtree {
        Vtree::node(
            Vtree::node(Vtree::leaf(0), Vtree::leaf(1)),
            Vtree::node(Vtree::leaf(2), Vtree::leaf(3)),
        )
    }

    #[test]
    fn flat_order_follows_the_split() {
        assert_eq!(pinned().order_plat(), vec![0, 1, 2, 3]);
        assert_eq!(pinned().number_variables(), 4);
        assert_eq!(pinned().depth(), 3);
    }

    #[test]
    fn constraints_follow_the_split() {
        let constraints = pinned().constraints_order();
        assert!(constraints.contains(&(0, 2)));
        assert!(constraints.contains(&(1, 3)));
        assert!(!constraints.contains(&(1, 0)), "the left subtree precedes");
    }

    #[test]
    fn duplicate_variable_is_a_typed_error() {
        let duplicate = Vtree::node(Vtree::leaf(0), Vtree::leaf(0));
        assert_eq!(duplicate.validate(), Err(ErrorVtree::DuplicateVariable(0)));
        assert!(pinned().validate().is_ok());
    }
}
