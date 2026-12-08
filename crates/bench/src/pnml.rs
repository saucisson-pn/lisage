//! PNML reader for the confrontation charges (M2-15, issue #27).
//!
//! A parser of an **external format** (PNML, the Petri-net exchange
//! standard of the Model Checking Contest), not of the Lisage
//! language: the confrontation charges build the transition relation
//! of a P/T net as a Boolean function, and this module carries the
//! net structure those charges read. The conversion half of the
//! original reader (markings, firing, reachability) is not
//! re-carried: it belongs to the interpreter lane, not to the
//! harness. No external dependency: the XML is parsed by hand,
//! read-only.
//!
//! Supported PNML subset (sufficient for the usual MCC
//! place/transition models): the `pnml` root with one `net`,
//! `place` elements with an `id` attribute and an optional
//! `initialMarking`/`text` annotation, `transition` elements
//! with an `id` attribute, and `arc` elements whose `source`
//! and `target` each reference a place and a transition, in either
//! direction. Name annotations (`name`/`text`) are read when
//! present. An arc carrying a `weight` attribute other than `1`
//! is rejected. XML entities are not decoded, which is acceptable
//! for MCC P/T-net models.

use std::collections::BTreeMap;

// ---------------------------------------------------------------------------
// Format constants
// ---------------------------------------------------------------------------

/// PNML root element.
const ELEMENT_PNML: &str = "pnml";
/// Network element.
const ELEMENT_NET: &str = "net";
/// Place element.
const ELEMENT_PLACE: &str = "place";
/// Transition element.
const ELEMENT_TRANSITION: &str = "transition";
/// Arc element.
const ELEMENT_ARC: &str = "arc";
/// PNML `page` element (MCC models nest the net content in pages).
const ELEMENT_PAGE: &str = "page";
/// Identifier attribute.
const ATTRIBUTE_ID: &str = "id";
/// Arc source attribute.
const ATTRIBUTE_SOURCE: &str = "source";
/// Arc target attribute.
const ATTRIBUTE_TARGET: &str = "target";
/// Arc weight attribute (subset: weight 1 only).
const ATTRIBUTE_WEIGHT: &str = "weight";
/// Name annotation.
const ELEMENT_NAME: &str = "name";
/// PNML text container.
const ELEMENT_TEXT: &str = "text";
/// Initial marking.
const ELEMENT_MARKING: &str = "initialMarking";
/// Accepted arc weight (weights greater than 1 are outside the subset).
const WEIGHT_ACCEPTED: &str = "1";

// ---------------------------------------------------------------------------
// Distinct types for node identifiers (ADR-0006)
// ---------------------------------------------------------------------------

/// Identifier of a place, distinct type at the boundary.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct PlaceId(pub String);

/// Identifier of a transition, distinct type at the boundary.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct TransitionId(pub String);

/// End of an arc: always a node of the net.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum NodeId {
    /// The arc end is a place.
    Place(PlaceId),
    /// The arc end is a transition.
    Transition(TransitionId),
}

// ---------------------------------------------------------------------------
// Typed errors
// ---------------------------------------------------------------------------

/// Typed error of the PNML reader.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PnmlError {
    /// Malformed XML (unclosed tag, attribute without value, and so on).
    XmlMalformed {
        /// Position of the offending character.
        position: usize,
        /// Detail of the malformation.
        detail: String,
    },
    /// Unexpected PNML element at this point.
    ElementUnexpected {
        /// The element the reader expected.
        expected: &'static str,
        /// The element the reader found.
        found: String,
    },
    /// Mandatory attribute absent.
    AttributeMissing {
        /// The element carrying the attribute.
        element: &'static str,
        /// The missing attribute.
        attribute: &'static str,
    },
    /// Invalid numeric value.
    NumberInvalid {
        /// The element carrying the value.
        element: &'static str,
        /// The unreadable text.
        text: String,
    },
    /// Arc whose one end does not exist in the net.
    ArcToUnknown {
        /// The arc source identifier.
        source: String,
        /// The arc target identifier.
        target: String,
    },
    /// Badly oriented arc: both ends are places, or both are transitions
    /// (a PNML arc links a place and a transition).
    MisorientedArc {
        /// The arc source identifier.
        source: String,
        /// The arc target identifier.
        target: String,
    },
    /// Arc weight outside the subset (only weight 1 is supported).
    WeightUnsupported {
        /// The rejected weight text.
        weight: String,
    },
}

