/// String manipulation utilities for formula processing

use crate::formula::eval::error::{ParseError, ParseResult};

/// Remove all spaces from a string
pub fn remove_spaces(s: &str) -> String {
    s.chars().filter(|c| *c != ' ').collect()
}

/// Simplifies consecutive signs in a formula
/// - ++ becomes +
/// - +- becomes -
/// - -+ becomes -
/// - -- becomes +
pub fn simplify_consecutive_signs(formula: &mut String) {
    loop {
        let mut modified = false;
        let chars: Vec<char> = formula.chars().collect();
        let mut result = String::with_capacity(formula.len());
        let mut i = 0;

        while i < chars.len() {
            if i + 1 < chars.len() {
                let curr = chars[i];
                let next = chars[i + 1];

                // Check if both are signs
                if (curr == '+' || curr == '-') && (next == '+' || next == '-') {
                    // Apply sign rules (like multiplication)
                    let new_sign = if curr == next { '+' } else { '-' };
                    result.push(new_sign);
                    i += 2; // Skip both signs
                    modified = true;
                    continue;
                }
            }

            result.push(chars[i]);
            i += 1;
        }

        *formula = result;

        // Keep simplifying until no more changes
        if !modified {
            break;
        }
    }
}

/// Removes consecutive tilde operators (~~) from formula
/// Since ~ is bitwise NOT, ~~ cancels out
pub fn remove_double_tildes(formula: &mut String) {
    loop {
        if let Some(pos) = formula.find("~~") {
            formula.replace_range(pos..pos + 2, "");
        } else {
            break;
        }
    }
}

/// Removes the innermost matching pair of parentheses from formula
/// Returns true if parentheses were found and removed, false otherwise
pub fn remove_innermost_parentheses(formula: &mut String) -> bool {
    let chars: Vec<char> = formula.chars().collect();
    let mut last_open: Option<usize> = None;

    // Find the innermost pair of parentheses
    for (i, &ch) in chars.iter().enumerate() {
        if ch == '(' {
            last_open = Some(i);
        } else if ch == ')' {
            if let Some(open_pos) = last_open {
                // Found a matching pair - remove the parentheses
                let before = &formula[..open_pos];
                let content = &formula[open_pos + 1..i];
                let after = &formula[i + 1..];

                *formula = format!("{}{}{}", before, content, after);
                return true;
            }
        }
    }

    false
}

