// Production formula test suite for Rust implementation
// Run with: cargo test --test production_formulas -- --nocapture

use super::super::{eval_value, eval_check};

struct FormulaTest {
    name: &'static str,
    formula: &'static str,
    buffer: Vec<u8>,
    decimals: i32,
}

struct ConditionTest {
    name: &'static str,
    condition: &'static str,
    formula_type: &'static str,
    buffer: Vec<u8>,
    expected_result: bool,
}

fn print_buffer(label: &str, buffer: &[u8]) {
    print!("{}: [", label);
    for (i, byte) in buffer.iter().take(20).enumerate() {
        print!("{:02X}", byte);
        if i < buffer.len() - 1 && i < 19 {
            print!(" ");
        }
    }
    if buffer.len() > 20 {
        print!(" ...");
    }
    println!("]");
}

#[test]
fn test_production_formulas() {
    let tests = vec![
        FormulaTest {
            name: "Simple byte array i(b{0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16})",
            formula: "i(b{0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16})",
            buffer: vec![0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x10, 0x11],
            decimals: 0,
        },
        FormulaTest {
            name: "Partial byte array i(b{2,3,4})",
            formula: "i(b{2,3,4})",
            buffer: vec![0x00, 0x00, 0x0A, 0x14, 0x1E],
            decimals: 0,
        },
        FormulaTest {
            name: "Complex float formula with 2 decimals",
            formula: "f((((b{0,1} - 76) / 28.17)-((b{2,3} - 76) / 28.17))*100/5.6)",
            buffer: vec![0x4C, 0x00, 0x50, 0x00],
            decimals: 2,
        },
        FormulaTest {
            name: "Float with scaling f(s{1}*191.25/255)",
            formula: "f(s{1}*191.25/255)",
            buffer: vec![0x00, 0xFF],
            decimals: 1,
        },
        FormulaTest {
            name: "Bitwise AND with hex i((b{0} & $0C) / $04)",
            formula: "i((b{0} & $0C) / $04)",
            buffer: vec![0x0C],
            decimals: 0,
        },
        FormulaTest {
            name: "Multi-byte AND with calculation",
            formula: "i(((b{3,2,1,0} & $FFFFF000) / $1000) * 7200 / 4095)",
            buffer: vec![0x00, 0x10, 0x00, 0x00],
            decimals: 0,
        },
        FormulaTest {
            name: "Multi-byte addition",
            formula: "i(b{4}+(b{5}*$100)+(b{6}*$10000)+(b{7}*$1000000))",
            buffer: vec![0x00, 0x00, 0x00, 0x00, 0x01, 0x02, 0x03, 0x04],
            decimals: 0,
        },
        FormulaTest {
            name: "Float with AND and offset",
            formula: "f((((b{53} & $7F)*1)-7767))",
            buffer: {
                let mut buf = vec![0u8; 54];
                buf[53] = 0x7F;
                buf
            },
            decimals: 0,
        },
        FormulaTest {
            name: "Integer division i(b{0 + 4}/100)",
            formula: "i(b{0 + 4}/100)",
            buffer: vec![0x00, 0x00, 0x00, 0x00, 0x64],
            decimals: 0,
        },
        FormulaTest {
            name: "Float division f(b{6,7,8} / 8640)",
            formula: "f(b{6,7,8} / 8640)",
            buffer: vec![0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x20, 0x30],
            decimals: 0,
        },
        FormulaTest {
            name: "Bitshift extraction f((b{3} & $F0)/16)",
            formula: "f((b{3} & $F0)/16)",
            buffer: vec![0x00, 0x00, 0x00, 0xF0],
            decimals: 0,
        },
    ];

    println!("\n=== FORMULA TESTS ===\n");

    let mut passed = 0;
    let total = tests.len();

    for (i, test) in tests.iter().enumerate() {
        println!("Test {}: {}", i + 1, test.name);
        println!("  Formula: {}", test.formula);
        print_buffer("  Buffer", &test.buffer);

        match eval_value(test.formula, &test.buffer, test.decimals) {
            Ok(result) => {
                println!("  ✓ Result: {}", result);
                passed += 1;
            }
            Err(e) => {
                println!("  ✗ FAILED: {:?}", e);
            }
        }
        println!();
    }

    println!("Formula Tests: {}/{} passed\n", passed, total);
    assert_eq!(passed, total, "Not all formula tests passed");
}

#[test]
fn test_production_conditions() {
    let tests = vec![
        ConditionTest {
            name: "Simple AND equals b{9}&$01 ?== $01",
            condition: "b{9}&$01 ?== $01",
            formula_type: "i",
            buffer: {
                let mut buf = vec![0u8; 10];
                buf[9] = 0x01;
                buf
            },
            expected_result: true,
        },
        ConditionTest {
            name: "AND not equals b{10}&$08 ?!= 08",
            condition: "b{10}&$08 ?!= 08",
            formula_type: "i",
            buffer: {
                let mut buf = vec![0u8; 11];
                buf[10] = 0x00;
                buf
            },
            expected_result: true,
        },
        ConditionTest {
            name: "Always true 1?==1",
            condition: "1?==1",
            formula_type: "i",
            buffer: vec![],
            expected_result: true,
        },
        ConditionTest {
            name: "Bitwise AND equals b{8} & $04 ?== $04",
            condition: "b{8} & $04 ?== $04",
            formula_type: "i",
            buffer: {
                let mut buf = vec![0u8; 9];
                buf[8] = 0x04;
                buf
            },
            expected_result: true,
        },
        ConditionTest {
            name: "Shift and mask b{69} >> 4 & $F ?== 13",
            condition: "b{69} >> 4 & $F ?== 13",
            formula_type: "i",
            buffer: {
                let mut buf = vec![0u8; 70];
                buf[69] = 0xD0;
                buf
            },
            expected_result: true,
        },
        ConditionTest {
            name: "Parenthesized AND (b{27} & $70)?==$03",
            condition: "(b{27} & $70)?==$03",
            formula_type: "i",
            buffer: {
                let mut buf = vec![0u8; 28];
                buf[27] = 0x73;
                buf
            },
            expected_result: true,
        },
        ConditionTest {
            name: "Range check with AND ((b{9})?>=$00) && ((b{9})?<=$28)",
            condition: "((b{9})?>=$00) && ((b{9})?<=$28)",
            formula_type: "i",
            buffer: {
                let mut buf = vec![0u8; 10];
                buf[9] = 0x14;
                buf
            },
            expected_result: true,
        },
    ];

    println!("\n=== CONDITION TESTS ===\n");

    let mut passed = 0;
    let total = tests.len();

    for (i, test) in tests.iter().enumerate() {
        println!("Test {}: {}", i + 1, test.name);
        println!("  Condition: {}", test.condition);
        print_buffer("  Buffer", &test.buffer);

        match eval_check(test.formula_type, test.condition, &test.buffer) {
            Ok(result) => {
                if result == test.expected_result {
                    println!("  ✓ Result: {} (expected {})", result, test.expected_result);
                    passed += 1;
                } else {
                    println!("  ✗ FAILED: got {}, expected {}", result, test.expected_result);
                }
            }
            Err(e) => {
                println!("  ✗ FAILED: {:?}", e);
            }
        }
        println!();
    }

    println!("Condition Tests: {}/{} passed\n", passed, total);
    assert_eq!(passed, total, "Not all condition tests passed");
}