impl std::fmt::Display for PnmlError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PnmlError::XmlMalformed { position, detail } => {
                write!(formatter, "malformed XML at position {position}: {detail}")
            }
            PnmlError::ElementUnexpected { expected, found } => {
                write!(formatter, "expected element {expected}, found <{found}>")
            }
            PnmlError::AttributeMissing { element, attribute } => {
                write!(formatter, "attribute {attribute} missing on <{element}>")
            }
            PnmlError::NumberInvalid { element, text } => {
                write!(formatter, "invalid number in <{element}>: {text:?}")
            }
            PnmlError::ArcToUnknown { source, target } => {
                write!(formatter, "arc from {source:?} to {target:?} unknown")
            }
            PnmlError::MisorientedArc { source, target } => {
                write!(
                    formatter,
                    "badly oriented arc from {source:?} to {target:?} (a place and a transition expected)"
                )
            }
            PnmlError::WeightUnsupported { weight } => {
                write!(formatter, "arc weight {weight:?} not supported (weight 1 only)")
            }
        }
    }
}

impl std::error::Error for PnmlError {}

// ---------------------------------------------------------------------------
// Minimal XML (read-only), bounded-size functions
// ---------------------------------------------------------------------------

/// XML node: element with attributes and children, or text.
#[derive(Clone, Debug, PartialEq, Eq)]
enum XmlNode {
    /// An element with its name, attributes and children.
    Element {
        /// Element name.
        name: String,
        /// Attributes of the element.
        attributes: BTreeMap<String, String>,
        /// Children of the element.
        children: Vec<XmlNode>,
    },
    /// A text chunk.
    Text(String),
}

/// Parses an XML document into an `XmlNode` tree.
fn parse_xml(document: &str) -> Result<XmlNode, PnmlError> {
    let characters: Vec<char> = document.chars().collect();
    let mut position = 0;
    let root = parse_element(&characters, &mut position)?;
    skip_whitespace(&characters, &mut position);
    if position != characters.len() {
        return Err(PnmlError::XmlMalformed {
            position,
            detail: "content after the root element".to_string(),
        });
    }
    Ok(root)
}

fn skip_whitespace(characters: &[char], position: &mut usize) {
    while *position < characters.len() && characters[*position].is_whitespace() {
        *position += 1;
    }
}

/// Reads an XML name (alphanumeric plus `_ - : .`).
fn read_name(characters: &[char], position: &mut usize) -> Result<String, PnmlError> {
    let start = *position;
    while *position < characters.len()
        && (characters[*position].is_alphanumeric()
            || matches!(characters[*position], '_' | '-' | ':' | '.'))
    {
        *position += 1;
    }
    if *position == start {
        return Err(PnmlError::XmlMalformed {
            position: *position,
            detail: "name expected".to_string(),
        });
    }
    Ok(characters[start..*position].iter().collect())
}

/// Reads a string between single or double quotes.
fn read_quoted_string(characters: &[char], position: &mut usize) -> Result<String, PnmlError> {
    let Some(&delimiter) = characters.get(*position) else {
        return Err(PnmlError::XmlMalformed {
            position: *position,
            detail: "quoted string expected".to_string(),
        });
    };
    if delimiter != '"' && delimiter != '\'' {
        return Err(PnmlError::XmlMalformed {
            position: *position,
            detail: "quoted string expected".to_string(),
        });
    }
    *position += 1;
    let start = *position;
    while *position < characters.len() && characters[*position] != delimiter {
        *position += 1;
    }
    if *position >= characters.len() {
        return Err(PnmlError::XmlMalformed {
            position: *position,
            detail: "unterminated string".to_string(),
        });
    }
    let value: String = characters[start..*position].iter().collect();
    *position += 1;
    Ok(value)
}

fn expect_char(characters: &[char], position: &mut usize, expected: char) -> Result<(), PnmlError> {
    match characters.get(*position) {
        Some(&found) if found == expected => {
            *position += 1;
            Ok(())
        }
        _ => Err(PnmlError::XmlMalformed {
            position: *position,
            detail: format!("'{expected}' expected"),
        }),
    }
}

