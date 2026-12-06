/// Character validation for formulas
use crate::formula::eval::error::{ParseError, ParseResult};
use crate::formula::eval::types::FormulaType;

/// Validates that all characters in a formula are allowed for the given formula type
///
/// Integer formulas allow:
/// - Hex digits (0-9, A-F, a-f)
/// - Dollar sign for hex prefix ($)
/// - Arithmetic operators (+, -, *, /)
/// - Parentheses ( )
/// - Bitwise operators (&, |, ^, ~, <, >)
/// - Braces { }
/// - Comma ,
///
/// Float formulas allow the same set plus the decimal point (.). Bitwise
/// operators and `$` hex appear in float-typed formulas in the SDX data (for
/// example `(b{0} & $0F) / 3`), where they mask a byte before float arithmetic.
pub fn check_chars(formula: &str, formula_type: FormulaType) -> ParseResult<()> {
    if formula.is_empty() {
        return Ok(());
    }

    for (pos, ch) in formula.chars().enumerate() {
        // Universal operators allowed in both types
        if matches!(ch, '*' | '+' | '-' | '/' | ')' | '(' | ',' | '{' | '}') {
            continue;
        }

        // Characters for buffer patterns (b, s) and power operations (p)
        if matches!(ch, 'b' | 's' | 'p') {
            continue;
        }

        match formula_type {
            FormulaType::Integer => {
                // Check for hex digits
                if ch.is_ascii_hexdigit() {
                    continue;
                }

                // Check for integer-specific operators
                if matches!(ch, '&' | '^' | '|' | '$' | '<' | '>' | '~') {
                    continue;
                }

                // Invalid character for integer formula
                return Err(ParseError::InvalidCharacter {
                    pos,
                    ch,
                    code: ch as u32,
                });
            }
            FormulaType::Float => {
                if ch.is_ascii_hexdigit() || ch == '.' {
                    continue;
                }

                if matches!(ch, '&' | '^' | '|' | '$' | '<' | '>') {
                    continue;
                }

                // Invalid character for float formula
                return Err(ParseError::InvalidCharacter {
                    pos,
                    ch,
                    code: ch as u32,
                });
            }
        }
    }

    Ok(())
}

/// Validates that parentheses in the formula are balanced
pub fn validate_parentheses(formula: &str) -> ParseResult<()> {
    let mut balance = 0i32;

    for ch in formula.chars() {
        match ch {
            '(' => balance += 1,
            ')' => {
                balance -= 1;
                if balance < 0 {
                    return Err(ParseError::UnbalancedParentheses);
                }
            }
            _ => {}
        }
    }

    if balance != 0 {
        return Err(ParseError::UnbalancedParentheses);
    }

    Ok(())
}

/// Validates that operands and operators are properly placed
/// Checks for invalid patterns like:
/// - digit followed by opening paren without operator: "5("
/// - closing paren followed by digit without operator: ")5"
/// - closing paren followed by opening paren without operator: ")("
pub fn validate_operand_placement(formula: &str) -> ParseResult<()> {
    let chars: Vec<char> = formula.chars().collect();

    for i in 1..chars.len() {
        let prev = chars[i - 1];
        let curr = chars[i];

        // Check for digit followed by opening paren
        if prev.is_ascii_digit() && curr == '(' {
            return Err(ParseError::InvalidOperatorPlacement(
                format!("Missing operator between digit and '(' at position {}", i)
            ));
        }

        // Check for closing paren followed by digit
        if prev == ')' && curr.is_ascii_digit() {
            return Err(ParseError::InvalidOperatorPlacement(
                format!("Missing operator between ')' and digit at position {}", i)
            ));
        }

        // Check for closing paren followed by opening paren
        if prev == ')' && curr == '(' {
            return Err(ParseError::InvalidOperatorPlacement(
                format!("Missing operator between ')' and '(' at position {}", i)
            ));
        }
    }

    Ok(())
}

