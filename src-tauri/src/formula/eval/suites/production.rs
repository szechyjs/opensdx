//! One case per distinct formula construct, with hand-computed expected
//! results. `db_corpus` checks that every row in the database evaluates; this
//! file checks that the constructs evaluate to the right value.
//!
//! Each case says where it comes from. `Origin::Db` cases are taken verbatim
//! from the data (up to whitespace), and `db_cases_exist_in_the_database`
//! enforces that. `Origin::Synthetic` cases are invented to cover a construct
//! or edge the data does not exercise. The oracle replays all of them against
//! the original DLL too.

use super::super::{eval_check, eval_value};
use super::db_corpus::open_db;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Origin {
    Db,
    Synthetic,
}

pub(super) struct FormulaCase {
    pub(super) origin: Origin,
    pub(super) formula: &'static str,
    pub(super) buffer: Vec<u8>,
    pub(super) decimals: i32,
    pub(super) expected: &'static str,
}

pub(super) struct ConditionCase {
    pub(super) origin: Origin,
    pub(super) condition: &'static str,
    pub(super) formula_type: &'static str,
    pub(super) buffer: Vec<u8>,
    pub(super) expected: bool,
}

fn buf_with(len: usize, at: &[(usize, u8)]) -> Vec<u8> {
    let mut buf = vec![0u8; len];
    for &(i, v) in at {
        buf[i] = v;
    }
    buf
}

fn formula(formula: &'static str, buffer: Vec<u8>, decimals: i32, expected: &'static str) -> FormulaCase {
    FormulaCase { origin: Origin::Db, formula, buffer, decimals, expected }
}

fn synthetic_formula(formula: &'static str, buffer: Vec<u8>, decimals: i32, expected: &'static str) -> FormulaCase {
    FormulaCase { origin: Origin::Synthetic, formula, buffer, decimals, expected }
}

fn cond(condition: &'static str, buffer: Vec<u8>, expected: bool) -> ConditionCase {
    ConditionCase { origin: Origin::Db, condition, formula_type: "i", buffer, expected }
}

fn synthetic_cond(condition: &'static str, buffer: Vec<u8>, expected: bool) -> ConditionCase {
    ConditionCase { origin: Origin::Synthetic, condition, formula_type: "i", buffer, expected }
}

fn synthetic_float_cond(condition: &'static str, buffer: Vec<u8>, expected: bool) -> ConditionCase {
    ConditionCase { origin: Origin::Synthetic, condition, formula_type: "f", buffer, expected }
}

pub(super) fn formula_cases() -> Vec<FormulaCase> {
    vec![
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
        synthetic_formula("f((b{1} >> 4) * 2)", vec![0, 0xA0], 0, "20"),
        // Arithmetic inside buffer offsets (b{0 + 4}, b{0 + 0,0 + 1})
        formula("i(b{0 + 4}/100)", vec![0, 0, 0, 0, 0x64], 0, "1"),
        synthetic_formula("f(b{0 + 0,0 + 1} * 0.1)", vec![0x01, 0x00], 1, "25.6"),
    ]
}

#[test]
fn production_formulas() {
    for case in &formula_cases() {
        let got = eval_value(case.formula, &case.buffer, case.decimals);
        assert_eq!(got.as_deref(), Ok(case.expected), "formula {}", case.formula);
    }
}

