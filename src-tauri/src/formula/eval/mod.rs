//! Formula parser and evaluator.
//!
//! Provides formula parsing and evaluation capabilities for
//! integer and floating-point expressions with buffer data substitution.
//!
//! # Main API Functions
//!
//! - [`eval_value`]: Parses and evaluates a formula with buffer data
//! - [`eval_check`]: Checks a conditional expression against buffer data
//!
//! # Examples
//!
//! ```ignore
//! use crate::formula::eval::{eval_value, eval_check};
//!
//! let buffer = vec![0x05, 0x10, 0xFF];
//!
//! // Parse an integer formula
//! let result = eval_value("i(b{0}+5)", &buffer, 0).unwrap();
//! assert_eq!(result, "10");
//!
//! // Check a condition
//! let matches = eval_check("i", "b{0}?>3", &buffer).unwrap();
//! assert!(matches);
//! ```ignore

mod types;
mod error;
mod utils;
mod parser;
mod evaluator;
mod buffer;
#[cfg(test)]
mod suites;

// Re-export only the error types for user error handling
pub use error::{ParseError, CheckError};

// Internal imports
use error::{ParseResult, CheckResult};
use types::{FormulaType, ComparisonOp};
use utils::hex_to_decimal;

/// Parses and evaluates a formula with buffer data substitution
///
/// # Arguments
///
/// * `formula` - Formula string starting with 'I' (integer) or 'F' (float)
/// * `buffer_data` - Byte slice containing data for substitution
/// * `decimals` - Number of decimal places for float formatting (ignored for integers)
///
/// # Returns
///
/// Result containing the evaluated value as a string, or a ParseError
///
/// # Examples
///
/// ```ignore
/// use crate::formula::eval::eval_value;
///
/// let buffer = vec![0x05, 0x10];
/// let result = eval_value("i(b{0}+b{1})", &buffer, 0).unwrap();
/// assert_eq!(result, "21"); // 5 + 16 = 21
/// ```ignore
///
/// ```ignore
/// use crate::formula::eval::eval_value;
///
/// let buffer = vec![0x0A, 0x14];
/// let result = eval_value("f((b{0}+b{1})/2.0)", &buffer, 2).unwrap();
/// assert_eq!(result, "15.00"); // (10 + 20) / 2.0 = 15.0
/// ```ignore
pub fn eval_value(formula: &str, buffer_data: &[u8], decimals: i32) -> ParseResult<String> {
    // Validate input
    if formula.is_empty() {
        return Err(ParseError::EvaluationError("Empty formula".to_string()));
    }

    // Extract and validate formula type
    let formula_type_char = formula.chars().next().unwrap().to_ascii_uppercase();
    let formula_type = FormulaType::from_char(formula_type_char)
        .ok_or_else(|| ParseError::EvaluationError(
            format!("Invalid formula type: '{}'. Expected 'I' or 'F'", formula_type_char)
        ))?;

    // Extract the formula body (everything after the type character)
    let formula_body = &formula[1..];

    // Validate parentheses are balanced
    parser::validator::validate_parentheses(formula_body)?;

    // Remove all spaces from the formula (spaces are insignificant)
    let formula_body = utils::remove_spaces(formula_body);

    // Validate allowed characters for the formula type
    parser::validator::check_chars(&formula_body, formula_type)?;

    // Validate operand placement
    parser::validator::validate_operand_placement(&formula_body)?;

    // Validate decimal points for float formulas
    if formula_type == FormulaType::Float {
        parser::validator::validate_decimal_points(&formula_body)?;
    }

    // Create a mutable copy for evaluation
    // Auto-wrap in parentheses if not already wrapped to ensure proper evaluation.
    // This allows both formats: "I(b{0}+5)" and "Ib{0}+5" (legacy)
    // Recommended format is "I(...)" with explicit parentheses.
    let mut formula_str = if formula_body.starts_with('(') && formula_body.ends_with(')') {
        formula_body.to_string()
    } else {
        format!("({})", formula_body)
    };    // Route to appropriate evaluator based on type
    let result = match formula_type {
        FormulaType::Integer => {
            evaluator::integer::evaluate_integer_expression(&mut formula_str, buffer_data)?
        }
        FormulaType::Float => {
            evaluator::float::evaluate_float_expression(&mut formula_str, buffer_data)?
        }
    };

    // Format the result
    let formatted = if formula_type == FormulaType::Float && decimals >= 0 {
        // Parse as float and format with specified decimal places
        let value: f64 = result.trim().parse()
            .map_err(|_| ParseError::EvaluationError(
                format!("Failed to parse float result: '{}'", result)
            ))?;
        format!("{:.prec$}", value, prec = decimals as usize)
    } else {
        // Integer or unformatted float
        result.trim().to_string()
    };

    Ok(formatted)
}

