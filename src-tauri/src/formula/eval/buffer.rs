//! Buffer data substitution module
//!
//! This module handles substitution of buffer data patterns in formulas.
//!
//! Patterns:
//! - `b{offset}` - Unsigned byte at offset
//! - `s{offset}` - Signed byte at offset
//! - `b{off1,off2,...}` - Multi-byte big-endian unsigned
//! - `s{off1,off2,...}` - Multi-byte big-endian with sign extension on first byte

use crate::formula::eval::error::{ParseError, ParseResult};
use crate::formula::eval::evaluator::integer::evaluate_integer_expression;
use crate::formula::eval::types::FormulaType;

/// Parse a buffer pattern to extract offsets
/// Examples: "0" -> [0], "0,1" -> [0, 1], "2+1" -> [3]
///
/// Each offset may be an integer expression over digits and `+ - * /`
/// (the SDX data contains offsets such as `b{0 + 4}`); anything else, e.g.
/// `b{3 & $20}`, is rejected.
fn parse_buffer_pattern(pattern: &str) -> ParseResult<Vec<usize>> {
    pattern.split(',').map(|part| parse_offset(part.trim())).collect()
}

fn parse_offset(offset: &str) -> ParseResult<usize> {
    let offset: String = offset.chars().filter(|c| !c.is_whitespace()).collect();
    let offset = offset.as_str();
    let invalid = || ParseError::InvalidBufferPattern(format!("Invalid offset: '{}'", offset));

    if let Ok(n) = offset.parse::<usize>() {
        return Ok(n);
    }
    if offset.is_empty() || !offset.chars().all(|c| c.is_ascii_digit() || "+-*/".contains(c)) {
        return Err(invalid());
    }
    let mut expr = format!("({})", offset);
    let value = evaluate_integer_expression(&mut expr, &[])?;
    value.trim().parse::<usize>().map_err(|_| invalid())
}

/// Read a single unsigned byte from buffer
fn read_unsigned_byte(buffer: &[u8], offset: usize) -> ParseResult<u8> {
    buffer.get(offset)
        .copied()
        .ok_or(ParseError::BufferOutOfBounds {
            offset,
            size: buffer.len(),
        })
}

/// Read a single signed byte from buffer
fn read_signed_byte(buffer: &[u8], offset: usize) -> ParseResult<i8> {
    let byte = read_unsigned_byte(buffer, offset)?;
    Ok(byte as i8)
}

/// Shift count the DLL uses for the byte at `index` of `count` bytes. It is a
/// `char` that starts at 8 * (count - 1) and drops by 8, and x86 only honors
/// its low 5 bits, so a read of more than 4 bytes wraps around.
fn byte_shift(count: usize, index: usize) -> u32 {
    (8 * (count - 1 - index)) as u32 & 31
}

/// Read multiple bytes as a big-endian 32-bit value, the way the DLL sums
/// them: `byte << shift` added with wraparound.
/// Example: offsets=[0,1] with buffer=[0x12, 0x34] -> 0x1234 = 4660
fn read_unsigned_bytes(buffer: &[u8], offsets: &[usize]) -> ParseResult<u32> {
    if offsets.is_empty() {
        return Err(ParseError::InvalidBufferPattern(
            "No offsets provided".to_string()
        ));
    }

    let mut result: u32 = 0;
    for (i, &offset) in offsets.iter().enumerate() {
        let byte = read_unsigned_byte(buffer, offset)? as u32;
        result = result.wrapping_add(byte.wrapping_shl(byte_shift(offsets.len(), i)));
    }

    Ok(result)
}

/// Like [`read_unsigned_bytes`], but the FIRST byte listed is sign-extended
/// and the result is a signed 32-bit value.
/// Example: offsets=[0,1] with buffer=[0xFF, 0x10]
///   -> ((i8)0xFF as i32) << 8 | 0x10 = -256 + 16 = -240
fn read_signed_bytes(buffer: &[u8], offsets: &[usize]) -> ParseResult<i32> {
    if offsets.is_empty() {
        return Err(ParseError::InvalidBufferPattern(
            "No offsets provided".to_string()
        ));
    }

    let mut result: i32 = 0;
    for (i, &offset) in offsets.iter().enumerate() {
        let byte = if i == 0 {
            read_signed_byte(buffer, offset)? as i32
        } else {
            read_unsigned_byte(buffer, offset)? as i32
        };
        result = result.wrapping_add(byte.wrapping_shl(byte_shift(offsets.len(), i)));
    }

    Ok(result)
}

