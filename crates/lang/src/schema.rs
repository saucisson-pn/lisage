//! Reference schemas (M2-6, issue #18): the type algebra as declared
//! data. `Atom(D)` ranges over a bounded, enumerated domain with an
//! optional default; `Set(T)` and `Map(K, V)` are bounded and swept
//! one presence level per key (the universe sweep, the M1
//! compilation); `Seq(T)` is bounded by length under one of its two
//! compilations; `Tag(l -> T)` is the discriminated union, its
//! discriminant carried by the level (statement C2). Every schema is
//! bounded, so its universe sweeps and its decomposition is canonical
//! (statement T5): the bounded instance only, the open side is the
//! later DDD work.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::LangError;
use crate::value::{Atom, Label, Value};

/// The reference sweep stays on small universes: the explicit oracle
/// is naive by doctrine, the pool scales later. Sweeping past this
/// grain is a declaration error, asserted, never a silent truncation.
const SWEEP_LIMIT: usize = 1 << 16;
/// The set sweep walks a u64 bitmask over the element universe, so the
/// element universe must stay below 64 members.
const BITMASK_LIMIT: u64 = 64;

/// Compilation of a sequence schema (specification section 10.5).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Compilation {
    /// By positions: one presence level per position of the bound,
    /// the end marker a required key. The sweep is bounded by the
    /// universe of positions.
    Positions,
    /// By element enumeration: one level per element occurrence, the
    /// end marker closing the unfolding. The unfolding is bounded by
    /// the length, not by the universe - the T5 hardening.
    Enumeration,
}

/// Edge taken at a level of a value's decomposition: explicit, one
/// per useful edge.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Edge {
    /// An atom level: the edge is the atom taken.
    Atom(Atom),
    /// A presence level of the bounded sweep: the element is present.
    Present,
    /// A presence level of the bounded sweep: the element reads the
    /// default (absent, the removable edge).
    Absent,
    /// The end marker of a sequence unfolding: a required key, never
    /// an absorbable default.
    End,
    /// The discriminant of a union: the level's reading, the label of
    /// the selected variant.
    Discriminant(Label),
}

/// Bounded atom domain: finite, enumerated in the declared order (the
/// canonical order), with an optional default (the absorbable edge).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Domain {
    name: &'static str,
    size: u32,
    default: Option<Atom>,
}

impl Domain {
    /// A bounded domain of `size` atoms, enumerated `Atom(0)` to
    /// `Atom(size - 1)` in the declared order.
    pub fn sized(name: &'static str, size: u32) -> Domain {
        Domain {
            name,
            size,
            default: None,
        }
    }

    /// Designate the default atom (checked by the tests: it must be a
    /// member).
    pub fn with_default(mut self, default: Atom) -> Domain {
        self.default = Some(default);
        self
    }

    /// The declared name.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The number of atoms.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// The atoms, in the declared (canonical) order.
    pub fn atoms(&self) -> impl Iterator<Item = Atom> {
        (0..self.size as u64).map(Atom)
    }

    /// Whether the atom belongs to the domain.
    pub fn contains(&self, atom: &Atom) -> bool {
        atom.0 < self.size as u64
    }

    /// The designated default, if any.
    pub fn default(&self) -> Option<Atom> {
        self.default
    }
}

/// Schema of the reference type algebra, bounded instance only.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Schema {
    /// Bounded atom domain.
    Atom(Domain),
    /// Bounded set of `T` values.
    Set(Box<Schema>),
    /// Bounded map from `K` keys to `V` values.
    Map(Box<Schema>, Box<Schema>),
    /// Sequence of `T` values, its length bounded by `bound`, under
    /// the declared compilation.
    Seq {
        bound: u32,
        element: Box<Schema>,
        compilation: Compilation,
    },
    /// Discriminated union over the declared variants.
    Tag(Vec<(Label, Schema)>),
}

impl Schema {
    /// An atom schema over a bounded domain.
    pub fn atom(name: &'static str, size: u32) -> Schema {
        Schema::Atom(Domain::sized(name, size))
    }

