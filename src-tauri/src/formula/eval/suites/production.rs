//! Formulas and conditions as they appear in the SDX data, one case per
//! distinct construct, with hand-computed expected results. `db_corpus` checks
//! that every row in the database evaluates; this file checks that the
//! constructs evaluate to the right value.

use super::super::{eval_check, eval_value};

struct FormulaCase {
    formula: &'static str,
    buffer: Vec<u8>,
    decimals: i32,
    expected: &'static str,
}

struct ConditionCase {
    condition: &'static str,
    formula_type: &'static str,
    buffer: Vec<u8>,
    expected: bool,
}

fn buf_with(len: usize, at: &[(usize, u8)]) -> Vec<u8> {
    let mut buf = vec![0u8; len];
    for &(i, v) in at {
        buf[i] = v;
    }
    buf
}

fn formula(formula: &'static str, buffer: Vec<u8>, decimals: i32, expected: &'static str) -> FormulaCase {
    FormulaCase { formula, buffer, decimals, expected }
}

fn cond(condition: &'static str, buffer: Vec<u8>, expected: bool) -> ConditionCase {
    ConditionCase { condition, formula_type: "i", buffer, expected }
}

fn float_cond(condition: &'static str, buffer: Vec<u8>, expected: bool) -> ConditionCase {
    ConditionCase { condition, formula_type: "f", buffer, expected }
}

#[test]
fn production_formulas() {
    let cases = vec![
        // Multi-byte reads, big-endian
        formula("i(b{2,3,4})", vec![0, 0, 0x0A, 0x14, 0x1E], 0, "660510"),
        formula("f(b{6,7,8} / 8640)", vec![0, 0, 0, 0, 0, 0, 0x10, 0x20, 0x30], 0, "122"),
        formula(
            "i(b{4}+(b{5}*$100)+(b{6}*$10000)+(b{7}*$1000000))",
            vec![0, 0, 0, 0, 1, 2, 3, 4],
            0,
            "67305985",
        ),
        // Signed read
        formula("f(s{1}*191.25/255)", vec![0x00, 0xFF], 1, "-0.8"),
        // Float arithmetic only
        formula(
            "f((((b{0,1} - 76) / 28.17)-((b{2,3} - 76) / 28.17))*100/5.6)",
            vec![0x4C, 0x00, 0x50, 0x00],
            2,
            "-649.12",
        ),
        // Integer bitwise
        formula("i((b{0} & $0C) / $04)", vec![0x0C], 0, "3"),
        formula(
            "i(((b{3,2,1,0} & $FFFFF000) / $1000) * 7200 / 4095)",
            vec![0x00, 0x10, 0x00, 0x00],
            0,
            "1",
        ),
        // Bitwise masking inside float formulas (193 float rows in the data)
        formula("f((((b{53} & $7F)*1)-7767))", buf_with(54, &[(53, 0x7F)]), 0, "-7640"),
        formula("f((b{3} & $F0)/16)", vec![0, 0, 0, 0xF0], 0, "15"),
        formula("f((b{0}& $0F)/3)", vec![0x1F], 1, "5.0"),
        formula("f((b{0}& $F0)/48)", vec![0x90], 2, "3.00"),
        formula("f((b{1} >> 4) * 2)", vec![0, 0xA0], 0, "20"),
        // Arithmetic inside buffer offsets (b{0 + 4}, b{0 + 0,0 + 1})
        formula("i(b{0 + 4}/100)", vec![0, 0, 0, 0, 0x64], 0, "1"),
        formula("f(b{0 + 0,0 + 1} * 0.1)", vec![0x01, 0x00], 1, "25.6"),
    ];

    for case in &cases {
        let got = eval_value(case.formula, &case.buffer, case.decimals);
        assert_eq!(got.as_deref(), Ok(case.expected), "formula {}", case.formula);
    }
}

#[test]
fn production_conditions() {
    let cases = vec![
        cond("b{9}&$01 ?== $01", buf_with(10, &[(9, 0x01)]), true),
        cond("b{9}&$01 ?== $01", buf_with(10, &[(9, 0x02)]), false),
        cond("b{10}&$08 ?!= 08", buf_with(11, &[(10, 0x00)]), true),
        cond("1?==1", vec![], true),
        cond("b{8} & $04 ?== $04", buf_with(9, &[(8, 0x04)]), true),
        cond("b{69} >> 4 & $F ?== 13", buf_with(70, &[(69, 0xD0)]), true),
        cond("(b{27} & $70)?==$70", buf_with(28, &[(27, 0x73)]), true),
        // The mask $70 can never produce $03; the data has such rows and they
        // simply never match.
        cond("(b{27} & $70)?==$03", buf_with(28, &[(27, 0x73)]), false),
        cond("(b{0} & $0F) ?==$04", vec![0xF4], true),
        // Comparison operators
        cond("b{0}?>5", vec![6], true),
        cond("b{0}?<5", vec![6], false),
        cond("b{0}?>=6", vec![6], true),
        cond("b{0}?<=5", vec![6], false),
        cond("b{0}?<<7", vec![6], true),
        cond("b{0}?>>5", vec![6], true),
        // Arithmetic and sign in offsets
        cond("(b{0 + 1} & $08) ?== 0", vec![0xFF, 0x08], false),
        cond("(b{+0} & $40) ?==0", vec![0x40], false),
        // Conjunctions: `&&` between parenthesized comparisons
        cond("((b{9})?>=$00) && ((b{9})?<=$28)", buf_with(10, &[(9, 0x14)]), true),
        cond("((b{9})?>=$00) && ((b{9})?<=$28)", buf_with(10, &[(9, 0x30)]), false),
        // `&&` between bare comparisons, where the first part's `?` is not in parens
        cond("b{0}?>1 && b{1}?<5", vec![2, 4], true),
        cond("b{0}?>1 && b{1}?<5", vec![2, 9], false),
        // A single `&` between parenthesized comparisons
        cond("(b{0}&$01 ?== $01) & (b{1}&$02 ?== $02)", vec![1, 2], true),
        cond("(b{0}&$01 ?== $01) & (b{1}&$02 ?== $02)", vec![1, 0], false),
        // The right side can be another buffer value
        cond("b{0,1} ?<= b{2,3}", vec![0x00, 0x05, 0x00, 0x07], true),
        cond("b{0,1} ?<< b{2,3}", vec![0x00, 0x09, 0x00, 0x07], false),
        // Float conditions with decimals
        float_cond("(s{0,1} * 0.1) ?< 5.0", vec![0x00, 0x20], true),
        float_cond("(s{0,1} * 0.1) ?<= -2.0", vec![0xFF, 0xE0], true),
    ];

    for case in &cases {
        let got = eval_check(case.formula_type, case.condition, &case.buffer);
        assert_eq!(got, Ok(case.expected), "condition {}", case.condition);
    }
}
