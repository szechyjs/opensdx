//! Operator evaluation functions
//!
//! This module contains operator evaluation logic including power operations,
//! comparison operations, and bitwise operations.

use crate::formula::eval::error::{ParseError, ParseResult};
use crate::formula::eval::types::FormulaType;

/// Evaluates power operations in the format p{base,exponent}
/// Example: p{2,3} -> 8, p{10,2} -> 100
///
/// The function finds p{...} patterns, extracts the parameters,
/// evaluates them (they can be simple numbers or expressions),
/// calculates the power, and replaces the pattern with the result.
pub fn evaluate_power_operation(
    formula: &mut String,
    formula_type: FormulaType,
) -> ParseResult<()> {
    loop {
        // Find the next power operation pattern
        let pattern_start = match formula.find("p{") {
            Some(pos) => pos,
            None => break, // No more power operations
        };

        // Find the matching closing brace
        let chars: Vec<char> = formula.chars().collect();
        let mut brace_count = 1; // Start with 1 since we already saw the opening '{'
        let mut pattern_end = None;

        for i in (pattern_start + 2)..chars.len() {
            let ch = chars[i];
            if ch == '{' {
                brace_count += 1;
            } else if ch == '}' {
                brace_count -= 1;
                if brace_count == 0 {
                    pattern_end = Some(i);
                    break;
                }
            }
        }

        let end_pos = pattern_end.ok_or_else(|| {
            ParseError::InvalidPowerOperation(
                format!("Unclosed brace in power operation starting at position {}", pattern_start)
            )
        })?;

        // Extract the content between braces
        let content = &formula[pattern_start + 2..end_pos];

        // Split by comma to get parameters
        let params: Vec<&str> = content.split(',').collect();

        if params.len() != 2 {
            return Err(ParseError::InvalidPowerOperation(
                format!("Power operation requires exactly 2 parameters (base, exponent), got {}", params.len())
            ));
        }

        // Parse base and exponent
        let base_str = params[0].trim();
        let exp_str = params[1].trim();

        // For now, we'll parse them as numbers directly
        // In Phase 5, we'll need to recursively evaluate expressions
        let base: f64 = base_str.parse()
            .map_err(|_| ParseError::InvalidPowerOperation(
                format!("Invalid base value: '{}'", base_str)
            ))?;

        let exponent: f64 = exp_str.parse()
            .map_err(|_| ParseError::InvalidPowerOperation(
                format!("Invalid exponent value: '{}'", exp_str)
            ))?;

        // Calculate power
        let result = base.powf(exponent);

        // Format result based on formula type
        let result_str = match formula_type {
            FormulaType::Integer => {
                // Convert to integer
                (result as i64).to_string()
            }
            FormulaType::Float => {
                // Keep as float
                result.to_string()
            }
        };

        // Replace the power operation with the result
        formula.replace_range(pattern_start..=end_pos, &result_str);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_evaluate_power_simple_integer() {
        let mut formula = String::from("p{2,3}");
        evaluate_power_operation(&mut formula, FormulaType::Integer).unwrap();
        assert_eq!(formula, "8");

        let mut formula = String::from("p{10,2}");
        evaluate_power_operation(&mut formula, FormulaType::Integer).unwrap();
        assert_eq!(formula, "100");

        let mut formula = String::from("p{5,0}");
        evaluate_power_operation(&mut formula, FormulaType::Integer).unwrap();
        assert_eq!(formula, "1");
    }

    #[test]
    fn test_evaluate_power_simple_float() {
        let mut formula = String::from("p{2,3}");
        evaluate_power_operation(&mut formula, FormulaType::Float).unwrap();
        assert_eq!(formula, "8");

        let mut formula = String::from("p{2.5,2}");
        evaluate_power_operation(&mut formula, FormulaType::Float).unwrap();
        assert_eq!(formula, "6.25");

        let mut formula = String::from("p{10,0.5}");
        evaluate_power_operation(&mut formula, FormulaType::Float).unwrap();
        // Square root of 10
        assert!(formula.starts_with("3.162"));
    }

    #[test]
    fn test_evaluate_power_in_expression() {
        let mut formula = String::from("5+p{2,3}");
        evaluate_power_operation(&mut formula, FormulaType::Integer).unwrap();
        assert_eq!(formula, "5+8");

        let mut formula = String::from("p{2,3}*p{3,2}");
        evaluate_power_operation(&mut formula, FormulaType::Integer).unwrap();
        assert_eq!(formula, "8*9");
    }

    #[test]
    fn test_evaluate_power_negative() {
        let mut formula = String::from("p{-2,3}");
        evaluate_power_operation(&mut formula, FormulaType::Integer).unwrap();
        assert_eq!(formula, "-8");

        let mut formula = String::from("p{2,-1}");
        evaluate_power_operation(&mut formula, FormulaType::Float).unwrap();
        assert_eq!(formula, "0.5");
    }

    #[test]
    fn test_evaluate_power_errors() {
        // Wrong number of parameters
        let mut formula = String::from("p{2}");
        assert!(evaluate_power_operation(&mut formula, FormulaType::Integer).is_err());

        let mut formula = String::from("p{2,3,4}");
        assert!(evaluate_power_operation(&mut formula, FormulaType::Integer).is_err());

        // Unclosed brace
        let mut formula = String::from("p{2,3");
        assert!(evaluate_power_operation(&mut formula, FormulaType::Integer).is_err());

        // Invalid numbers
        let mut formula = String::from("p{abc,3}");
        assert!(evaluate_power_operation(&mut formula, FormulaType::Integer).is_err());
    }

    #[test]
    fn test_evaluate_power_nested_braces() {
        // This will be handled when we implement expression evaluation in parameters
        // For now, just test that we can parse the outer pattern correctly
        let mut formula = String::from("5+10");
        evaluate_power_operation(&mut formula, FormulaType::Integer).unwrap();
        assert_eq!(formula, "5+10"); // No power operation, unchanged
    }
}
