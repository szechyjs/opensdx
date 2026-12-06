//! Integration tests for the formula parser public API

use super::super::{eval_value, eval_check};

#[test]
fn test_basic_integer_formula() {
    let buffer = vec![0x05, 0x10];
    assert_eq!(eval_value("i(b{0}+b{1})", &buffer, 0).unwrap(), "21");
}

#[test]
fn test_basic_float_formula() {
    let buffer = vec![0x0A, 0x14];
    assert_eq!(eval_value("f((b{0}+b{1})/2.0)", &buffer, 2).unwrap(), "15.00");
}

#[test]
fn test_basic_condition() {
    let buffer = vec![0x0A];
    assert!(eval_check("i", "b{0}?>5", &buffer).unwrap());
    assert!(!eval_check("i", "b{0}?>20", &buffer).unwrap());
}

#[test]
fn test_bitwise_operations() {
    let buffer = vec![0xFF];
    assert_eq!(eval_value("i(b{0}&$0F)", &buffer, 0).unwrap(), "15");
    assert_eq!(eval_value("i(b{0}|$F0)", &buffer, 0).unwrap(), "255");
}

#[test]
fn test_hex_values() {
    let buffer = vec![0x00];
    assert_eq!(eval_value("i($FF)", &buffer, 0).unwrap(), "255");
    assert_eq!(eval_value("i($10+$20)", &buffer, 0).unwrap(), "48");
}

#[test]
fn test_power_operations() {
    let buffer = vec![0x02];
    assert_eq!(eval_value("i(p{2,3})", &buffer, 0).unwrap(), "8");
    assert_eq!(eval_value("i(p{b{0},3})", &buffer, 0).unwrap(), "8");
}

    #[test]
    fn test_multi_byte_buffer() {
        let buffer = vec![0x12, 0x34];
        // Big-endian: (0x12 << 8) | 0x34 = 4660
        assert_eq!(eval_value("i(b{0,1})", &buffer, 0).unwrap(), "4660");
        // Single byte
        assert_eq!(eval_value("i(b{0})", &buffer, 0).unwrap(), "18");
    }#[test]
fn test_error_handling() {
    let buffer = vec![0x05];

    // Division by zero
    assert!(eval_value("i(b{0}/0)", &buffer, 0).is_err());

    // Buffer out of bounds
    assert!(eval_value("i(b{10})", &buffer, 0).is_err());

    // Invalid formula type
    assert!(eval_value("x(b{0})", &buffer, 0).is_err());
}

#[test]
fn test_case_insensitivity() {
    let buffer = vec![0x05];

    // Both lowercase and uppercase should work
    assert_eq!(eval_value("i(b{0})", &buffer, 0).unwrap(), "5");
    assert_eq!(eval_value("I(b{0})", &buffer, 0).unwrap(), "5");
    assert_eq!(eval_value("f(b{0}*1.0)", &buffer, 1).unwrap(), "5.0");
    assert_eq!(eval_value("F(b{0}*1.0)", &buffer, 1).unwrap(), "5.0");

    assert!(eval_check("i", "b{0}?==5", &buffer).unwrap());
    assert!(eval_check("I", "b{0}?==5", &buffer).unwrap());
}

#[test]
fn test_shift_comparison_operators() {
    let buffer = vec![0x0A]; // 10

    // << operator (much less than / left shift comparison)
    // Acts like < operator
    assert!(eval_check("i", "b{0}?<<15", &buffer).unwrap());  // 10 < 15 = true
    assert!(!eval_check("i", "b{0}?<<5", &buffer).unwrap());  // 10 < 5 = false
    assert!(!eval_check("i", "b{0}?<<10", &buffer).unwrap()); // 10 < 10 = false

    // >> operator (much greater than / right shift comparison)
    // Acts like > operator
    assert!(eval_check("i", "b{0}?>>5", &buffer).unwrap());   // 10 > 5 = true
    assert!(!eval_check("i", "b{0}?>>15", &buffer).unwrap()); // 10 > 15 = false
    assert!(!eval_check("i", "b{0}?>>10", &buffer).unwrap()); // 10 > 10 = false
}

#[test]
fn test_validation() {
    let buffer = vec![0x05];

    // Invalid characters should be rejected
    assert!(eval_value("i(@5)", &buffer, 0).is_err()); // @ not allowed
    assert!(eval_value("f(~5)", &buffer, 0).is_err()); // & not allowed in float
    assert!(eval_value("f(~5)", &buffer, 0).is_err()); // ~ not allowed in float

    // Unbalanced parentheses
    assert!(eval_value("i((5+3)", &buffer, 0).is_err());
    assert!(eval_value("i(5+3))", &buffer, 0).is_err());

    // Invalid operand placement
    assert!(eval_value("i(5(3))", &buffer, 0).is_err()); // digit followed by (
    assert!(eval_value("i((5)3)", &buffer, 0).is_err()); // ) followed by digit

    // Multiple decimal points in float
    assert!(eval_value("f(5.5.5)", &buffer, 0).is_err());
}

#[test]
fn test_spaces_in_formulas() {
    let buffer = vec![0x05, 0x10];

    // Spaces should be ignored (they are removed)
    assert_eq!(eval_value("i(b{0} + b{1})", &buffer, 0).unwrap(), "21");
    assert_eq!(eval_value("i( b{0} + 5 )", &buffer, 0).unwrap(), "10");
    assert_eq!(eval_value("f( b{0} * 2.0 )", &buffer, 1).unwrap(), "10.0");
    
    // Multiple spaces
    assert_eq!(eval_value("i(  5  +  3  )", &buffer, 0).unwrap(), "8");
}