/// Skips to the next `>` (prologue, comments, truncated CDATA -
/// entities are not decoded, see the module doc).
fn skip_past(characters: &[char], position: &mut usize, target: char) {
    while *position < characters.len() && characters[*position] != target {
        *position += 1;
    }
    if *position < characters.len() {
        *position += 1;
    }
}

/// Reads the opening tag `<name attr="v">` or `<name .../>`.
/// Returns the name, the attributes and whether the tag closes itself.
fn read_opening_tag(
    characters: &[char],
    position: &mut usize,
) -> Result<(String, BTreeMap<String, String>, bool), PnmlError> {
    *position += 1; // '<'
    let name = read_name(characters, position)?;
    let mut attributes = BTreeMap::new();
    loop {
        skip_whitespace(characters, position);
        let Some(&found) = characters.get(*position) else {
            return Err(PnmlError::XmlMalformed {
                position: *position,
                detail: format!("unclosed tag <{name}>"),
            });
        };
        match found {
            '/' => {
                *position += 1;
                expect_char(characters, position, '>')?;
                return Ok((name, attributes, true));
            }
            '>' => {
                *position += 1;
                return Ok((name, attributes, false));
            }
            _ => {
                let key = read_name(characters, position)?;
                skip_whitespace(characters, position);
                expect_char(characters, position, '=')?;
                skip_whitespace(characters, position);
                let value = read_quoted_string(characters, position)?;
                attributes.insert(key, value);
            }
        }
    }
}

/// Reads a text chunk up to the next `<`.
fn read_text(characters: &[char], position: &mut usize) -> String {
    let start = *position;
    while *position < characters.len() && characters[*position] != '<' {
        *position += 1;
    }
    characters[start..*position]
        .iter()
        .collect::<String>()
        .trim()
        .to_string()
}

/// Reads the closing tag `</name>` and checks the match.
fn read_closing_tag(characters: &[char], position: &mut usize, name: &str) -> Result<(), PnmlError> {
    *position += 2; // '</'
    let closing_name = read_name(characters, position)?;
    if closing_name != name {
        return Err(PnmlError::XmlMalformed {
            position: *position,
            detail: format!("closing </{closing_name}> for <{name}>"),
        });
    }
    expect_char(characters, position, '>')
}

/// Parses a complete element (recursive).
fn parse_element(characters: &[char], position: &mut usize) -> Result<XmlNode, PnmlError> {
    skip_whitespace(characters, position);
    if characters.get(*position) != Some(&'<') {
        return Err(PnmlError::XmlMalformed {
            position: *position,
            detail: "element expected".to_string(),
        });
    }
    // Prologue or comment: skip, retry.
    if matches!(characters.get(*position + 1), Some('?') | Some('!')) {
        skip_past(characters, position, '>');
        return parse_element(characters, position);
    }
    let (name, attributes, self_closing) = read_opening_tag(characters, position)?;
    if self_closing {
        return Ok(XmlNode::Element {
            name,
            attributes,
            children: Vec::new(),
        });
    }
    let children = parse_children(characters, position, &name)?;
    Ok(XmlNode::Element {
        name,
        attributes,
        children,
    })
}