/// Validates that decimal points are properly placed in float formulas
/// - No more than one decimal point per number
/// - Decimal points must be surrounded by digits or at edges
pub fn validate_decimal_points(formula: &str) -> ParseResult<()> {
    let chars: Vec<char> = formula.chars().collect();
    let mut in_number = false;
    let mut has_decimal = false;

    for i in 0..chars.len() {
        let ch = chars[i];

        if ch.is_ascii_digit() {
            in_number = true;
        } else if ch == '.' {
            if !in_number {
                in_number = true;
            }
            if has_decimal {
                return Err(ParseError::InvalidDecimalPoint);
            }
            has_decimal = true;
        } else {
            // End of number
            in_number = false;
            has_decimal = false;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_check_chars_integer() {
        // Valid integer characters
        assert!(check_chars("123+456", FormulaType::Integer).is_ok());
        assert!(check_chars("$FF+$10", FormulaType::Integer).is_ok());
        assert!(check_chars("(5&3)|2", FormulaType::Integer).is_ok());
        assert!(check_chars("~5^3", FormulaType::Integer).is_ok());
        assert!(check_chars("5<<2", FormulaType::Integer).is_ok());
        assert!(check_chars("b{0}+5", FormulaType::Integer).is_ok());

        // Invalid integer characters
        assert!(check_chars("5.5", FormulaType::Integer).is_err());
        assert!(check_chars("5@3", FormulaType::Integer).is_err());
    }

    #[test]
    fn test_check_chars_float() {
        // Valid float characters
        assert!(check_chars("123.45+6.78", FormulaType::Float).is_ok());
        assert!(check_chars("(5.5+3.2)*2", FormulaType::Float).is_ok());
        assert!(check_chars("b{0}*1.5", FormulaType::Float).is_ok());
        assert!(check_chars("p{2,3}+1", FormulaType::Float).is_ok());
        assert!(check_chars("s{0,1}", FormulaType::Float).is_ok());

        // Bitwise masking and hex are allowed (see doc comment)
        assert!(check_chars("(b{0}&$0F)/3", FormulaType::Float).is_ok());
        assert!(check_chars("b{0}>>4", FormulaType::Float).is_ok());

        // Bitwise NOT and stray characters are not
        assert!(check_chars("~5", FormulaType::Float).is_err());
        assert!(check_chars("5#3", FormulaType::Float).is_err());
    }

    #[test]
    fn test_validate_parentheses() {
        // Balanced parentheses
        assert!(validate_parentheses("(5+3)").is_ok());
        assert!(validate_parentheses("((5+3)*(2-1))").is_ok());
        assert!(validate_parentheses("5+3").is_ok());
        assert!(validate_parentheses("").is_ok());

        // Unbalanced parentheses
        assert!(validate_parentheses("(5+3").is_err());
        assert!(validate_parentheses("5+3)").is_err());
        assert!(validate_parentheses("((5+3)").is_err());
        assert!(validate_parentheses("(5+3))").is_err());
    }

    #[test]
    fn test_validate_operand_placement() {
        // Valid placement
        assert!(validate_operand_placement("5+3").is_ok());
        assert!(validate_operand_placement("(5+3)*2").is_ok());
        assert!(validate_operand_placement("").is_ok());

        // Invalid placement
        assert!(validate_operand_placement("5(3)").is_err());
        assert!(validate_operand_placement("(5)3").is_err());
        assert!(validate_operand_placement("(5)(3)").is_err());
    }

    #[test]
    fn test_validate_decimal_points() {
        // Valid decimal usage
        assert!(validate_decimal_points("5.5").is_ok());
        assert!(validate_decimal_points("5.5+3.2").is_ok());
        assert!(validate_decimal_points("5").is_ok());

        // Invalid decimal usage
        assert!(validate_decimal_points("5.5.5").is_err());
    }
}