    /// A bounded set schema.
    pub fn set(element: Schema) -> Schema {
        Schema::Set(Box::new(element))
    }

    /// A bounded map schema.
    pub fn map(keys: Schema, values: Schema) -> Schema {
        Schema::Map(Box::new(keys), Box::new(values))
    }

    /// A sequence schema, bounded by length, under the declared
    /// compilation.
    pub fn seq(bound: u32, element: Schema, compilation: Compilation) -> Schema {
        Schema::Seq {
            bound,
            element: Box::new(element),
            compilation,
        }
    }

    /// A tagged union schema over the declared variants.
    pub fn tag(variants: Vec<(Label, Schema)>) -> Schema {
        Schema::Tag(variants)
    }

    /// The schema of the declared variant, if any.
    pub fn variant(&self, label: &Label) -> Option<&Schema> {
        match self {
            Schema::Tag(variants) => variants
                .iter()
                .find(|(variant, _)| variant == label)
                .map(|(_, schema)| schema),
            _ => None,
        }
    }

    /// Whether the declaration is well formed: non-empty domains, a
    /// positive bound, non-empty unions with distinct labels. A
    /// malformed schema is a declaration error: the sweeps and the
    /// decompositions assert it, they never loop on it.
    pub fn well_declared(&self) -> bool {
        match self {
            Schema::Atom(domain) => domain.size >= 1,
            Schema::Set(element) => element.well_declared(),
            Schema::Map(keys, values) => keys.well_declared() && values.well_declared(),
            Schema::Seq { bound, element, .. } => *bound >= 1 && element.well_declared(),
            Schema::Tag(variants) => {
                !variants.is_empty()
                    && variants.iter().all(|(_, schema)| schema.well_declared())
                    && {
                        let labels: BTreeSet<&Label> =
                            variants.iter().map(|(label, _)| label).collect();
                        labels.len() == variants.len()
                    }
            }
        }
    }

    fn assert_declared(&self) {
        assert!(self.well_declared(), "the schema declaration is malformed");
    }

    /// Whether the value belongs to the schema (well typed against
    /// it). The end marker belongs to no schema: it is a terminal of
    /// the compilations, never a value of the algebra.
    pub fn contains(&self, value: &Value) -> bool {
        match (self, value) {
            (Schema::Atom(domain), Value::Atom(atom)) => domain.contains(atom),
            (Schema::Set(element), Value::Set(members)) => Self::set_contains(element, members),
            (Schema::Map(keys, values), Value::Map(map)) => Self::map_contains(keys, values, map),
            (Schema::Seq { bound, element, .. }, Value::Seq(items)) => {
                Self::seq_contains(*bound, element, items)
            }
            (Schema::Tag(_), Value::Tag(label, payload)) => {
                Self::tag_contains(self, label, payload)
            }
            _ => false,
        }
    }

    /// The bounded universe of the schema: every value it accepts, in
    /// the canonical order, exactly once each (statement T5: bounded,
    /// hence complete and canonical). The reference sweep is naive
    /// and asserts its grain.
    pub fn universe(&self) -> Vec<Value> {
        self.assert_declared();
        match self {
            Schema::Atom(domain) => domain.atoms().map(Value::Atom).collect(),
            Schema::Set(element) => set_universe(&element.universe()),
            Schema::Map(keys, values) => map_universe(&keys.universe(), &values.universe()),
            Schema::Seq { bound, element, .. } => {
                seq_universe(*bound as usize, &element.universe())
            }
            Schema::Tag(variants) => variants
                .iter()
                .flat_map(|(label, schema)| {
                    schema
                        .universe()
                        .into_iter()
                        .map(|value| Value::Tag(*label, Box::new(value)))
                })
                .collect(),
        }
    }

    /// Membership of a set value: every member is in the element schema.
    fn set_contains(element: &Schema, members: &BTreeSet<Value>) -> bool {
        members.iter().all(|member| element.contains(member))
    }

