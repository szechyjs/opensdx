//! Float expression evaluation
//!
//! This module handles the evaluation of floating-point expressions.
//!
//! Supported operations:
//! - Arithmetic: +, -, *, /
//! - Bitwise: &, |, ^, <<, >> (operands must be whole numbers, e.g. a masked
//!   buffer byte; the result feeds the surrounding float arithmetic)
//! - Power operations: p{base,exp}
//! - Buffer substitution: b{}, s{}
//! - Hex conversion: $XX

use crate::formula::eval::error::{ParseError, ParseResult};
use crate::formula::eval::buffer::substitute_buffer_data;
use crate::formula::eval::crt::format_fixed;
use crate::formula::eval::utils::{hex_to_decimal, remove_double_tildes, remove_innermost_parentheses, simplify_consecutive_signs};
use crate::formula::eval::evaluator::integer::{evaluate_bit_shifts, evaluate_bitwise_logical};
use crate::formula::eval::evaluator::operators::evaluate_power_operation;
use crate::formula::eval::types::FormulaType;

/// Evaluates arithmetic operations within the innermost parentheses for float expressions.
///
/// This function handles multiplication, division, addition, and subtraction
/// with proper operator precedence (multiplication and division before addition and subtraction).
///
/// # Arguments
///
/// * `formula` - A mutable reference to the formula string to evaluate
///
/// # Returns
///
/// * `Ok(())` if evaluation succeeds
/// * `Err(ParseError)` if the expression is invalid
///
/// # Examples
///
/// This function is internal. See the public `eval_value` function for usage examples.
pub fn evaluate_arithmetic_in_parens(formula: &mut String) -> ParseResult<()> {
    loop {
        // Find the innermost parentheses
        let start = match formula.rfind('(') {
            Some(pos) => pos,
            None => return Ok(()), // No more parentheses
        };

        let end = match formula[start..].find(')') {
            Some(pos) => start + pos,
            None => return Err(ParseError::UnbalancedParentheses),
        };

        let expr = &formula[start + 1..end];

        // First, handle multiplication and division (higher precedence)
        if let Some(result) = evaluate_mul_div(expr)? {
            formula.replace_range(start..=end, &format!("({})", result));
            continue;
        }

        // Then handle addition and subtraction (lower precedence)
        if let Some(result) = evaluate_add_sub(expr)? {
            formula.replace_range(start..=end, &format!("({})", result));
            continue;
        }

        // No operations found, remove the parentheses
        let expr_copy = expr.to_string();
        formula.replace_range(start..=end, &expr_copy);
    }
}

/// Evaluates multiplication and division operations in an expression.
///
/// Returns Some(result) if an operation was performed, None otherwise.
fn evaluate_mul_div(expr: &str) -> ParseResult<Option<String>> {
    // Look for * or / operators, scanning right to left for left-to-right evaluation
    let mut pos = 0;
    let chars: Vec<char> = expr.chars().collect();

    while pos < chars.len() {
        if chars[pos] == '*' || chars[pos] == '/' {
            let op = chars[pos];

            // Extract left operand
            let left_start = find_operand_start(&chars, pos);
            let left_str = chars[left_start..pos].iter().collect::<String>();
            let left = parse_float(&left_str)?;

            // Extract right operand
            let right_end = find_operand_end(&chars, pos + 1);
            let right_str = chars[pos + 1..right_end].iter().collect::<String>();
            let right = parse_float(&right_str)?;

            // Perform operation
            let result = match op {
                '*' => left * right,
                '/' => {
                    if right == 0.0 {
                        return Err(ParseError::DivisionByZero);
                    }
                    left / right
                }
                _ => unreachable!(),
            };

            // Build result string
            let mut result_expr = String::new();
            if left_start > 0 {
                result_expr.push_str(&chars[0..left_start].iter().collect::<String>());
            }
            result_expr.push_str(&format_fixed(result, 6));
            if right_end < chars.len() {
                result_expr.push_str(&chars[right_end..].iter().collect::<String>());
            }

            return Ok(Some(result_expr));
        }
        pos += 1;
    }

    Ok(None)
}

