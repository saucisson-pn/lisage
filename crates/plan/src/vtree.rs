//! The vtree of an order (M2-10, issue #22): the tree shape of its
//! level track. The balanced fold is the default; the reader's order
//! view (M2-9) embeds the vtree, the front never recomputes the
//! layout. A right-linear vtree degenerates to the linear track of an
//! ordered binary decision diagram - the two extremes stay readable
//! through the same value.

use crate::error::PlanError;
use crate::order::{Address, Order};
use lisage_lang::schema::Schema;

/// The vtree over the levels of a track: a leaf holds one level, a
/// node splits the remaining track in halves.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Vtree {
    /// One level of the track.
    Leaf(Address),
    /// The left half, then the right half.
    Node(Box<Vtree>, Box<Vtree>),
}

impl Vtree {
    /// The balanced tree over a non-empty track: the leaves in track
    /// order, the halves folded recursively at the middle. An empty
    /// track is a declaration error: asserted, never a silent leaf.
    pub fn balanced(track: &[Address]) -> Vtree {
        assert!(!track.is_empty(), "the track holds at least one level");
        fn fold(track: &[Address]) -> Vtree {
            if track.len() == 1 {
                return Vtree::Leaf(track[0].clone());
            }
            let middle = track.len() / 2;
            Vtree::Node(
                Box::new(fold(&track[..middle])),
                Box::new(fold(&track[middle..])),
            )
        }
        fold(track)
    }

    /// The leaves, in track order.
    pub fn in_order(&self) -> Vec<Address> {
        match self {
            Vtree::Leaf(address) => vec![address.clone()],
            Vtree::Node(left, right) => {
                let mut leaves = left.in_order();
                leaves.extend(right.in_order());
                leaves
            }
        }
    }

    /// The number of leaves.
    pub fn width(&self) -> usize {
        match self {
            Vtree::Leaf(_) => 1,
            Vtree::Node(left, right) => left.width() + right.width(),
        }
    }

    /// The height of the tree, one leaf counting for one.
    pub fn height(&self) -> usize {
        match self {
            Vtree::Leaf(_) => 1,
            Vtree::Node(left, right) => 1 + left.height().max(right.height()),
        }
    }
}

impl Order {
    /// The tree shape of the level track: the balanced fold. The
    /// reader's order view (M2-9) embeds it, the front never
    /// recomputes the layout.
    pub fn vtree(&self, schema: &Schema) -> Result<Vtree, PlanError> {
        Ok(Vtree::balanced(&self.track(schema)?))
    }
}

#[cfg(test)]
mod tests {
    use super::Vtree;
    use crate::order::{Address, Order};
    use lisage_lang::schema::Schema;

    #[test]
    fn test_the_vtree_folds_the_track_in_order() {
        let schema = Schema::map(Schema::atom("left", 2), Schema::atom("right", 2));
        let canonical = Order::canonical(&schema);
        let track = canonical.track(&schema).expect("the track lays");
        let tree = Vtree::balanced(&track);
        assert_eq!(tree.in_order(), track, "the leaves read the track in order");
        assert_eq!(tree.width(), 4, "one leaf per level");
        assert_eq!(tree.height(), 3, "the balanced fold stays logarithmic");
    }

    #[test]
    fn test_the_single_level_track_is_a_leaf() {
        let schema = Schema::atom("bits", 2);
        let canonical = Order::canonical(&schema);
        let tree = canonical.vtree(&schema).expect("the atom vtree reads");
        assert_eq!(
            tree,
            Vtree::Leaf(Address::root()),
            "a single level is a leaf"
        );
        assert_eq!(tree.height(), 1, "a leaf counts for one");
        assert_eq!(tree.width(), 1, "a leaf holds one level");
    }
}
