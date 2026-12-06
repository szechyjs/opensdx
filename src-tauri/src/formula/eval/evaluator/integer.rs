//! Integer expression evaluation
//!
//! This module handles evaluation of integer expressions including:
//! - Bitwise operations (NOT, AND, OR, XOR)
//! - Bit shifts (<<, >>)
//! - Arithmetic operations (+, -, *, /)
//! - Operator precedence handling

use crate::formula::eval::error::{ParseError, ParseResult};
use crate::formula::eval::utils::{simplify_consecutive_signs, remove_double_tildes, remove_innermost_parentheses};

/// Evaluates bitwise NOT operations (~)
/// Finds ~number patterns and replaces them with the bitwise complement
/// Example: ~5 becomes 4294967290 (on 32-bit: ~0x00000005 = 0xFFFFFFFA)
pub fn evaluate_bitwise_not(formula: &mut String) -> ParseResult<()> {
    loop {
        let chars: Vec<char> = formula.chars().collect();
        let mut found = false;

        for i in 0..chars.len() {
            if chars[i] == '~' && i + 1 < chars.len() {
                // Check if next character starts a number
                if chars[i + 1].is_ascii_digit() {
                    // Find the end of the number
                    let mut j = i + 1;
                    while j < chars.len() && chars[j].is_ascii_digit() {
                        j += 1;
                    }

                    // Extract the number
                    let num_str = &formula[i + 1..j];
                    let value: u32 = num_str.parse()
                        .map_err(|_| ParseError::InvalidOperand(
                            format!("Invalid number after ~: '{}'", num_str)
                        ))?;

                    // Calculate bitwise NOT (using u32)
                    let result = !value;

                    // Replace ~number with result
                    formula.replace_range(i..j, &result.to_string());
                    found = true;
                    break;
                }
            }
        }

        if !found {
            break;
        }
    }

    Ok(())
}

/// Evaluates bitwise logical operations: & (AND), | (OR), ^ (XOR)
/// Finds the specified operator within parentheses and replaces with the result
pub fn evaluate_bitwise_logical(formula: &mut String, operator: char) -> ParseResult<()> {
    if !matches!(operator, '&' | '|' | '^') {
        return Err(ParseError::InvalidOperand(
            format!("Invalid bitwise operator: '{}'", operator)
        ));
    }

    loop {
        let chars: Vec<char> = formula.chars().collect();
        let mut found = false;

        // Find innermost parentheses containing the operator
        let mut last_open: Option<usize> = None;

        for i in 0..chars.len() {
            if chars[i] == '(' {
                last_open = Some(i);
            } else if chars[i] == ')' {
                if let Some(open_pos) = last_open {
                    // Check if this parenthesis pair contains the operator
                    let content = &formula[open_pos + 1..i];
                    if content.contains(operator) {
                        // Find the operator position within this content
                        if let Some(op_pos_rel) = content.find(operator) {
                            let op_pos = open_pos + 1 + op_pos_rel;

                            // Find left operand (digits before operator)
                            let mut left_start = op_pos;
                            while left_start > open_pos + 1 &&
                                  formula.chars().nth(left_start - 1).unwrap().is_ascii_digit() {
                                left_start -= 1;
                            }

                            // Find right operand (digits after operator)
                            let mut right_end = op_pos + 1;
                            while right_end < i &&
                                  formula.chars().nth(right_end).unwrap().is_ascii_digit() {
                                right_end += 1;
                            }

                            // Extract operands
                            let left_str = &formula[left_start..op_pos];
                            let right_str = &formula[op_pos + 1..right_end];

                            let left: u32 = left_str.parse()
                                .map_err(|_| ParseError::InvalidOperand(
                                    format!("Invalid left operand: '{}'", left_str)
                                ))?;

                            let right: u32 = right_str.parse()
                                .map_err(|_| ParseError::InvalidOperand(
                                    format!("Invalid right operand: '{}'", right_str)
                                ))?;

                            // Calculate result
                            let result = match operator {
                                '&' => left & right,
                                '|' => left | right,
                                '^' => left ^ right,
                                _ => unreachable!(),
                            };

                            // Replace operation with result
                            formula.replace_range(left_start..right_end, &result.to_string());
                            found = true;
                            break;
                        }
                    }

                    last_open = None; // Reset for next pair
                }
            }
        }

        if !found {
            break;
        }
    }

    Ok(())
}