    /// Membership of a map value: every key and value is in its schema.
    fn map_contains(keys: &Schema, values: &Schema, map: &BTreeMap<Value, Value>) -> bool {
        map.iter()
            .all(|(key, value)| keys.contains(key) && values.contains(value))
    }

    /// Membership of a sequence value: within the bound, every item typed.
    fn seq_contains(bound: u32, element: &Schema, items: &[Value]) -> bool {
        (items.len() as u32) <= bound && items.iter().all(|item| element.contains(item))
    }

    /// Membership of a tagged value: the label is declared and the payload
    /// is typed against its variant.
    fn tag_contains(schema: &Schema, label: &Label, payload: &Value) -> bool {
        match schema.variant(label) {
            Some(variant) => variant.contains(payload),
            None => false,
        }
    }

    /// The set decomposition: present/absent per element of the universe.
    fn set_walk(element: &Schema, members: &BTreeSet<Value>) -> Vec<Edge> {
        element
            .universe()
            .into_iter()
            .map(|member| {
                if members.contains(&member) {
                    Edge::Present
                } else {
                    Edge::Absent
                }
            })
            .collect()
    }

    /// The map decomposition: present plus the value path, or absent, per
    /// key of the key universe.
    fn map_walk(keys: &Schema, values: &Schema, map: &BTreeMap<Value, Value>) -> Vec<Edge> {
        let mut path = Vec::new();
        for key in keys.universe() {
            match map.get(&key) {
                Some(value) => {
                    path.push(Edge::Present);
                    path.extend(values.walk(value));
                }
                None => path.push(Edge::Absent),
            }
        }
        path
    }

    /// The positional sequence decomposition: one present edge plus the
    /// item path per item, the end marker, then absent up to the bound.
    fn seq_positions_walk(bound: u32, element: &Schema, items: &[Value]) -> Vec<Edge> {
        let mut path = Vec::new();
        for item in items {
            path.push(Edge::Present);
            path.extend(element.walk(item));
        }
        path.push(Edge::Present);
        path.push(Edge::End);
        for _ in items.len()..bound as usize {
            path.push(Edge::Absent);
        }
        path
    }

    /// The enumerative sequence decomposition: the item paths, then the
    /// end marker.
    fn enumeration_walk(element: &Schema, items: &[Value]) -> Vec<Edge> {
        let mut path = Vec::new();
        for item in items {
            path.extend(element.walk(item));
        }
        path.push(Edge::End);
        path
    }

    /// The tagged decomposition: the discriminant edge, then the payload
    /// path through its variant.
    fn tag_walk(schema: &Schema, label: &Label, payload: &Value) -> Vec<Edge> {
        let variant = schema
            .variant(label)
            .expect("the value is typed against the schema");
        let mut path = vec![Edge::Discriminant(*label)];
        path.extend(variant.walk(payload));
        path
    }
}

/// The set sweep: one value per bitmask of the element universe.
fn set_universe(members: &[Value]) -> Vec<Value> {
    assert!(
        u64::try_from(members.len()).expect("the universe is small") < BITMASK_LIMIT,
        "the reference sweep stays on small universes"
    );
    (0..(1u64 << members.len()))
        .map(|mask| {
            Value::Set(
                members
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| (mask & (1 << index)) != 0)
                    .map(|(_, member)| member.clone())
                    .collect(),
            )
        })
        .collect()
}

/// The map sweep: every map grows by one key over the running universe.
fn map_universe(keys: &[Value], values: &[Value]) -> Vec<Value> {
    let mut maps = vec![Value::Map(BTreeMap::new())];
    for key in keys {
        let extended = extend_maps_by_key(key, &maps, values);
        assert!(
            extended.len() <= SWEEP_LIMIT,
            "the reference sweep stays bounded"
        );
        maps = extended;
    }
    maps
}

/// One key grown over the running maps: each map stays as is, and
/// each map gains the key once per value.
fn extend_maps_by_key(key: &Value, maps: &[Value], values: &[Value]) -> Vec<Value> {
    let mut extended = Vec::new();
    for map in maps {
        extended.push(map.clone());
        for value in values {
            extended.push(map_grown_by_key(map, key, value));
        }
    }
    extended
}

