//! Typed error of the lang boundary (ADR-0103, decision 6): the
//! schema operations fail typed at the boundary, the cause preserved
//! in the variant - the lang side never panics on data (M2-6, issue
//! #18).

use std::error::Error;
use std::fmt;

/// Error of the reference schema operations.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum LangError {
    /// The value does not belong to the schema it was read against:
    /// no decomposition exists for it.
    UntypedValue,
    /// A compiled sequence is ill-formed: the required end marker is
    /// missing, the positions are not contiguous, a key trails past
    /// the marker, or an unfolding runs past the length bound.
    IllFormedSequence,
}

impl fmt::Display for LangError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LangError::UntypedValue => {
                write!(f, "the value does not read through the schema")
            }
            LangError::IllFormedSequence => {
                write!(
                    f,
                    "the compiled sequence is ill-formed: the required end marker \
                     is missing, the positions are not contiguous, or the \
                     unfolding runs past the bound"
                )
            }
        }
    }
}

impl Error for LangError {}

#[cfg(test)]
mod tests {
    use super::LangError;

    #[test]
    fn test_lang_error_names_its_cause() {
        assert_eq!(
            LangError::UntypedValue.to_string(),
            "the value does not read through the schema"
        );
        assert!(
            LangError::IllFormedSequence
                .to_string()
                .contains("end marker")
        );
        let error: &dyn std::error::Error = &LangError::UntypedValue;
        assert_eq!(
            error.to_string(),
            "the value does not read through the schema"
        );
    }
}