/// Parses the children of an element up to its closing tag.
fn parse_children(
    characters: &[char],
    position: &mut usize,
    name: &str,
) -> Result<Vec<XmlNode>, PnmlError> {
    let mut children = Vec::new();
    loop {
        skip_whitespace(characters, position);
        let Some(&found) = characters.get(*position) else {
            return Err(PnmlError::XmlMalformed {
                position: *position,
                detail: format!("end of document inside <{name}>"),
            });
        };
        if found == '<' {
            if characters.get(*position + 1) == Some(&'/') {
                read_closing_tag(characters, position, name)?;
                return Ok(children);
            }
            children.push(parse_element(characters, position)?);
        } else {
            let text = read_text(characters, position);
            if !text.is_empty() {
                children.push(XmlNode::Text(text));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// PNML model
// ---------------------------------------------------------------------------

/// Place of a Petri net.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// Identifier of the place.
    pub identifier: PlaceId,
    /// Optional human-readable name.
    pub name: Option<String>,
    /// Initial marking (token count).
    pub initial_marking: u64,
}

/// Transition of a Petri net.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transition {
    /// Identifier of the transition.
    pub identifier: TransitionId,
    /// Optional human-readable name.
    pub name: Option<String>,
}

/// Oriented arc between a place and a transition (weight 1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arc {
    /// Source node of the arc.
    pub source: NodeId,
    /// Target node of the arc.
    pub target: NodeId,
}

/// Raw PNML document, distinct type at the boundary (ADR-0006).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PnmlDocument(pub String);

/// Petri net read from PNML.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkPetri {
    /// Places of the net, in document order (the index is the bit of
    /// the charge).
    pub places: Vec<Place>,
    /// Transitions of the net, in document order.
    pub transitions: Vec<Transition>,
    /// Arcs of the net.
    pub arcs: Vec<Arc>,
}

impl NetworkPetri {
    /// Reads a complete PNML document.
    pub fn from_pnml(document: &PnmlDocument) -> Result<NetworkPetri, PnmlError> {
        let root = parse_xml(&document.0)?;
        let XmlNode::Element { name, children, .. } = &root else {
            return Err(PnmlError::ElementUnexpected {
                expected: ELEMENT_PNML,
                found: "text".to_string(),
            });
        };
        if name != ELEMENT_PNML {
            return Err(PnmlError::ElementUnexpected {
                expected: ELEMENT_PNML,
                found: name.clone(),
            });
        }
        let net = children
            .iter()
            .find_map(|child| match child {
                XmlNode::Element { name, children, .. } if name == ELEMENT_NET => Some(children),
                _ => None,
            })
            .ok_or_else(|| PnmlError::ElementUnexpected {
                expected: ELEMENT_NET,
                found: "nothing".to_string(),
            })?;
        let mut places = Vec::new();
        let mut transitions = Vec::new();
        let mut raw_arcs = Vec::new();
        // MCC models nest the places, transitions and arcs inside
        // `page` elements: the pages are flattened (single-page nets
        // are the common case).
        let mut elements: Vec<&XmlNode> = Vec::new();
        for child in net {
            if let XmlNode::Element { name, children, .. } = child
                && name == ELEMENT_PAGE
            {
                elements.extend(children.iter());
                continue;
            }
            elements.push(child);
        }
        for child in elements {
            let XmlNode::Element {
                name,
                attributes,
                children,
            } = child
            else {
                continue;
            };
            match name.as_str() {
                ELEMENT_PLACE => places.push(parse_place(attributes, children)?),
                ELEMENT_TRANSITION => transitions.push(parse_transition(attributes, children)?),
                ELEMENT_ARC => raw_arcs.push(parse_arc(attributes)?),
                _ => {}
            }
        }
        let arcs = resolve_arcs(&places, &transitions, &raw_arcs)?;
        Ok(NetworkPetri {
            places,
            transitions,
            arcs,
        })
    }

    /// Number of places of the net.
    pub fn place_count(&self) -> usize {
        self.places.len()
    }

    /// Number of transitions of the net.
    pub fn transition_count(&self) -> usize {
        self.transitions.len()
    }

    /// Index of a place from its identifier.
    pub fn place_index(&self, identifier: &PlaceId) -> Option<usize> {
        self.places
            .iter()
            .position(|place| &place.identifier == identifier)
    }
}

/// Raw arc as read (identifiers not yet resolved).
struct ArcRaw {
    /// Source identifier, unresolved.
    source: String,
    /// Target identifier, unresolved.
    target: String,
}

/// Resolves arc identifiers into `NodeId` values and checks that
/// each arc links a place and a transition whose both ends exist.
fn resolve_arcs(
    places: &[Place],
    transitions: &[Transition],
    raw_arcs: &[ArcRaw],
) -> Result<Vec<Arc>, PnmlError> {
    raw_arcs
        .iter()
        .map(|raw| resolve_arc(places, transitions, raw))
        .collect()
}

