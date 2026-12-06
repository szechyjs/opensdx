//! Core types for formula parsing and evaluation

/// Represents the type of formula being processed
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormulaType {
    /// Integer formula (prefix 'I')
    Integer,
    /// Floating-point formula (prefix 'F')
    Float,
}

impl FormulaType {
    /// Parse formula type from a character
    pub fn from_char(c: char) -> Option<Self> {
        match c.to_ascii_uppercase() {
            'I' => Some(FormulaType::Integer),
            'F' => Some(FormulaType::Float),
            _ => None,
        }
    }
}

/// Comparison operators supported in conditional expressions
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComparisonOp {
    /// Equal (==)
    Equal,
    /// Not equal (!=)
    NotEqual,
    /// Less than (<)
    Less,
    /// Greater than (>)
    Greater,
    /// Less than or equal (<=)
    LessEq,
    /// Greater than or equal (>=)
    GreaterEq,
    /// Strict less than (<<) - same as Less but with double symbol
    StrictLess,
    /// Strict greater than (>>) - same as Greater but with double symbol
    StrictGreater,
}

impl ComparisonOp {
    /// Evaluate the comparison
    pub fn evaluate(self, left: f64, right: f64) -> bool {
        match self {
            ComparisonOp::Equal => left == right,
            ComparisonOp::NotEqual => left != right,
            ComparisonOp::Less => left < right,
            ComparisonOp::Greater => left > right,
            ComparisonOp::LessEq => left <= right,
            ComparisonOp::GreaterEq => left >= right,
            ComparisonOp::StrictLess => left < right,
            ComparisonOp::StrictGreater => left > right,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_formula_type_from_char() {
        assert_eq!(FormulaType::from_char('I'), Some(FormulaType::Integer));
        assert_eq!(FormulaType::from_char('i'), Some(FormulaType::Integer));
        assert_eq!(FormulaType::from_char('F'), Some(FormulaType::Float));
        assert_eq!(FormulaType::from_char('f'), Some(FormulaType::Float));
        assert_eq!(FormulaType::from_char('X'), None);
    }

    #[test]
    fn test_comparison_op_evaluate() {
        assert!(ComparisonOp::Equal.evaluate(5.0, 5.0));
        assert!(!ComparisonOp::Equal.evaluate(5.0, 6.0));

        assert!(ComparisonOp::NotEqual.evaluate(5.0, 6.0));
        assert!(!ComparisonOp::NotEqual.evaluate(5.0, 5.0));

        assert!(ComparisonOp::Less.evaluate(5.0, 6.0));
        assert!(!ComparisonOp::Less.evaluate(6.0, 5.0));

        assert!(ComparisonOp::Greater.evaluate(6.0, 5.0));
        assert!(!ComparisonOp::Greater.evaluate(5.0, 6.0));

        assert!(ComparisonOp::LessEq.evaluate(5.0, 5.0));
        assert!(ComparisonOp::LessEq.evaluate(5.0, 6.0));

        assert!(ComparisonOp::GreaterEq.evaluate(5.0, 5.0));
        assert!(ComparisonOp::GreaterEq.evaluate(6.0, 5.0));
    }
}