/// The map grown by one key-value pair.
fn map_grown_by_key(map: &Value, key: &Value, value: &Value) -> Value {
    let Value::Map(entries) = map else {
        unreachable!("the sweep only grows maps")
    };
    let mut with_key = entries.clone();
    with_key.insert(key.clone(), value.clone());
    Value::Map(with_key)
}

/// The sequence sweep: every sequence grows by one element up to the
/// bound, the end marker included as the empty tail.
fn seq_universe(bound: usize, elements: &[Value]) -> Vec<Value> {
    let mut sequences = vec![Value::Seq(Vec::new())];
    let mut frontier = vec![Value::Seq(Vec::new())];
    for _ in 0..bound {
        let mut extended = Vec::new();
        for element in elements {
            extended.extend(extend_sequences_by_element(element, &frontier));
        }
        sequences.extend(extended.iter().cloned());
        assert!(
            sequences.len() <= SWEEP_LIMIT,
            "the reference sweep stays bounded"
        );
        frontier = extended;
    }
    sequences
}

/// One element grown over the frontier: each sequence grows by it.
fn extend_sequences_by_element(element: &Value, frontier: &[Value]) -> Vec<Value> {
    frontier
        .iter()
        .map(|sequence| sequence_grown_by_element(sequence, element))
        .collect()
}

/// The sequence grown by one element.
fn sequence_grown_by_element(sequence: &Value, element: &Value) -> Value {
    let Value::Seq(items) = sequence else {
        unreachable!("the sweep only grows sequences")
    };
    let mut longer = items.clone();
    longer.push(element.clone());
    Value::Seq(longer)
}

impl Schema {
    /// The decomposition of the value through the schema: one edge
    /// per useful edge, in the canonical level order. Ill-typed
    /// values carry no decomposition and fail typed at the boundary.
    pub fn path(&self, value: &Value) -> Result<Vec<Edge>, LangError> {
        self.assert_declared();
        if !self.contains(value) {
            return Err(LangError::UntypedValue);
        }
        Ok(self.walk(value))
    }

    fn walk(&self, value: &Value) -> Vec<Edge> {
        match (self, value) {
            (Schema::Atom(_), Value::Atom(atom)) => vec![Edge::Atom(*atom)],
            (Schema::Set(element), Value::Set(members)) => Self::set_walk(element, members),
            (Schema::Map(keys, values), Value::Map(map)) => Self::map_walk(keys, values, map),
            (
                Schema::Seq {
                    bound,
                    element,
                    compilation: Compilation::Positions,
                },
                Value::Seq(items),
            ) => Self::seq_positions_walk(*bound, element, items),
            (
                Schema::Seq {
                    element,
                    compilation: Compilation::Enumeration,
                    ..
                },
                Value::Seq(items),
            ) => Self::enumeration_walk(element, items),
            (Schema::Tag(_), Value::Tag(label, payload)) => Self::tag_walk(self, label, payload),
            _ => unreachable!("the value is typed against the schema"),
        }
    }

    fn assert_seq(&self) -> (&u32, &Schema, Compilation) {
        self.assert_declared();
        match self {
            Schema::Seq {
                bound,
                element,
                compilation,
            } => (bound, element.as_ref(), *compilation),
            _ => panic!("the sequence compilations live on Seq schemas"),
        }
    }

    /// The positional compilation of a sequence: the map from positions
    /// to elements, the end marker a required key at the position just
    /// past the last element. Bounded by the universe of positions.
    pub fn compile_positions(&self, sequence: &[Value]) -> Result<Value, LangError> {
        let (bound, element, _) = self.assert_seq();
        if (sequence.len() as u32) > *bound || sequence.iter().any(|item| !element.contains(item)) {
            return Err(LangError::UntypedValue);
        }
        let mut map = BTreeMap::new();
        for (position, item) in sequence.iter().enumerate() {
            map.insert(Value::Atom(Atom(position as u64)), item.clone());
        }
        map.insert(Value::Atom(Atom(sequence.len() as u64)), Value::End);
        Ok(Value::Map(map))
    }