/// Converts hexadecimal strings prefixed with $ to decimal
/// Example: "$FF" -> "255", "$10" -> "16"
///
/// The function scans the formula for $ symbols followed by hex digits,
/// converts them to decimal, and replaces them in-place.
pub fn hex_to_decimal(formula: &mut String) -> ParseResult<()> {
    loop {
        // Find the next $ symbol
        let dollar_pos = match formula.find('$') {
            Some(pos) => pos,
            None => break, // No more $ symbols
        };

        // Find the end of the hex string (non-hex-digit character)
        let chars: Vec<char> = formula.chars().collect();
        let mut hex_end = dollar_pos + 1;

        while hex_end < chars.len() && chars[hex_end].is_ascii_hexdigit() {
            hex_end += 1;
        }

        // Extract the hex string (excluding the $)
        if hex_end == dollar_pos + 1 {
            // No hex digits after $
            return Err(ParseError::InvalidHexValue(
                format!("No hex digits after $ at position {}", dollar_pos)
            ));
        }

        let hex_str = &formula[dollar_pos + 1..hex_end];

        // Convert hex to decimal
        let decimal_value = u32::from_str_radix(hex_str, 16)
            .map_err(|e| ParseError::InvalidHexValue(
                format!("Invalid hex value '{}': {}", hex_str, e)
            ))?;

        // Replace $XX with decimal value
        let decimal_str = decimal_value.to_string();
        formula.replace_range(dollar_pos..hex_end, &decimal_str);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_remove_spaces() {
        assert_eq!(remove_spaces("a + b"), "a+b");
        assert_eq!(remove_spaces("  spaces  everywhere  "), "spaceseverywhere");
        assert_eq!(remove_spaces("nospaces"), "nospaces");
        assert_eq!(remove_spaces(""), "");
    }

    #[test]
    fn test_simplify_consecutive_signs() {
        let mut s = String::from("5++3");
        simplify_consecutive_signs(&mut s);
        assert_eq!(s, "5+3");

        let mut s = String::from("5+-3");
        simplify_consecutive_signs(&mut s);
        assert_eq!(s, "5-3");

        let mut s = String::from("5-+3");
        simplify_consecutive_signs(&mut s);
        assert_eq!(s, "5-3");

        let mut s = String::from("5--3");
        simplify_consecutive_signs(&mut s);
        assert_eq!(s, "5+3");

        let mut s = String::from("5+++3");
        simplify_consecutive_signs(&mut s);
        assert_eq!(s, "5+3");

        let mut s = String::from("5----3");
        simplify_consecutive_signs(&mut s);
        assert_eq!(s, "5+3");
    }

    #[test]
    fn test_remove_double_tildes() {
        let mut s = String::from("~~5");
        remove_double_tildes(&mut s);
        assert_eq!(s, "5");

        let mut s = String::from("~~~~10");
        remove_double_tildes(&mut s);
        assert_eq!(s, "10");

        let mut s = String::from("5+~~3");
        remove_double_tildes(&mut s);
        assert_eq!(s, "5+3");

        let mut s = String::from("~5");
        remove_double_tildes(&mut s);
        assert_eq!(s, "~5");
    }

    #[test]
    fn test_remove_innermost_parentheses() {
        let mut s = String::from("(5+3)");
        assert!(remove_innermost_parentheses(&mut s));
        assert_eq!(s, "5+3");

        let mut s = String::from("((5+3))");
        assert!(remove_innermost_parentheses(&mut s));
        assert_eq!(s, "(5+3)");

        let mut s = String::from("(5+(3*2))");
        assert!(remove_innermost_parentheses(&mut s));
        assert_eq!(s, "(5+3*2)");

        let mut s = String::from("5+3");
        assert!(!remove_innermost_parentheses(&mut s));
        assert_eq!(s, "5+3");

        let mut s = String::from("");
        assert!(!remove_innermost_parentheses(&mut s));
        assert_eq!(s, "");
    }

    #[test]
    fn test_remove_nested_parentheses() {
        let mut s = String::from("((5+3)*(2-1))");

        // First removal: innermost (5+3)
        assert!(remove_innermost_parentheses(&mut s));
        assert_eq!(s, "(5+3*(2-1))");

        // Second removal: innermost (2-1)
        assert!(remove_innermost_parentheses(&mut s));
        assert_eq!(s, "(5+3*2-1)");

        // Third removal: outermost
        assert!(remove_innermost_parentheses(&mut s));
        assert_eq!(s, "5+3*2-1");

        // No more parentheses
        assert!(!remove_innermost_parentheses(&mut s));
    }

    #[test]
    fn test_hex_to_decimal() {
        let mut s = String::from("$FF");
        hex_to_decimal(&mut s).unwrap();
        assert_eq!(s, "255");

        let mut s = String::from("$10");
        hex_to_decimal(&mut s).unwrap();
        assert_eq!(s, "16");

        let mut s = String::from("$00");
        hex_to_decimal(&mut s).unwrap();
        assert_eq!(s, "0");

        let mut s = String::from("$ABCD");
        hex_to_decimal(&mut s).unwrap();
        assert_eq!(s, "43981");

        // Multiple hex values
        let mut s = String::from("$FF+$10");
        hex_to_decimal(&mut s).unwrap();
        assert_eq!(s, "255+16");

        // Mixed case
        let mut s = String::from("$aB+$Cd");
        hex_to_decimal(&mut s).unwrap();
        assert_eq!(s, "171+205");

        // No hex digits after $
        let mut s = String::from("$");
        assert!(hex_to_decimal(&mut s).is_err());

        // $ followed by non-hex
        let mut s = String::from("$G");
        assert!(hex_to_decimal(&mut s).is_err());

        // No $ symbol
        let mut s = String::from("123+456");
        hex_to_decimal(&mut s).unwrap();
        assert_eq!(s, "123+456");
    }
}
