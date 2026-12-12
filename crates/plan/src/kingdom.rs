//! Controller kingdoms (M2-10, issue #22, proposal section 3.1): the
//! typed contract of one controller over one schema - its name and
//! its order. Conversions between kingdoms are first-class plan
//! decisions with a predicted cost (statement C3): the typed contract
//! extends from orders to encodings; the physical conversion at the
//! pool is the M2-11 work (issue #23).

use lisage_lang::schema::Schema;

use crate::error::PlanError;
use crate::order::Order;

/// A kingdom: one controller, one schema, one order. The name is the
/// controller's; the schema and the order are its typed contract.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Kingdom {
    name: &'static str,
    schema: Schema,
    order: Order,
}

impl Kingdom {
    /// A kingdom over the schema, its order typed against it: an
    /// untyped order carries no kingdom, it fails typed at the
    /// boundary.
    pub fn new(name: &'static str, schema: Schema, order: Order) -> Result<Kingdom, PlanError> {
        if !order.typed_against(&schema) {
            return Err(PlanError::UntypedOrder);
        }
        Ok(Kingdom {
            name,
            schema,
            order,
        })
    }

    /// The controller's name.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The kingdom's schema.
    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    /// The kingdom's order.
    pub fn order(&self) -> &Order {
        &self.order
    }

    /// Whether two kingdoms read the same contract: the same schema
    /// under the same order.
    pub fn aligned(&self, other: &Kingdom) -> bool {
        self.schema == other.schema && self.order == other.order
    }

    /// The conversion to another kingdom: predicted before it is
    /// paid. Conversions stay inside one schema - unrelated kingdoms
    /// do not convert, they fail typed at the boundary.
    pub fn convert(&self, target: &Kingdom) -> Result<Conversion, PlanError> {
        if self.schema != target.schema {
            return Err(PlanError::UnrelatedKingdoms);
        }
        let crossing = self.order.crossing(&target.order, &self.schema)?;
        Ok(Conversion {
            source: self.name,
            target: target.name,
            crossing,
        })
    }
}

/// A first-class conversion between two kingdoms: the names and the
/// predicted crossing cost of the level reorder.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Conversion {
    /// The source kingdom's name.
    pub source: &'static str,
    /// The target kingdom's name.
    pub target: &'static str,
    /// The predicted cost: the crossing of the two level tracks.
    pub crossing: u64,
}

#[cfg(test)]
mod tests {
    use lisage_lang::schema::Schema;

    use super::Kingdom;
    use crate::error::PlanError;
    use crate::order::Order;

    fn transfer() -> Schema {
        Schema::map(Schema::atom("left", 2), Schema::atom("right", 2))
    }

    #[test]
    fn test_the_conversion_pins_its_predicted_cost() {
        let schema = transfer();
        let canonical = Order::canonical(&schema);
        let reference = Kingdom::new("reference", schema.clone(), canonical.clone())
            .expect("the reference kingdom is typed");
        let swapped = Order::Map {
            permutation: vec![1, 0],
            values: Box::new(Order::Atom {
                permutation: vec![0, 1],
            }),
        };
        let neighbor = Kingdom::new("neighbor", schema.clone(), swapped)
            .expect("the neighbor kingdom is typed");
        let conversion = reference.convert(&neighbor).expect("the kingdoms convert");
        assert_eq!(
            conversion.source, "reference",
            "the conversion names its source"
        );
        assert_eq!(
            conversion.target, "neighbor",
            "the conversion names its target"
        );
        assert_eq!(conversion.crossing, 4, "the predicted cost pins");
        assert!(
            !reference.aligned(&neighbor),
            "the kingdoms read distinct orders"
        );
        let identity = reference
            .convert(&reference)
            .expect("the identity converts");
        assert_eq!(identity.crossing, 0, "the identity conversion is free");
    }

    #[test]
    fn test_the_unrelated_kingdoms_do_not_convert() {
        let reference = Kingdom::new("reference", transfer(), Order::canonical(&transfer()))
            .expect("the reference kingdom is typed");
        let sets = Schema::set(Schema::atom("bits", 2));
        let other = Kingdom::new("sets", sets.clone(), Order::canonical(&sets))
            .expect("the set kingdom is typed");
        assert_eq!(
            reference.convert(&other),
            Err(PlanError::UnrelatedKingdoms),
            "unrelated schemas do not convert"
        );
    }

    #[test]
    fn test_the_untyped_kingdom_is_rejected() {
        let schema = transfer();
        let bad = Order::Map {
            permutation: vec![0],
            values: Box::new(Order::Atom {
                permutation: vec![0, 1],
            }),
        };
        assert_eq!(
            Kingdom::new("bad", schema.clone(), bad),
            Err(PlanError::UntypedOrder),
            "the untyped order is rejected at the boundary"
        );
    }
}