    /// The inverse of the positional compilation: the marker is
    /// required (never absorbed), the positions contiguous from zero,
    /// no key trailing past the marker.
    pub fn decode_positions(&self, compiled: &Value) -> Result<Vec<Value>, LangError> {
        let (bound, element, _) = self.assert_seq();
        let Value::Map(map) = compiled else {
            return Err(LangError::IllFormedSequence);
        };
        let mut sequence = Vec::new();
        let mut position = 0u64;
        loop {
            let entry = map
                .get(&Value::Atom(Atom(position)))
                .ok_or(LangError::IllFormedSequence)?;
            if matches!(entry, Value::End) {
                break;
            }
            if !element.contains(entry) {
                return Err(LangError::UntypedValue);
            }
            sequence.push(entry.clone());
            position += 1;
        }
        if map.len() != sequence.len() + 1 {
            return Err(LangError::IllFormedSequence);
        }
        if (sequence.len() as u32) > *bound {
            return Err(LangError::IllFormedSequence);
        }
        Ok(sequence)
    }

    /// The enumerative compilation of a sequence: the right-nested
    /// single-entry map of its element occurrences, closed by the
    /// end marker. Bounded by the length, not by the universe: the
    /// nesting depth never exceeds the length bound (statement T5).
    pub fn compile_enumeration(&self, sequence: &[Value]) -> Result<Value, LangError> {
        let (bound, element, _) = self.assert_seq();
        if (sequence.len() as u32) > *bound || sequence.iter().any(|item| !element.contains(item)) {
            return Err(LangError::UntypedValue);
        }
        let mut nested = Value::End;
        for item in sequence.iter().rev() {
            let mut map = BTreeMap::new();
            map.insert(item.clone(), nested);
            nested = Value::Map(map);
        }
        Ok(nested)
    }

    /// The inverse of the enumerative compilation: exactly one
    /// element occurrence per level, typed, the unfolding never
    /// running past the length bound.
    pub fn decode_enumeration(&self, compiled: &Value) -> Result<Vec<Value>, LangError> {
        let (bound, element, _) = self.assert_seq();
        let mut sequence = Vec::new();
        let mut current = compiled;
        while !matches!(current, Value::End) {
            let Value::Map(map) = current else {
                return Err(LangError::IllFormedSequence);
            };
            if map.len() != 1 {
                return Err(LangError::IllFormedSequence);
            }
            let (item, rest) = map.iter().next().expect("the level holds one occurrence");
            if !element.contains(item) {
                return Err(LangError::UntypedValue);
            }
            sequence.push(item.clone());
            if (sequence.len() as u32) > *bound {
                return Err(LangError::IllFormedSequence);
            }
            current = rest;
        }
        Ok(sequence)
    }
}

#[cfg(test)]
mod tests {
    use super::{Compilation, Domain, Edge, Schema};
    use crate::error::LangError;
    use crate::value::{Atom, Label, Value};
    use std::collections::{BTreeMap, BTreeSet};

    fn atom(index: u64) -> Value {
        Value::Atom(Atom(index))
    }

    fn set(indices: &[u64]) -> Value {
        Value::Set(indices.iter().map(|index| atom(*index)).collect())
    }

    fn map(entries: &[(u64, u64)]) -> Value {
        Value::Map(
            entries
                .iter()
                .map(|(key, value)| (atom(*key), atom(*value)))
                .collect(),
        )
    }

    fn seq(indices: &[u64]) -> Value {
        Value::Seq(indices.iter().map(|index| atom(*index)).collect())
    }

    fn small_seq_schema(compilation: Compilation) -> Schema {
        Schema::seq(2, Schema::atom("bits", 2), compilation)
    }

