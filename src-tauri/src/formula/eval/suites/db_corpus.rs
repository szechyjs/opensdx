//! Runs every distinct formula and condition stored in the compiled
//! `opensdx.sqlite` through the evaluator, so a syntax the real data uses but
//! the evaluator rejects fails here instead of on a live ECU.

use std::collections::BTreeMap;

use rusqlite::{Connection, OpenFlags};

use super::super::{eval_check, eval_value};
use crate::formula::eval::error::{CheckError, ParseError};

pub(super) fn open_db() -> Connection {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/opensdx.sqlite");
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).expect("opensdx.sqlite")
}

/// Deterministic, all-nonzero bytes so formulas dividing by a buffer byte
/// don't hit a divide-by-zero that says nothing about the syntax.
fn sample_buffer() -> Vec<u8> {
    (0..4096u32).map(|i| ((i * 37 + 11) % 250 + 1) as u8).collect()
}

fn error_kind(e: &dyn std::fmt::Debug) -> String {
    let s = format!("{e:?}");
    s.split(|c| c == '(' || c == ' ').next().unwrap_or("").to_string()
}

fn distinct(db: &Connection, sql: &str) -> Vec<(String, String)> {
    let mut stmt = db.prepare(sql).unwrap();
    stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .unwrap()
        .map(|r| r.unwrap())
        .collect()
}

/// Rows in the source data too malformed to have meaningful behavior (typos,
/// several conditions run together). The original DLL returns arbitrary
/// results for them, so they are neither required to evaluate nor compared.
pub(super) const GARBAGE_FORMULAS: [&str; 3] = [
    "s{1,0} * / 64",   // stray operator
    "bs0,1} * 0.0039", // missing `{`
    "b(0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32,33)", // `(` for `{`
];

pub(super) const GARBAGE_CONDITIONS: [&str; 8] = [
    "",
    "( b{0} & $08) ?== 0 \nb{0}",
    "(b{1}&$03 ?== $00) & (b{0}&$07 ?!== $05)",
    "(b{3} & $02)} ?==0",
    "1!== 1",
    "s{0,1}*2.5) ?<= -2.8",
    "(b{0} & $04) ?==$00(b{0} & $02) ?==$0 0(b{0} & $02) ?== $00(b{1} & $80) ?== $00(b{0} & $20) ?== $00",
    "(b{0} & $04) ?== $04(b{1} & $80) ?==  $80(b{0} & $20) ?== $20",
];

fn known_bad_formula(f: &str) -> bool {
    GARBAGE_FORMULAS.contains(&f.trim())
}

/// Garbage rows plus the two typo families the DLL happens to evaluate
/// (`&FF`) or reject (`b{3 & $20}`): evaluating them is not a requirement.
fn known_bad_condition(c: &str) -> bool {
    let amp_in_braces = c
        .split('{')
        .skip(1)
        .any(|rest| rest.split('}').next().is_some_and(|inside| inside.contains('&')));
    amp_in_braces || c.contains("&FF") || GARBAGE_CONDITIONS.contains(&c)
}

fn report(kind: &str, total: usize, failures: BTreeMap<String, Vec<String>>) {
    let count: usize = failures.values().map(Vec::len).sum();
    for (err, items) in &failures {
        println!("{kind}: {} x {err}", items.len());
        for item in items.iter().take(10) {
            println!("    {}", item.chars().take(160).collect::<String>());
        }
    }
    assert_eq!(count, 0, "{count}/{total} {kind} failed to evaluate");
}

#[test]
fn every_db_formula_evaluates() {
    let db = open_db();
    let buf = sample_buffer();
    let mut total = 0;
    let mut failures: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for table in ["parameters", "fault_details", "environmental_conditions"] {
        let rows = distinct(
            &db,
            &format!(
                "SELECT DISTINCT data_type, formula FROM {table} \
                 WHERE formula IS NOT NULL AND TRIM(formula) <> '' \
                 AND data_type IN ('float', 'int', 'binary', 'hex')"
            ),
        );
        for (data_type, formula) in rows {
            if known_bad_formula(&formula) {
                continue;
            }
            total += 1;
            let wrapped = match data_type.as_str() {
                "float" => format!("f({})", formula.trim()),
                _ => format!("i({})", formula.trim()),
            };
            match eval_value(&wrapped, &buf, 2) {
                Ok(_) | Err(ParseError::DivisionByZero) => {}
                Err(e) => failures
                    .entry(error_kind(&e))
                    .or_default()
                    .push(format!("{table} [{data_type}] {formula}")),
            }
        }
    }
    report("formulas", total, failures);
}

#[test]
fn every_db_condition_evaluates() {
    let db = open_db();
    let buf = sample_buffer();
    let mut total = 0;
    let mut failures: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for table in [
        "parameter_lookup_entries",
        "fault_detail_lookup_entries",
        "environmental_condition_lookup_entries",
        "step_branches",
    ] {
        let rows = distinct(&db, &format!("SELECT DISTINCT '{table}', condition FROM {table}"));
        for (_, cond) in rows {
            if known_bad_condition(&cond) {
                continue;
            }
            total += 1;
            // SDX uses a float formula when the row has decimals.
            let ftype = if cond.contains('.') { "f" } else { "i" };
            match eval_check(ftype, &cond, &buf) {
                Ok(_) | Err(CheckError::ParseError(ParseError::DivisionByZero)) => {}
                Err(e) => failures
                    .entry(error_kind(&e))
                    .or_default()
                    .push(format!("{table} {cond:?}  => {e}")),
            }
        }
    }
    report("conditions", total, failures);
}