/// Checks a conditional expression against buffer data
///
/// The condition format is: `<expression>?<operator><value>`
///
/// # Arguments
///
/// * `formula_type` - "I" for integer or "F" for float
/// * `condition` - Conditional expression (e.g., "b{0}?>=10" or "(b{0}+5)?>10")
/// * `buffer_data` - Byte slice containing data for substitution
///
/// # Returns
///
/// Result containing true if condition is met, false otherwise, or a CheckError
///
/// # Examples
///
/// ```ignore
/// use crate::formula::eval::eval_check;
///
/// let buffer = vec![0x0A]; // 10 in decimal
/// let result = eval_check("i", "b{0}?>5", &buffer).unwrap();
/// assert!(result);
/// ```ignore
///
/// ```ignore
/// use crate::formula::eval::eval_check;
///
/// let buffer = vec![0x05];
/// let result = eval_check("i", "b{0}?==5", &buffer).unwrap();
/// assert!(result);
/// ```ignore
pub fn eval_check(formula_type: &str, condition: &str, buffer_data: &[u8]) -> CheckResult<bool> {
    // Validate formula type
    if formula_type.is_empty() {
        return Err(CheckError::InvalidConditionFormat("Empty formula type".to_string()));
    }

    let type_char = formula_type.chars().next().unwrap().to_ascii_uppercase();
    let ftype = FormulaType::from_char(type_char)
        .ok_or_else(|| CheckError::InvalidConditionFormat(
            format!("Invalid formula type: '{}'. Expected 'I' or 'F'", type_char)
        ))?;

    // Remove all spaces from condition
    let condition_clean: String = condition.chars().filter(|c| *c != ' ').collect();

    // Find the comparison operator (look for ? followed by comparison)
    // Operators: ?==, ?!=, ?>, ?<, ?>=, ?<=
    let (left_expr, op, right_expr) = parse_condition(&condition_clean)?;

    // Evaluate the left expression
    // Auto-wrap in parentheses if needed for proper evaluation
    let mut left_formula = if left_expr.starts_with('(') && left_expr.ends_with(')') {
        left_expr.to_string()
    } else {
        format!("({})", left_expr)
    };

    let left_result = match ftype {
        FormulaType::Integer => {
            evaluator::integer::evaluate_integer_expression(&mut left_formula, buffer_data)
                .map_err(|e| CheckError::EvaluationFailed(format!("Left expression: {}", e)))?
        }
        FormulaType::Float => {
            evaluator::float::evaluate_float_expression(&mut left_formula, buffer_data)
                .map_err(|e| CheckError::EvaluationFailed(format!("Left expression: {}", e)))?
        }
    };

    // Parse the right value (it's already a number or hex value)
    let mut right_formula = right_expr.to_string();

    // Check if right side is hex
    if right_formula.starts_with('$') {
        // Convert hex to decimal for evaluation
        hex_to_decimal(&mut right_formula)
            .map_err(|e| CheckError::EvaluationFailed(format!("Right value hex: {}", e)))?;
    }

    // Parse values as floats for comparison
    let left_value: f64 = left_result.trim().parse()
        .map_err(|_| CheckError::EvaluationFailed(
            format!("Failed to parse left value: '{}'", left_result)
        ))?;

    let right_value: f64 = right_formula.trim().parse()
        .map_err(|_| CheckError::EvaluationFailed(
            format!("Failed to parse right value: '{}'", right_formula)
        ))?;

    // Perform the comparison
    let result = op.evaluate(left_value, right_value);
    Ok(result)
}

/// Parses a condition string into left expression, operator, and right value
///
/// # Arguments
///
/// * `condition` - The condition string (e.g., "b{0}+5?>=10")
///
/// # Returns
///
/// Tuple of (left_expression, operator, right_value)
fn parse_condition(condition: &str) -> CheckResult<(&str, ComparisonOp, &str)> {
    // Find the ? which marks the start of the comparison operator
    let question_pos = condition.find('?')
        .ok_or_else(|| CheckError::InvalidConditionFormat(
            "No comparison operator found (expected ?==, ?!=, ?>, ?<, ?>=, or ?<=)".to_string()
        ))?;

    let left_expr = &condition[..question_pos];
    let op_and_right = &condition[question_pos + 1..];

    // Parse the operator
    let (op, right_start) = if op_and_right.starts_with("==") {
        (ComparisonOp::Equal, 2)
    } else if op_and_right.starts_with("!=") {
        (ComparisonOp::NotEqual, 2)
    } else if op_and_right.starts_with(">=") {
        (ComparisonOp::GreaterEq, 2)
    } else if op_and_right.starts_with("<=") {
        (ComparisonOp::LessEq, 2)
    } else if op_and_right.starts_with("<<") {
        (ComparisonOp::StrictLess, 2)
    } else if op_and_right.starts_with(">>") {
        (ComparisonOp::StrictGreater, 2)
    } else if op_and_right.starts_with('>') {
        (ComparisonOp::Greater, 1)
    } else if op_and_right.starts_with('<') {
        (ComparisonOp::Less, 1)
    } else {
        return Err(CheckError::InvalidConditionFormat(
            format!("Invalid comparison operator in: '{}'", op_and_right)
        ));
    };

    let right_expr = &op_and_right[right_start..];

    if left_expr.is_empty() {
        return Err(CheckError::InvalidConditionFormat(
            "Empty left expression".to_string()
        ));
    }

    if right_expr.is_empty() {
        return Err(CheckError::InvalidConditionFormat(
            "Empty right value".to_string()
        ));
    }

    Ok((left_expr, op, right_expr))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_library_smoke() {
        // Basic smoke test to ensure library API is accessible
        let buffer = vec![0x05];
        assert!(eval_value("i(b{0})", &buffer, 0).is_ok());
        assert!(eval_check("i", "b{0}?==5", &buffer).is_ok());
    }
}