    #[test]
    fn test_domain_enumerates_and_defaults() {
        let domain = Domain::sized("phase", 3);
        assert_eq!(domain.size(), 3);
        assert_eq!(
            domain.atoms().collect::<Vec<_>>(),
            vec![Atom(0), Atom(1), Atom(2)]
        );
        assert!(domain.contains(&Atom(2)));
        assert!(!domain.contains(&Atom(3)));
        assert_eq!(domain.default(), None);
        let defaulted = Domain::sized("phase", 3).with_default(Atom(1));
        assert_eq!(defaulted.default(), Some(Atom(1)));
    }

    #[test]
    fn test_well_declared_rejects_malformed_declarations() {
        assert!(Schema::atom("cells", 5).well_declared());
        assert!(!Schema::atom("empty", 0).well_declared());
        assert!(small_seq_schema(Compilation::Positions).well_declared());
        assert!(!Schema::seq(0, Schema::atom("bits", 2), Compilation::Positions).well_declared());
        assert!(Schema::tag(vec![(Label("a"), Schema::atom("x", 1))]).well_declared());
        assert!(!Schema::tag(vec![]).well_declared());
        let duplicated = Schema::tag(vec![
            (Label("a"), Schema::atom("x", 1)),
            (Label("a"), Schema::atom("y", 1)),
        ]);
        assert!(!duplicated.well_declared());
    }

    #[test]
    fn test_contains_reads_the_whole_algebra() {
        let bit = Schema::atom("bits", 2);
        let set_schema = Schema::set(Schema::atom("bits", 2));
        let map_schema = Schema::map(Schema::atom("left", 2), Schema::atom("right", 2));
        let seq_schema = small_seq_schema(Compilation::Positions);
        let tag_schema = Schema::tag(vec![(Label("a"), Schema::atom("x", 2))]);
        assert!(bit.contains(&atom(1)));
        assert!(!bit.contains(&atom(2)));
        assert!(set_schema.contains(&set(&[0, 1])));
        assert!(!set_schema.contains(&set(&[2])));
        assert!(map_schema.contains(&map(&[(0, 1)])));
        assert!(!map_schema.contains(&map(&[(2, 0)])));
        assert!(!map_schema.contains(&map(&[(0, 2)])));
        assert!(seq_schema.contains(&seq(&[0, 1])));
        assert!(!seq_schema.contains(&seq(&[0, 1, 0])));
        assert!(tag_schema.contains(&Value::Tag(Label("a"), Box::new(atom(1)))));
        assert!(!tag_schema.contains(&Value::Tag(Label("b"), Box::new(atom(1)))));
        assert!(!tag_schema.contains(&Value::Tag(Label("a"), Box::new(atom(2)))));
        // The end marker belongs to no schema: a terminal, not a value.
        assert!(!bit.contains(&Value::End));
        assert!(!seq_schema.contains(&Value::End));
    }

    #[test]
    fn test_universe_sizes_are_pinned() {
        assert_eq!(Schema::atom("bits", 2).universe().len(), 2);
        assert_eq!(Schema::set(Schema::atom("bits", 2)).universe().len(), 4);
        assert_eq!(
            Schema::map(Schema::atom("left", 2), Schema::atom("right", 2))
                .universe()
                .len(),
            9
        );
        assert_eq!(small_seq_schema(Compilation::Positions).universe().len(), 7);
        let tagged = Schema::tag(vec![
            (Label("idle"), Schema::atom("phase", 3)),
            (
                Label("pair"),
                Schema::map(Schema::atom("left", 2), Schema::atom("right", 2)),
            ),
            (Label("watched"), Schema::set(Schema::atom("bits", 2))),
        ]);
        assert_eq!(tagged.universe().len(), 16);
    }

    #[test]
    fn test_universe_sweeps_completely_and_canonically() {
        let schemas = vec![
            Schema::atom("bits", 2),
            Schema::set(Schema::atom("bits", 2)),
            Schema::map(Schema::atom("left", 2), Schema::atom("right", 2)),
            small_seq_schema(Compilation::Positions),
            small_seq_schema(Compilation::Enumeration),
        ];
        for schema in schemas {
            let universe = schema.universe();
            let distinct: BTreeSet<&Value> = universe.iter().collect();
            assert_eq!(distinct.len(), universe.len(), "one writing per value");
            for value in &universe {
                assert!(schema.contains(value), "the sweep only holds typed values");
            }
        }
    }

