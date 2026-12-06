/// Error types for formula parsing and evaluation
use thiserror::Error;

/// Errors that can occur during formula parsing and evaluation
#[derive(Debug, Error, Clone, PartialEq)]
pub enum ParseError {
    #[error("Invalid character at position {pos}: '{ch}' (0x{code:02x})")]
    InvalidCharacter { pos: usize, ch: char, code: u32 },

    #[error("Unbalanced parentheses")]
    UnbalancedParentheses,

    #[error("Invalid formula type: '{0}'. Expected 'I' (Integer) or 'F' (Float)")]
    InvalidFormulaType(String),

    #[error("Buffer substitution error: {0}")]
    BufferSubstitutionError(String),

    #[error("Buffer access out of bounds: offset {offset}, buffer size {size}")]
    BufferOutOfBounds { offset: usize, size: usize },

    #[error("Invalid buffer pattern: {0}")]
    InvalidBufferPattern(String),

    #[error("Evaluation error: {0}")]
    EvaluationError(String),

    #[error("Division by zero")]
    DivisionByZero,

    #[error("Invalid hexadecimal value: {0}")]
    InvalidHexValue(String),

    #[error("Invalid operator placement: {0}")]
    InvalidOperatorPlacement(String),

    #[error("Invalid operand: {0}")]
    InvalidOperand(String),

    #[error("Empty formula")]
    EmptyFormula,

    #[error("Invalid power operation: {0}")]
    InvalidPowerOperation(String),

    #[error("Invalid decimal point placement")]
    InvalidDecimalPoint,

    #[error("Bitwise operators not allowed in float expressions")]
    BitwiseInFloat,

    #[error("Parse integer error: {0}")]
    ParseIntError(String),

    #[error("Parse float error: {0}")]
    ParseFloatError(String),
}

/// Errors that can occur during conditional checking
#[derive(Debug, Error, Clone, PartialEq)]
pub enum CheckError {
    #[error("Invalid comparison operator: '{0}'")]
    InvalidOperator(String),

    #[error("Invalid condition format: {0}")]
    InvalidConditionFormat(String),

    #[error("Missing comparison value")]
    MissingComparisonValue,

    #[error("Evaluation failed: {0}")]
    EvaluationFailed(String),

    #[error(transparent)]
    ParseError(#[from] ParseError),
}

/// Result type for parsing operations
pub type ParseResult<T> = Result<T, ParseError>;

/// Result type for checking operations
pub type CheckResult<T> = Result<T, CheckError>;