/// Evaluates bit shift operations: << (left shift) and >> (right shift)
/// Finds shift operations within parentheses and replaces them with the result
pub fn evaluate_bit_shifts(formula: &mut String) -> ParseResult<()> {
    loop {
        let chars: Vec<char> = formula.chars().collect();
        let mut found = false;

        // Find innermost parentheses containing shift operators
        let mut last_open: Option<usize> = None;

        for i in 0..chars.len() {
            if chars[i] == '(' {
                last_open = Some(i);
            } else if chars[i] == ')' {
                if let Some(open_pos) = last_open {
                    let content = &formula[open_pos + 1..i];

                    // Check for << or >>
                    if let Some(shift_pos_rel) = content.find("<<").or_else(|| content.find(">>")) {
                        let shift_pos = open_pos + 1 + shift_pos_rel;
                        let is_left_shift = formula.chars().nth(shift_pos + 1) == Some('<');

                        // Find left operand
                        let mut left_start = shift_pos;
                        while left_start > open_pos + 1 &&
                              formula.chars().nth(left_start - 1).unwrap().is_ascii_digit() {
                            left_start -= 1;
                        }

                        // Find right operand (skip the two-character operator)
                        let mut right_end = shift_pos + 2;
                        while right_end < i &&
                              formula.chars().nth(right_end).unwrap().is_ascii_digit() {
                            right_end += 1;
                        }

                        // Extract operands
                        let left_str = &formula[left_start..shift_pos];
                        let right_str = &formula[shift_pos + 2..right_end];

                        let left: u32 = left_str.parse()
                            .map_err(|_| ParseError::InvalidOperand(
                                format!("Invalid left operand: '{}'", left_str)
                            ))?;

                        let right: u32 = right_str.parse()
                            .map_err(|_| ParseError::InvalidOperand(
                                format!("Invalid right operand: '{}'", right_str)
                            ))?;

                        // Calculate result
                        let result = if is_left_shift {
                            left << right
                        } else {
                            left >> right
                        };

                        // Replace operation with result
                        formula.replace_range(left_start..right_end, &result.to_string());
                        found = true;
                        break;
                    }

                    last_open = None;
                }
            }
        }

        if !found {
            break;
        }
    }

    Ok(())
}