/// Evaluates addition and subtraction operations in an expression.
///
/// Returns Some(result) if an operation was performed, None otherwise.
fn evaluate_add_sub(expr: &str) -> ParseResult<Option<String>> {
    let mut pos = 0;
    let chars: Vec<char> = expr.chars().collect();

    while pos < chars.len() {
        // Skip if this is a sign at the start or after another operator
        if pos > 0 && (chars[pos] == '+' || chars[pos] == '-') {
            // Check if this is an operator (not a sign)
            let prev_char = chars[pos - 1];
            if prev_char.is_ascii_digit() || prev_char == '.' {
                let op = chars[pos];

                // Extract left operand
                let left_start = find_operand_start(&chars, pos);
                let left_str = chars[left_start..pos].iter().collect::<String>();
                let left = parse_float(&left_str)?;

                // Extract right operand
                let right_end = find_operand_end(&chars, pos + 1);
                let right_str = chars[pos + 1..right_end].iter().collect::<String>();
                let right = parse_float(&right_str)?;

                // Perform operation
                let result = match op {
                    '+' => left + right,
                    '-' => left - right,
                    _ => unreachable!(),
                };

                // Build result string
                let mut result_expr = String::new();
                if left_start > 0 {
                    result_expr.push_str(&chars[0..left_start].iter().collect::<String>());
                }
                result_expr.push_str(&format_fixed(result, 6));
                if right_end < chars.len() {
                    result_expr.push_str(&chars[right_end..].iter().collect::<String>());
                }

                return Ok(Some(result_expr));
            }
        }
        pos += 1;
    }

    Ok(None)
}

/// Finds the start position of an operand (scanning backwards from operator position).
fn find_operand_start(chars: &[char], op_pos: usize) -> usize {
    let mut pos = op_pos;

    // Skip backwards past digits and decimal point
    while pos > 0 {
        let prev = pos - 1;
        if chars[prev].is_ascii_digit() || chars[prev] == '.' {
            pos = prev;
        } else if chars[prev] == '-' || chars[prev] == '+' {
            // Check if this is a sign (not an operator)
            if prev == 0 {
                // Sign at start
                pos = prev;
                break;
            } else {
                let before_sign = chars[prev - 1];
                if before_sign == '+' || before_sign == '-' || before_sign == '*' || before_sign == '/' {
                    // This is a sign after an operator
                    pos = prev;
                    break;
                } else {
                    // This is an operator, stop here
                    break;
                }
            }
        } else {
            break;
        }
    }

    pos
}

/// Finds the end position of an operand (scanning forwards from after operator position).
fn find_operand_end(chars: &[char], start: usize) -> usize {
    let mut pos = start;

    // Handle leading sign
    if pos < chars.len() && (chars[pos] == '-' || chars[pos] == '+') {
        pos += 1;
    }

    // Scan forward past digits and decimal point
    while pos < chars.len() {
        if chars[pos].is_ascii_digit() || chars[pos] == '.' {
            pos += 1;
        } else {
            break;
        }
    }

    pos
}

/// Parses a string as a float, handling signs and validation.
fn parse_float(s: &str) -> ParseResult<f64> {
    s.trim()
        .parse::<f64>()
        .map_err(|_| ParseError::InvalidOperand(s.to_string()))
}