fn resolve_arc(places: &[Place], transitions: &[Transition], raw: &ArcRaw) -> Result<Arc, PnmlError> {
    let source = resolve_node(places, transitions, &raw.source);
    let target = resolve_node(places, transitions, &raw.target);
    let (source, target) = match (source, target) {
        (Some(source), Some(target)) => (source, target),
        _ => {
            return Err(PnmlError::ArcToUnknown {
                source: raw.source.clone(),
                target: raw.target.clone(),
            });
        }
    };
    let badly_oriented = matches!(
        (&source, &target),
        (NodeId::Place(_), NodeId::Place(_)) | (NodeId::Transition(_), NodeId::Transition(_))
    );
    if badly_oriented {
        return Err(PnmlError::MisorientedArc {
            source: raw.source.clone(),
            target: raw.target.clone(),
        });
    }
    Ok(Arc { source, target })
}

fn resolve_node(places: &[Place], transitions: &[Transition], identifier: &str) -> Option<NodeId> {
    if places.iter().any(|place| place.identifier.0 == identifier) {
        return Some(NodeId::Place(PlaceId(identifier.to_string())));
    }
    if transitions
        .iter()
        .any(|transition| transition.identifier.0 == identifier)
    {
        return Some(NodeId::Transition(TransitionId(identifier.to_string())));
    }
    None
}

fn mandatory_attribute(
    attributes: &BTreeMap<String, String>,
    element: &'static str,
    name: &'static str,
) -> Result<String, PnmlError> {
    attributes
        .get(name)
        .cloned()
        .ok_or(PnmlError::AttributeMissing { element, attribute: name })
}

/// Text of a `<name><text>...</text></name>` or
/// `<initialMarking><text>...</text></initialMarking>` element: the
/// text is either a direct child, or inside a `text` sub-element.
fn read_annotation_text(children: &[XmlNode], element: &str) -> Option<String> {
    for child in children {
        let XmlNode::Element { name, children, .. } = child else {
            continue;
        };
        if name != element {
            continue;
        }
        return children.iter().find_map(text_direct_or_in_text);
    }
    None
}

fn text_direct_or_in_text(node: &XmlNode) -> Option<String> {
    match node {
        XmlNode::Text(text) => Some(text.clone()),
        XmlNode::Element { name, children, .. } if name == ELEMENT_TEXT => children
            .iter()
            .find_map(|child| match child {
                XmlNode::Text(text) => Some(text.clone()),
                _ => None,
            }),
        _ => None,
    }
}

fn optional_name(children: &[XmlNode]) -> Option<String> {
    read_annotation_text(children, ELEMENT_NAME)
}

fn parse_place(
    attributes: &BTreeMap<String, String>,
    children: &[XmlNode],
) -> Result<Place, PnmlError> {
    let identifier = PlaceId(mandatory_attribute(
        attributes,
        ELEMENT_PLACE,
        ATTRIBUTE_ID,
    )?);
    let name = optional_name(children);
    let initial_marking = match read_annotation_text(children, ELEMENT_MARKING) {
        Some(text) => text.parse::<u64>().map_err(|_| PnmlError::NumberInvalid {
            element: ELEMENT_MARKING,
            text,
        })?,
        None => 0,
    };
    Ok(Place {
        identifier,
        name,
        initial_marking,
    })
}

fn parse_transition(
    attributes: &BTreeMap<String, String>,
    children: &[XmlNode],
) -> Result<Transition, PnmlError> {
    let identifier = TransitionId(mandatory_attribute(
        attributes,
        ELEMENT_TRANSITION,
        ATTRIBUTE_ID,
    )?);
    let name = optional_name(children);
    Ok(Transition { identifier, name })
}

fn parse_arc(attributes: &BTreeMap<String, String>) -> Result<ArcRaw, PnmlError> {
    if let Some(weight) = attributes.get(ATTRIBUTE_WEIGHT)
        && weight != WEIGHT_ACCEPTED
    {
        return Err(PnmlError::WeightUnsupported {
            weight: weight.clone(),
        });
    }
    let source = mandatory_attribute(attributes, ELEMENT_ARC, ATTRIBUTE_SOURCE)?;
    let target = mandatory_attribute(attributes, ELEMENT_ARC, ATTRIBUTE_TARGET)?;
    Ok(ArcRaw { source, target })
}