    #[test]
    fn test_path_reads_one_edge_per_useful_edge() {
        let bit = Schema::atom("bits", 2);
        assert_eq!(bit.path(&atom(1)).unwrap(), vec![Edge::Atom(Atom(1))]);
        let set_schema = Schema::set(Schema::atom("bits", 2));
        assert_eq!(
            set_schema.path(&set(&[0])).unwrap(),
            vec![Edge::Present, Edge::Absent]
        );
        assert_eq!(
            set_schema.path(&set(&[])).unwrap(),
            vec![Edge::Absent, Edge::Absent]
        );
        let map_schema = Schema::map(Schema::atom("left", 2), Schema::atom("right", 2));
        assert_eq!(
            map_schema.path(&map(&[(0, 1)])).unwrap(),
            vec![Edge::Present, Edge::Atom(Atom(1)), Edge::Absent]
        );
        let tag_schema = Schema::tag(vec![(Label("a"), Schema::atom("x", 2))]);
        assert_eq!(
            tag_schema
                .path(&Value::Tag(Label("a"), Box::new(atom(1))))
                .unwrap(),
            vec![Edge::Discriminant(Label("a")), Edge::Atom(Atom(1))]
        );
        // Ill-typed values carry no decomposition: typed failure.
        assert_eq!(bit.path(&atom(2)), Err(LangError::UntypedValue));
        assert_eq!(bit.path(&Value::End), Err(LangError::UntypedValue));
    }

    #[test]
    fn test_the_two_seq_paths_read_their_compilation() {
        let schema = small_seq_schema(Compilation::Positions);
        // [0] under bound 2: one presence level per position, the end
        // marker a required key, the absent positions trailing.
        assert_eq!(
            schema.path(&seq(&[0])).unwrap(),
            vec![
                Edge::Present,
                Edge::Atom(Atom(0)),
                Edge::Present,
                Edge::End,
                Edge::Absent
            ]
        );
        assert_eq!(
            schema.path(&seq(&[0, 1])).unwrap(),
            vec![
                Edge::Present,
                Edge::Atom(Atom(0)),
                Edge::Present,
                Edge::Atom(Atom(1)),
                Edge::Present,
                Edge::End
            ]
        );
        // The enumerative path: one level per occurrence, closed by
        // the end marker - bounded by the length, no position levels.
        let enumerative = small_seq_schema(Compilation::Enumeration);
        assert_eq!(
            enumerative.path(&seq(&[0, 1])).unwrap(),
            vec![Edge::Atom(Atom(0)), Edge::Atom(Atom(1)), Edge::End]
        );
        assert_eq!(enumerative.path(&seq(&[])).unwrap(), vec![Edge::End]);
    }

    #[test]
    fn test_the_two_compilations_round_trip_over_the_sweep() {
        for compilation in [Compilation::Positions, Compilation::Enumeration] {
            let schema = small_seq_schema(compilation);
            for sequence in schema.universe() {
                let Value::Seq(items) = &sequence else {
                    unreachable!("the Seq universe holds sequences");
                };
                let compiled = match compilation {
                    Compilation::Positions => schema.compile_positions(items).unwrap(),
                    Compilation::Enumeration => schema.compile_enumeration(items).unwrap(),
                };
                let decoded = match compilation {
                    Compilation::Positions => schema.decode_positions(&compiled).unwrap(),
                    Compilation::Enumeration => schema.decode_enumeration(&compiled).unwrap(),
                };
                assert_eq!(decoded, *items, "the compilation preserves the sequence");
            }
        }
        // The empty sequence: the required marker alone.
        let schema = small_seq_schema(Compilation::Positions);
        let compiled = schema.compile_positions(&[]).unwrap();
        let Value::Map(map) = &compiled else {
            unreachable!("positional form")
        };
        assert_eq!(map.len(), 1);
        assert_eq!(map.get(&atom(0)), Some(&Value::End));
        assert_eq!(
            schema.decode_positions(&compiled).unwrap(),
            Vec::<Value>::new()
        );
        let enumerated = schema.compile_enumeration(&[]).unwrap();
        assert_eq!(enumerated, Value::End);
    }