/// Evaluates arithmetic operations within parentheses
/// Handles multiplication and division first, then addition and subtraction
fn evaluate_arithmetic_in_parens(formula: &mut String, operator: char) -> ParseResult<()> {
    if !matches!(operator, '+' | '-' | '*' | '/') {
        return Err(ParseError::InvalidOperand(
            format!("Invalid arithmetic operator: '{}'", operator)
        ));
    }

    loop {
        let chars: Vec<char> = formula.chars().collect();
        let mut found = false;

        // Find innermost parentheses containing the operator
        let mut last_open: Option<usize> = None;

        for i in 0..chars.len() {
            if chars[i] == '(' {
                last_open = Some(i);
            } else if chars[i] == ')' {
                if let Some(open_pos) = last_open {
                    let content = &formula[open_pos + 1..i];

                    // For + and -, we need to be careful not to match signs
                    // Look for the operator not at the start
                    let mut op_pos_opt = None;

                    for (idx, ch) in content.chars().enumerate() {
                        if ch == operator && idx > 0 {
                            // For + and -, make sure previous char is a digit
                            if matches!(operator, '+' | '-') {
                                if content.chars().nth(idx - 1).map(|c| c.is_ascii_digit()).unwrap_or(false) {
                                    op_pos_opt = Some(idx);
                                    break;
                                }
                            } else {
                                op_pos_opt = Some(idx);
                                break;
                            }
                        }
                    }

                    if let Some(op_pos_rel) = op_pos_opt {
                        let op_pos = open_pos + 1 + op_pos_rel;

                        // Find left operand (digits and possibly sign before operator)
                        let mut left_start = op_pos;
                        while left_start > open_pos + 1 {
                            let prev_char = formula.chars().nth(left_start - 1).unwrap();
                            if prev_char.is_ascii_digit() {
                                left_start -= 1;
                            } else if prev_char == '-' && left_start == open_pos + 2 {
                                // Allow negative number at start
                                left_start -= 1;
                                break;
                            } else {
                                break;
                            }
                        }

                        // Find right operand (digits and possibly sign after operator)
                        let mut right_end = op_pos + 1;

                        // Check for sign after operator
                        if right_end < i && matches!(formula.chars().nth(right_end), Some('-') | Some('+')) {
                            right_end += 1;
                        }

                        while right_end < i && formula.chars().nth(right_end).unwrap().is_ascii_digit() {
                            right_end += 1;
                        }

                        // Extract operands
                        let left_str = &formula[left_start..op_pos];
                        let right_str = &formula[op_pos + 1..right_end];

                        let left: i64 = left_str.parse()
                            .map_err(|_| ParseError::InvalidOperand(
                                format!("Invalid left operand: '{}'", left_str)
                            ))?;

                        let right: i64 = right_str.parse()
                            .map_err(|_| ParseError::InvalidOperand(
                                format!("Invalid right operand: '{}'", right_str)
                            ))?;

                        // Calculate result
                        let result = match operator {
                            '+' => left + right,
                            '-' => left - right,
                            '*' => left * right,
                            '/' => {
                                if right == 0 {
                                    return Err(ParseError::DivisionByZero);
                                }
                                left / right
                            }
                            _ => unreachable!(),
                        };

                        // Replace operation with result
                        formula.replace_range(left_start..right_end, &result.to_string());
                        found = true;
                        break;
                    }

                    last_open = None;
                }
            }
        }

        if !found {
            break;
        }
    }

    Ok(())
}