/// Evaluates a complete float expression.
///
/// This function orchestrates all the steps needed to evaluate a float expression,
/// including buffer substitution, hex conversion, power operations, and arithmetic.
///
/// # Arguments
///
/// * `formula` - A mutable reference to the formula string to evaluate
/// * `buffer_data` - A slice of bytes representing the buffer data for substitution
///
/// # Returns
///
/// * `Ok(String)` containing the final result if evaluation succeeds
/// * `Err(ParseError)` if the expression is invalid
///
/// # Examples
///
/// This function is internal. See the public `eval_value` function for usage examples.
pub fn evaluate_float_expression(formula: &mut String, buffer_data: &[u8]) -> ParseResult<String> {
    // Step 1: Remove double tildes (even though floats don't use bitwise NOT,
    // we should still handle this for consistency)
    remove_double_tildes(formula);

    // Step 2: Substitute buffer data (format as float)
    substitute_buffer_data(formula, buffer_data, FormulaType::Float)?;

    // Step 3: Convert hex to decimal
    hex_to_decimal(formula)?;

    // Step 4: Evaluate power operations (format as float)
    while formula.contains("p{") {
        evaluate_power_operation(formula, FormulaType::Float)?;
    }

    // Step 5: Loop to process parentheses
    while formula.contains('(') {
        // Simplify consecutive signs
        simplify_consecutive_signs(formula);

        evaluate_bit_shifts(formula)?;
        evaluate_bitwise_logical(formula, '&')?;
        evaluate_bitwise_logical(formula, '^')?;
        evaluate_bitwise_logical(formula, '|')?;

        // Evaluate arithmetic operations (with precedence)
        evaluate_arithmetic_in_parens(formula)?;

        // Remove innermost parentheses if they contain just a number
        remove_innermost_parentheses(formula);
    }

    // Final sign simplification
    simplify_consecutive_signs(formula);

    Ok(formula.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_float() {
        assert_eq!(parse_float("3.5").unwrap(), 3.5);
        assert_eq!(parse_float("-2.5").unwrap(), -2.5);
        assert_eq!(parse_float("+1.0").unwrap(), 1.0);
        assert!(parse_float("not_a_number").is_err());
    }

    #[test]
    fn test_arithmetic_addition() {
        let mut formula = String::from("(2.5+3.5)");
        evaluate_arithmetic_in_parens(&mut formula).unwrap();
        assert_eq!(formula, "6.000000");
    }

    #[test]
    fn test_arithmetic_subtraction() {
        let mut formula = String::from("(10.5-3.5)");
        evaluate_arithmetic_in_parens(&mut formula).unwrap();
        assert_eq!(formula, "7.000000");
    }

    #[test]
    fn test_arithmetic_multiplication() {
        let mut formula = String::from("(4.0*2.5)");
        evaluate_arithmetic_in_parens(&mut formula).unwrap();
        assert_eq!(formula, "10.000000");
    }

    #[test]
    fn test_arithmetic_division() {
        let mut formula = String::from("(10.0/2.0)");
        evaluate_arithmetic_in_parens(&mut formula).unwrap();
        assert_eq!(formula, "5.000000");
    }

    #[test]
    fn test_division_by_zero() {
        let mut formula = String::from("(5.0/0.0)");
        let result = evaluate_arithmetic_in_parens(&mut formula);
        assert!(matches!(result, Err(ParseError::DivisionByZero)));
    }

    #[test]
    fn test_operator_precedence() {
        let mut formula = String::from("(2.0+3.0*4.0)");
        evaluate_arithmetic_in_parens(&mut formula).unwrap();
        assert_eq!(formula, "14.000000");
    }

    #[test]
    fn test_negative_numbers() {
        let mut formula = String::from("(-5.0+3.0)");
        evaluate_arithmetic_in_parens(&mut formula).unwrap();
        assert_eq!(formula, "-2.000000");
    }

    #[test]
    fn test_float_expression_simple() {
        let buffer = vec![];
        let mut formula = String::from("((5.0+3.0)*(2.0+2.0))");
        let result = evaluate_float_expression(&mut formula, &buffer).unwrap();
        assert_eq!(result, "32.000000");
    }

    #[test]
    fn test_float_expression_complex() {
        let buffer = vec![];
        let mut formula = String::from("(((10.0+5.0)*2.0)-10.0)");
        let result = evaluate_float_expression(&mut formula, &buffer).unwrap();
        assert_eq!(result, "20.000000");
    }

    #[test]
    fn test_float_expression_with_buffer() {
        let buffer = vec![0x0A, 0x14]; // 10, 20
        let mut formula = String::from("((b{0}+b{1})*2.0)");
        let result = evaluate_float_expression(&mut formula, &buffer).unwrap();
        assert_eq!(result, "60.000000");
    }

    #[test]
    fn test_float_expression_with_hex() {
        let buffer = vec![];
        let mut formula = String::from("($0A+$14)"); // 10 + 20
        let result = evaluate_float_expression(&mut formula, &buffer).unwrap();
        assert_eq!(result, "30.000000");
    }

    #[test]
    fn test_float_expression_with_power() {
        let buffer = vec![];
        let mut formula = String::from("(p{2.0,3.0}+2.0)"); // 8.0 + 2.0
        let result = evaluate_float_expression(&mut formula, &buffer).unwrap();
        assert_eq!(result, "10.000000");
    }

    #[test]
    fn test_decimal_precision() {
        let buffer = vec![];
        let mut formula = String::from("(1.1+2.2)");
        let result = evaluate_float_expression(&mut formula, &buffer).unwrap();
        // Allow small floating point error
        let val: f64 = result.parse().unwrap();
        assert!((val - 3.3).abs() < 0.0001);
    }
}