    #[test]
    fn test_compilations_reject_ill_typed_and_over_bound_input() {
        let schema = small_seq_schema(Compilation::Positions);
        let enumerative = small_seq_schema(Compilation::Enumeration);
        // Over the bound: no value of this schema.
        let over = vec![atom(0), atom(1), atom(0)];
        assert_eq!(
            schema.compile_positions(&over),
            Err(LangError::UntypedValue)
        );
        assert_eq!(
            enumerative.compile_enumeration(&over),
            Err(LangError::UntypedValue)
        );
        // Untyped elements.
        let untyped = vec![atom(2)];
        assert_eq!(
            schema.compile_positions(&untyped),
            Err(LangError::UntypedValue)
        );
        assert_eq!(
            enumerative.compile_enumeration(&untyped),
            Err(LangError::UntypedValue)
        );
    }

    #[test]
    fn test_decode_rejects_ill_formed_compiled_forms() {
        let schema = small_seq_schema(Compilation::Positions);
        // Missing marker: the required key is absent, never absorbed.
        let markerless = map(&[(0, 1)]);
        assert_eq!(
            schema.decode_positions(&markerless),
            Err(LangError::IllFormedSequence)
        );
        // Non-contiguous positions.
        let gapped = Value::Map(BTreeMap::from([(atom(0), atom(1)), (atom(2), Value::End)]));
        assert_eq!(
            schema.decode_positions(&gapped),
            Err(LangError::IllFormedSequence)
        );
        // A key trailing past the marker.
        let trailing = Value::Map(BTreeMap::from([
            (atom(0), atom(1)),
            (atom(1), Value::End),
            (atom(2), atom(0)),
        ]));
        assert_eq!(
            schema.decode_positions(&trailing),
            Err(LangError::IllFormedSequence)
        );
        // Not a map at all.
        assert_eq!(
            schema.decode_positions(&atom(0)),
            Err(LangError::IllFormedSequence)
        );
        let enumerative = small_seq_schema(Compilation::Enumeration);
        // A level holding two occurrences: not an element unfolding.
        let forked = Value::Map(BTreeMap::from([
            (atom(0), Value::End),
            (atom(1), Value::End),
        ]));
        assert_eq!(
            enumerative.decode_enumeration(&forked),
            Err(LangError::IllFormedSequence)
        );
        // An unfolding running past the bound: not a value of this
        // schema (the bound on the length, not the universe).
        let over_bound = Value::Map(BTreeMap::from([(
            atom(0),
            Value::Map(BTreeMap::from([(
                atom(1),
                Value::Map(BTreeMap::from([(atom(0), Value::End)])),
            )])),
        )]));
        assert_eq!(
            enumerative.decode_enumeration(&over_bound),
            Err(LangError::IllFormedSequence)
        );
    }

    #[test]
    fn test_the_enumeration_is_bounded_by_length_not_the_universe() {
        // Element universe of five atoms, bound four: the enumerative
        // nesting depth never exceeds the bound plus the marker, the
        // element universe being wider than the bound.
        let schema = Schema::seq(4, Schema::atom("cells", 5), Compilation::Enumeration);
        let universe = schema.universe();
        assert_eq!(universe.len(), 781);
        for sequence in &universe {
            let Value::Seq(items) = sequence else {
                unreachable!("the Seq universe holds sequences");
            };
            let compiled = schema.compile_enumeration(items).unwrap();
            let mut depth = 0;
            let mut current = &compiled;
            while !matches!(current, Value::End) {
                depth += 1;
                let Value::Map(map) = current else {
                    unreachable!("the enumerative form nests maps");
                };
                current = map.values().next().expect("one occurrence per level");
            }
            assert!(depth <= 4 + 1, "the unfolding is bounded by the length");
        }
    }
}