/// Main integer expression evaluator
/// Evaluates a complete integer expression
pub fn evaluate_integer_expression(
    formula: &mut String,
    buffer_data: &[u8],
) -> ParseResult<String> {
    use crate::formula::eval::buffer::substitute_buffer_data;
    use crate::formula::eval::evaluator::operators::evaluate_power_operation;
    use crate::formula::eval::utils::hex_to_decimal;
    use crate::formula::eval::types::FormulaType;

    // Step 1: Remove double tildes
    remove_double_tildes(formula);

    // Step 2: Substitute buffer data
    substitute_buffer_data(formula, buffer_data, FormulaType::Integer)?;

    // Step 3: Convert hex to decimal
    hex_to_decimal(formula)?;

    // Step 4: Evaluate power operations
    evaluate_power_operation(formula, FormulaType::Integer)?;

    // Step 5: Evaluate bitwise NOT
    evaluate_bitwise_not(formula)?;

    // Step 6: Loop until no parentheses remain
    loop {
        // Simplify signs
        simplify_consecutive_signs(formula);

        // Evaluate bitwise operations
        evaluate_bit_shifts(formula)?;
        evaluate_bitwise_logical(formula, '&')?;
        evaluate_bitwise_logical(formula, '^')?;
        evaluate_bitwise_logical(formula, '|')?;

        // Evaluate arithmetic (multiplication and division first)
        evaluate_arithmetic_in_parens(formula, '*')?;
        evaluate_arithmetic_in_parens(formula, '/')?;

        // Then addition and subtraction
        evaluate_arithmetic_in_parens(formula, '+')?;
        evaluate_arithmetic_in_parens(formula, '-')?;

        // Remove innermost parentheses
        if !remove_innermost_parentheses(formula) {
            break; // No more parentheses
        }
    }

    // Final simplification
    simplify_consecutive_signs(formula);

    Ok(formula.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bitwise_not() {
        let mut formula = String::from("~5");
        evaluate_bitwise_not(&mut formula).unwrap();
        assert_eq!(formula, "4294967290"); // !5 on u32

        let mut formula = String::from("~0");
        evaluate_bitwise_not(&mut formula).unwrap();
        assert_eq!(formula, "4294967295"); // !0 = 0xFFFFFFFF

        let mut formula = String::from("5+~3");
        evaluate_bitwise_not(&mut formula).unwrap();
        assert_eq!(formula, "5+4294967292");
    }

    #[test]
    fn test_bitwise_and() {
        let mut formula = String::from("(5&3)");
        evaluate_bitwise_logical(&mut formula, '&').unwrap();
        assert_eq!(formula, "(1)");

        let mut formula = String::from("(15&7)");
        evaluate_bitwise_logical(&mut formula, '&').unwrap();
        assert_eq!(formula, "(7)");
    }

    #[test]
    fn test_bitwise_or() {
        let mut formula = String::from("(5|3)");
        evaluate_bitwise_logical(&mut formula, '|').unwrap();
        assert_eq!(formula, "(7)");

        let mut formula = String::from("(8|4)");
        evaluate_bitwise_logical(&mut formula, '|').unwrap();
        assert_eq!(formula, "(12)");
    }

    #[test]
    fn test_bitwise_xor() {
        let mut formula = String::from("(5^3)");
        evaluate_bitwise_logical(&mut formula, '^').unwrap();
        assert_eq!(formula, "(6)");

        let mut formula = String::from("(15^15)");
        evaluate_bitwise_logical(&mut formula, '^').unwrap();
        assert_eq!(formula, "(0)");
    }

    #[test]
    fn test_bit_shifts() {
        let mut formula = String::from("(5<<2)");
        evaluate_bit_shifts(&mut formula).unwrap();
        assert_eq!(formula, "(20)");

        let mut formula = String::from("(16>>2)");
        evaluate_bit_shifts(&mut formula).unwrap();
        assert_eq!(formula, "(4)");
    }

    #[test]
    fn test_arithmetic() {
        let mut formula = String::from("(5+3)");
        evaluate_arithmetic_in_parens(&mut formula, '+').unwrap();
        assert_eq!(formula, "(8)");

        let mut formula = String::from("(10-3)");
        evaluate_arithmetic_in_parens(&mut formula, '-').unwrap();
        assert_eq!(formula, "(7)");

        let mut formula = String::from("(5*3)");
        evaluate_arithmetic_in_parens(&mut formula, '*').unwrap();
        assert_eq!(formula, "(15)");

        let mut formula = String::from("(15/3)");
        evaluate_arithmetic_in_parens(&mut formula, '/').unwrap();
        assert_eq!(formula, "(5)");
    }

    #[test]
    fn test_division_by_zero() {
        let mut formula = String::from("(5/0)");
        assert!(evaluate_arithmetic_in_parens(&mut formula, '/').is_err());
    }

    #[test]
    fn test_integer_expression_simple() {
        let buffer = vec![];

        let mut formula = String::from("(5+3)");
        let result = evaluate_integer_expression(&mut formula, &buffer).unwrap();
        assert_eq!(result, "8");
    }

    #[test]
    fn test_integer_expression_complex() {
        let buffer = vec![];

        let mut formula = String::from("((5+3)*(2-1))");
        let result = evaluate_integer_expression(&mut formula, &buffer).unwrap();
        assert_eq!(result, "8");
    }

    #[test]
    fn test_integer_expression_with_buffer() {
        let buffer = vec![0x05, 0x03];

        let mut formula = String::from("(b{0}+b{1})");
        let result = evaluate_integer_expression(&mut formula, &buffer).unwrap();
        assert_eq!(result, "8");
    }

    #[test]
    fn test_integer_expression_bitwise() {
        let buffer = vec![];

        let mut formula = String::from("(5&3)");
        let result = evaluate_integer_expression(&mut formula, &buffer).unwrap();
        assert_eq!(result, "1");
    }
}