pub(super) fn condition_cases() -> Vec<ConditionCase> {
    vec![
        cond("b{9}&$01 ?== $01", buf_with(10, &[(9, 0x01)]), true),
        cond("b{9}&$01 ?== $01", buf_with(10, &[(9, 0x02)]), false),
        cond("b{10}&$08 ?!= 08", buf_with(11, &[(10, 0x00)]), true),
        cond("1?==1", vec![], true),
        cond("b{8} & $04 ?== $04", buf_with(9, &[(8, 0x04)]), true),
        cond("b{69} >> 4 & $F ?== 13", buf_with(70, &[(69, 0xD0)]), true),
        synthetic_cond("(b{27} & $70)?==$70", buf_with(28, &[(27, 0x73)]), true),
        // The mask $70 can never produce $03; the data has such rows and they
        // simply never match.
        cond("(b{27} & $70)?==$03", buf_with(28, &[(27, 0x73)]), false),
        cond("(b{0} & $0F) ?==$04", vec![0xF4], true),
        // Comparison operators
        synthetic_cond("b{0}?>5", vec![6], true),
        synthetic_cond("b{0}?<5", vec![6], false),
        synthetic_cond("b{0}?>=6", vec![6], true),
        synthetic_cond("b{0}?<=5", vec![6], false),
        synthetic_cond("b{0}?<<7", vec![6], true),
        synthetic_cond("b{0}?>>5", vec![6], true),
        // Arithmetic and sign in offsets
        synthetic_cond("(b{0 + 1} & $08) ?== 0", vec![0xFF, 0x08], false),
        cond("(b{+0} & $40) ?==0", vec![0x40], false),
        // Conjunctions: `&&` between parenthesized comparisons
        cond("((b{9})?>=$00) && ((b{9})?<=$28)", buf_with(10, &[(9, 0x14)]), true),
        cond("((b{9})?>=$00) && ((b{9})?<=$28)", buf_with(10, &[(9, 0x30)]), false),
        // `&&` between bare comparisons, where the first part's `?` is not in parens
        synthetic_cond("b{0}?>1 && b{1}?<5", vec![2, 4], true),
        synthetic_cond("b{0}?>1 && b{1}?<5", vec![2, 9], false),
        // A single `&` between parenthesized comparisons
        synthetic_cond("(b{0}&$01 ?== $01) & (b{1}&$02 ?== $02)", vec![1, 2], true),
        synthetic_cond("(b{0}&$01 ?== $01) & (b{1}&$02 ?== $02)", vec![1, 0], false),
        // The right side can be another buffer value
        cond("b{0,1} ?<= b{2,3}", vec![0x00, 0x05, 0x00, 0x07], true),
        cond("b{0,1} ?<< b{2,3}", vec![0x00, 0x09, 0x00, 0x07], false),
        // Float conditions with decimals
        synthetic_float_cond("(s{0,1} * 0.1) ?< 5.0", vec![0x00, 0x20], true),
        synthetic_float_cond("(s{0,1} * 0.1) ?<= -2.0", vec![0xFF, 0xE0], true),
    ]
}

#[test]
fn production_conditions() {
    for case in &condition_cases() {
        let got = eval_check(case.formula_type, case.condition, &case.buffer);
        assert_eq!(got, Ok(case.expected), "condition {}", case.condition);
    }
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

#[test]
fn db_cases_exist_in_the_database() {
    let db = open_db();
    let mut known = std::collections::HashSet::new();
    for table in ["parameters", "fault_details", "environmental_conditions"] {
        let mut stmt = db
            .prepare(&format!("SELECT DISTINCT formula FROM {table} WHERE formula IS NOT NULL"))
            .unwrap();
        known.extend(stmt.query_map([], |r| r.get::<_, String>(0)).unwrap().map(|r| squash(&r.unwrap())));
    }
    for table in [
        "parameter_lookup_entries",
        "fault_detail_lookup_entries",
        "environmental_condition_lookup_entries",
        "step_branches",
    ] {
        let mut stmt = db.prepare(&format!("SELECT DISTINCT condition FROM {table}")).unwrap();
        known.extend(stmt.query_map([], |r| r.get::<_, String>(0)).unwrap().map(|r| squash(&r.unwrap())));
    }

    for case in formula_cases().iter().filter(|c| c.origin == Origin::Db) {
        // the case carries its `f(...)`/`i(...)` wrapper; the data does not
        let body = &case.formula[2..case.formula.len() - 1];
        assert!(known.contains(&squash(body)), "not in the database: {}", case.formula);
    }
    for case in condition_cases().iter().filter(|c| c.origin == Origin::Db) {
        assert!(known.contains(&squash(case.condition)), "not in the database: {}", case.condition);
    }
}
