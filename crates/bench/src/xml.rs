//! Minimal read-only XML reader (M2-15, issue #27).
//!
//! A hand-rolled, dependency-free XML parser, sufficient for the PNML
//! documents of the Model Checking Contest: elements, attributes and
//! text chunks; the prologue and comments are skipped; entities are
//! not decoded. The reader carries no PNML semantics - [`crate::pnml`]
//! reads the net structure from the [`XmlNode`] tree built here.

use std::collections::BTreeMap;

/// Typed error of the minimal XML reader: a position and a detail.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct XmlError {
    /// Position of the offending character.
    pub position: usize,
    /// Detail of the malformation.
    pub detail: String,
}

impl std::fmt::Display for XmlError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "malformed XML at position {}: {}",
            self.position, self.detail
        )
    }
}

impl std::error::Error for XmlError {}

// ---------------------------------------------------------------------------
// Minimal XML (read-only), bounded-size functions
// ---------------------------------------------------------------------------

/// XML node: element with attributes and children, or text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum XmlNode {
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
pub fn parse_xml(document: &str) -> Result<XmlNode, XmlError> {
    let characters: Vec<char> = document.chars().collect();
    let mut position = 0;
    let root = parse_element(&characters, &mut position)?;
    skip_whitespace(&characters, &mut position);
    if position != characters.len() {
        return Err(XmlError {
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
fn read_name(characters: &[char], position: &mut usize) -> Result<String, XmlError> {
    let start = *position;
    while *position < characters.len()
        && (characters[*position].is_alphanumeric()
            || matches!(characters[*position], '_' | '-' | ':' | '.'))
    {
        *position += 1;
    }
    if *position == start {
        return Err(XmlError {
            position: *position,
            detail: "name expected".to_string(),
        });
    }
    Ok(characters[start..*position].iter().collect())
}

/// Reads a string between single or double quotes.
fn read_quoted_string(characters: &[char], position: &mut usize) -> Result<String, XmlError> {
    let Some(&delimiter) = characters.get(*position) else {
        return Err(XmlError {
            position: *position,
            detail: "quoted string expected".to_string(),
        });
    };
    if delimiter != '"' && delimiter != '\'' {
        return Err(XmlError {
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
        return Err(XmlError {
            position: *position,
            detail: "unterminated string".to_string(),
        });
    }
    let value: String = characters[start..*position].iter().collect();
    *position += 1;
    Ok(value)
}

fn expect_char(characters: &[char], position: &mut usize, expected: char) -> Result<(), XmlError> {
    match characters.get(*position) {
        Some(&found) if found == expected => {
            *position += 1;
            Ok(())
        }
        _ => Err(XmlError {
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
) -> Result<(String, BTreeMap<String, String>, bool), XmlError> {
    *position += 1; // '<'
    let name = read_name(characters, position)?;
    let mut attributes = BTreeMap::new();
    loop {
        skip_whitespace(characters, position);
        let Some(&found) = characters.get(*position) else {
            return Err(XmlError {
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
fn read_closing_tag(characters: &[char], position: &mut usize, name: &str) -> Result<(), XmlError> {
    *position += 2; // '</'
    let closing_name = read_name(characters, position)?;
    if closing_name != name {
        return Err(XmlError {
            position: *position,
            detail: format!("closing </{closing_name}> for <{name}>"),
        });
    }
    expect_char(characters, position, '>')
}

/// Parses a complete element (recursive).
fn parse_element(characters: &[char], position: &mut usize) -> Result<XmlNode, XmlError> {
    skip_whitespace(characters, position);
    if characters.get(*position) != Some(&'<') {
        return Err(XmlError {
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
) -> Result<Vec<XmlNode>, XmlError> {
    let mut children = Vec::new();
    loop {
        skip_whitespace(characters, position);
        let Some(&found) = characters.get(*position) else {
            return Err(XmlError {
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