/// Substitute buffer data patterns in formula
/// Replaces b{...} with unsigned values and s{...} with signed values
pub fn substitute_buffer_data(
    formula: &mut String,
    buffer_data: &[u8],
    formula_type: FormulaType,
) -> ParseResult<()> {
    // We need to process all patterns from end to start to avoid offset issues
    // First, find all patterns
    let mut patterns = Vec::new();
    let chars: Vec<char> = formula.chars().collect();

    let mut i = 0;
    while i < chars.len() {
        if (chars[i] == 'b' || chars[i] == 's') && i + 1 < chars.len() && chars[i + 1] == '{' {
            let pattern_type = chars[i];
            let start = i;

            // Find the closing brace
            let mut j = i + 2;
            while j < chars.len() && chars[j] != '}' {
                j += 1;
            }

            if j >= chars.len() {
                return Err(ParseError::InvalidBufferPattern(
                    format!("Unclosed brace starting at position {}", start)
                ));
            }

            let end = j + 1; // Include the closing brace
            patterns.push((start, end, pattern_type));
            i = end;
        } else {
            i += 1;
        }
    }

    // Process patterns in reverse order to maintain correct positions
    for (start, end, pattern_type) in patterns.into_iter().rev() {
        let pattern_content = &formula[start + 2..end - 1]; // Between { and }
        let offsets = parse_buffer_pattern(pattern_content)?;

        let value_str = if pattern_type == 'b' {
            // Unsigned
            if offsets.len() == 1 {
                let value = read_unsigned_byte(buffer_data, offsets[0])?;
                value.to_string()
            } else {
                let value = read_unsigned_bytes(buffer_data, &offsets)?;
                value.to_string()
            }
        } else {
            // Signed
            if offsets.len() == 1 {
                let value = read_signed_byte(buffer_data, offsets[0])?;
                value.to_string()
            } else {
                let value = read_signed_bytes(buffer_data, &offsets)?;
                value.to_string()
            }
        };

        // For float formulas, format as float if it doesn't have a decimal
        let formatted = if formula_type == FormulaType::Float && !value_str.contains('.') {
            format!("{}.0", value_str)
        } else {
            value_str
        };

        formula.replace_range(start..end, &formatted);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_buffer_pattern() {
        assert_eq!(parse_buffer_pattern("0").unwrap(), vec![0]);
        assert_eq!(parse_buffer_pattern("5").unwrap(), vec![5]);
        assert_eq!(parse_buffer_pattern("0,1").unwrap(), vec![0, 1]);
        assert_eq!(parse_buffer_pattern("10,20,30").unwrap(), vec![10, 20, 30]);

        // Invalid patterns
        assert_eq!(parse_buffer_pattern("0 + 4").unwrap(), vec![4]);
        assert_eq!(parse_buffer_pattern("0+0,0+1").unwrap(), vec![0, 1]);
        assert_eq!(parse_buffer_pattern("+0").unwrap(), vec![0]);
        assert_eq!(parse_buffer_pattern("2*3").unwrap(), vec![6]);
        assert!(parse_buffer_pattern("1-5").is_err());
        assert!(parse_buffer_pattern("3&$20").is_err());
        assert!(parse_buffer_pattern("").is_err());
        assert!(parse_buffer_pattern("abc").is_err());
        assert!(parse_buffer_pattern("1,xyz").is_err());
    }

    #[test]
    fn test_read_unsigned_byte() {
        let buffer = vec![0x05, 0x10, 0xFF];

        assert_eq!(read_unsigned_byte(&buffer, 0).unwrap(), 0x05);
        assert_eq!(read_unsigned_byte(&buffer, 1).unwrap(), 0x10);
        assert_eq!(read_unsigned_byte(&buffer, 2).unwrap(), 0xFF);

        // Out of bounds
        assert!(read_unsigned_byte(&buffer, 3).is_err());
    }

    #[test]
    fn test_read_signed_byte() {
        let buffer = vec![0x05, 0x80, 0xFF];

        assert_eq!(read_signed_byte(&buffer, 0).unwrap(), 5);
        assert_eq!(read_signed_byte(&buffer, 1).unwrap(), -128);
        assert_eq!(read_signed_byte(&buffer, 2).unwrap(), -1);
    }

    #[test]
    fn test_read_unsigned_bytes() {
        let buffer = vec![0x01, 0x02, 0x03, 0x04];

        // Single byte
        assert_eq!(read_unsigned_bytes(&buffer, &[0]).unwrap(), 0x01);

        // Two bytes (big-endian)
        assert_eq!(read_unsigned_bytes(&buffer, &[0, 1]).unwrap(), 0x0102);
        assert_eq!(read_unsigned_bytes(&buffer, &[1, 2]).unwrap(), 0x0203);

        // Four bytes
        assert_eq!(read_unsigned_bytes(&buffer, &[0, 1, 2, 3]).unwrap(), 0x01020304);

        // Reverse order
        assert_eq!(read_unsigned_bytes(&buffer, &[3, 2, 1, 0]).unwrap(), 0x04030201);
    }

    #[test]
    fn test_read_signed_bytes() {
        let buffer = vec![0xFF, 0x10, 0x80, 0x00];

        // Single byte
        assert_eq!(read_signed_bytes(&buffer, &[0]).unwrap(), -1);

        // Two bytes: first byte sign-extended
        // 0xFF sign-extended = -1, shifted left 8 bits = -256, OR with 0x10 = -256 + 16 = -240
        assert_eq!(read_signed_bytes(&buffer, &[0, 1]).unwrap(), -240);

        // 0x10 is positive, so: 16 << 8 | 0x80 = 4096 + 128 = 4224
        assert_eq!(read_signed_bytes(&buffer, &[1, 2]).unwrap(), 4224);
    }

    #[test]
    fn test_substitute_single_byte_unsigned() {
        let buffer = vec![0x05, 0x10];

        let mut formula = String::from("b{0}");
        substitute_buffer_data(&mut formula, &buffer, FormulaType::Integer).unwrap();
        assert_eq!(formula, "5");

        let mut formula = String::from("b{1}");
        substitute_buffer_data(&mut formula, &buffer, FormulaType::Integer).unwrap();
        assert_eq!(formula, "16");

        // In expression
        let mut formula = String::from("b{0}+b{1}");
        substitute_buffer_data(&mut formula, &buffer, FormulaType::Integer).unwrap();
        assert_eq!(formula, "5+16");
    }

    #[test]
    fn test_substitute_single_byte_signed() {
        let buffer = vec![0xFF, 0x7F];

        let mut formula = String::from("s{0}");
        substitute_buffer_data(&mut formula, &buffer, FormulaType::Integer).unwrap();
        assert_eq!(formula, "-1");

        let mut formula = String::from("s{1}");
        substitute_buffer_data(&mut formula, &buffer, FormulaType::Integer).unwrap();
        assert_eq!(formula, "127");
    }

    #[test]
    fn test_substitute_multi_byte_unsigned() {
        let buffer = vec![0x01, 0x02, 0x03];

        // Big-endian: 0x01 << 8 | 0x02 = 256 + 2 = 258
        let mut formula = String::from("b{0,1}");
        substitute_buffer_data(&mut formula, &buffer, FormulaType::Integer).unwrap();
        assert_eq!(formula, "258");

        // Three bytes
        let mut formula = String::from("b{0,1,2}");
        substitute_buffer_data(&mut formula, &buffer, FormulaType::Integer).unwrap();
        assert_eq!(formula, "66051"); // 0x010203
    }

    #[test]
    fn test_substitute_multi_byte_signed() {
        let buffer = vec![0xFF, 0x10];

        // 0xFF is -1 when sign-extended, -1 << 8 = -256, -256 | 0x10 = -240
        let mut formula = String::from("s{0,1}");
        substitute_buffer_data(&mut formula, &buffer, FormulaType::Integer).unwrap();
        assert_eq!(formula, "-240");
    }

    #[test]
    fn test_substitute_float_format() {
        let buffer = vec![0x05];

        let mut formula = String::from("b{0}");
        substitute_buffer_data(&mut formula, &buffer, FormulaType::Float).unwrap();
        assert_eq!(formula, "5.0");
    }

    #[test]
    fn test_substitute_out_of_bounds() {
        let buffer = vec![0x05];

        let mut formula = String::from("b{5}");
        assert!(substitute_buffer_data(&mut formula, &buffer, FormulaType::Integer).is_err());
    }

    #[test]
    fn test_substitute_invalid_pattern() {
        let buffer = vec![0x05];

        // Unclosed brace
        let mut formula = String::from("b{0");
        assert!(substitute_buffer_data(&mut formula, &buffer, FormulaType::Integer).is_err());
    }
}
