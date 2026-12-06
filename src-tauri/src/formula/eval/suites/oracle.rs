//! Comparison with the original SDX formula DLL.
//!
//! `write_oracle_cases` (run on demand) writes every distinct formula and
//! condition in `opensdx.sqlite`, each with a few buffers, plus the hand-written
//! constructs from `production.rs`, to
//! `tools/formula-oracle/cases.tsv`. `tools/formula-oracle/runner.c` feeds that
//! file to the real DLL on Windows and records `results.tsv`. `replay_dll_results`
//! then evaluates the same cases with our code and fails if we reject something
//! the DLL accepts or produce a different value. See the README in that folder.

use std::path::PathBuf;

use super::super::{eval_check, eval_value};
use super::db_corpus::{open_db, GARBAGE_CONDITIONS, GARBAGE_FORMULAS};

fn oracle_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tools/formula-oracle")
}

#[derive(Debug, Clone, PartialEq)]
struct Case {
    /// `v` evaluates a formula (fnparse), `c` checks a condition (fncheck).
    kind: char,
    /// `i` or `f`; only used by conditions (a formula carries its own prefix).
    ftype: char,
    text: String,
    buffer: Vec<u8>,
    decimals: i32,
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

impl Case {
    fn to_fields(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}",
            self.kind,
            self.ftype,
            escape(&self.text),
            hex::encode(&self.buffer),
            self.decimals
        )
    }

    fn from_fields(f: &[&str]) -> Case {
        Case {
            kind: f[0].chars().next().unwrap(),
            ftype: f[1].chars().next().unwrap(),
            text: unescape(f[2]),
            buffer: hex::decode(f[3]).unwrap(),
            decimals: f[4].parse().unwrap(),
        }
    }
}

/// Upper bound on the buffer length a formula needs: the largest offset
/// expression inside any `b{..}`/`s{..}`, treating `+` as a sum of its literals.
fn needed_len(text: &str) -> usize {
    let mut max = 0;
    for rest in text.split('{').skip(1) {
        let inside = rest.split('}').next().unwrap_or("");
        for part in inside.split(',') {
            let sum: usize = part
                .split(|c: char| !c.is_ascii_digit())
                .filter_map(|d| d.parse::<usize>().ok())
                .sum();
            max = max.max(sum + 1);
        }
    }
    max
}

/// Three buffers per text: pseudo-random non-zero, all 0xFF (sign and
/// overflow edges), and ascending. All longer than any offset used.
fn buffers_for(text: &str) -> [Vec<u8>; 3] {
    let len = needed_len(text) + 16;
    [
        (0..len).map(|i| ((i * 37 + 11) % 250 + 1) as u8).collect(),
        vec![0xFF; len],
        (0..len).map(|i| i as u8).collect(),
    ]
}

fn generate_cases() -> Vec<Case> {
    let db = open_db();
    let mut cases = Vec::new();

    for table in ["parameters", "fault_details", "environmental_conditions"] {
        let mut stmt = db
            .prepare(&format!(
                "SELECT DISTINCT data_type, TRIM(formula), COALESCE(decimals, 0) FROM {table} \
                 WHERE formula IS NOT NULL AND TRIM(formula) <> '' \
                 AND data_type IN ('float', 'int', 'binary', 'hex') \
                 ORDER BY 1, 2, 3"
            ))
            .unwrap();
        let rows: Vec<(String, String, i32)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        for (data_type, formula, decimals) in rows {
            let ftype = if data_type == "float" { 'f' } else { 'i' };
            let text = format!("{ftype}({formula})");
            for buffer in buffers_for(&text) {
                cases.push(Case { kind: 'v', ftype, text: text.clone(), buffer, decimals });
            }
        }
    }

    for table in [
        "parameter_lookup_entries",
        "fault_detail_lookup_entries",
        "environmental_condition_lookup_entries",
        "step_branches",
    ] {
        let mut stmt = db
            .prepare(&format!("SELECT DISTINCT condition FROM {table} ORDER BY 1"))
            .unwrap();
        let rows: Vec<String> =
            stmt.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        for text in rows {
            // SDX picks a float check when the row has decimals; the text is the best proxy.
            let ftype = if text.contains('.') { 'f' } else { 'i' };
            for buffer in buffers_for(&text) {
                cases.push(Case { kind: 'c', ftype, text: text.clone(), buffer, decimals: 0 });
            }
        }
    }

    // The hand-written constructs, with their exact buffers, so the DLL checks them too.
    for c in super::production::formula_cases() {
        let ftype = c.formula.chars().next().unwrap().to_ascii_lowercase();
        cases.push(Case { kind: 'v', ftype, text: c.formula.to_string(), buffer: c.buffer, decimals: c.decimals });
    }
    for c in super::production::condition_cases() {
        let ftype = c.formula_type.chars().next().unwrap();
        cases.push(Case { kind: 'c', ftype, text: c.condition.to_string(), buffer: c.buffer, decimals: 0 });
    }

    cases.sort_by(|a, b| (a.kind, a.ftype, &a.text, a.decimals).cmp(&(b.kind, b.ftype, &b.text, b.decimals)));
    cases.dedup();
    cases
}

#[test]
#[ignore = "writes tools/formula-oracle/cases.tsv; run with: cargo test write_oracle_cases -- --ignored"]
fn write_oracle_cases() {
    let cases = generate_cases();
    let body: String = cases.iter().map(|c| c.to_fields() + "\n").collect();
    std::fs::write(oracle_dir().join("cases.tsv"), body).unwrap();
    println!("wrote {} cases", cases.len());
}

/// What the DLL answered for one case.
#[derive(Debug, PartialEq)]
enum Dll {
    Value(String),
    Check(bool),
    Error,
    /// Not comparable: the DLL crashed or could not be called.
    Unusable,
}

fn parse_dll(kind: char, ret: &str, out: &str) -> Dll {
    match (kind, ret) {
        ('v', "1") => Dll::Value(out.trim().to_string()),
        ('c', "1") => Dll::Check(true),
        ('c', "0") => Dll::Check(false),
        (_, "-1") | (_, "0") | (_, "EXC") => Dll::Error,
        _ => Dll::Unusable,
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
enum Class {
    Same,
    /// We accept what the DLL rejects (the evaluator is a deliberate superset).
    OursMorePermissive,
    /// We reject what the DLL accepts.
    OursRejects,
    /// Both accept but disagree.
    Differ,
    NotComparable,
    /// A source row too malformed for the DLL's answer to mean anything.
    Garbage,
}

/// Conditions that compare against a buffer value (`b{0,1} ?<= b{2,3}`) are a
/// deliberate extension: the DLL reads the right side with `atoi` and sees 0.
fn is_extension(case: &Case) -> bool {
    case.kind == 'c'
        && case.text.split_once('?').is_some_and(|(_, right)| right.contains("b{") || right.contains("s{"))
}

fn is_garbage(case: &Case) -> bool {
    let text = case.text.trim();
    let inner = text.strip_prefix(['i', 'f']).and_then(|t| t.strip_prefix('(')).and_then(|t| t.strip_suffix(')')).unwrap_or(text);
    GARBAGE_CONDITIONS.contains(&case.text.as_str()) || GARBAGE_FORMULAS.contains(&inner.trim())
}

fn classify(case: &Case, dll: &Dll) -> (Class, String) {
    if is_garbage(case) {
        return (Class::Garbage, String::new());
    }
    let (class, detail) = compare(case, dll);
    if class == Class::Differ && is_extension(case) {
        return (Class::OursMorePermissive, detail);
    }
    (class, detail)
}

fn compare(case: &Case, dll: &Dll) -> (Class, String) {
    let ours = match case.kind {
        'v' => eval_value(&case.text, &case.buffer, case.decimals).map(|s| s.trim().to_string()).map_err(|e| e.to_string()),
        _ => eval_check(&case.ftype.to_string(), &case.text, &case.buffer)
            .map(|b| b.to_string())
            .map_err(|e| e.to_string()),
    };
    let dll_text = match dll {
        Dll::Value(s) => Some(s.clone()),
        Dll::Check(b) => Some(b.to_string()),
        Dll::Error => None,
        Dll::Unusable => return (Class::NotComparable, String::new()),
    };
    match (dll_text, ours) {
        (None, Err(_)) => (Class::Same, String::new()),
        (None, Ok(o)) => (Class::OursMorePermissive, format!("dll: error, ours: {o}")),
        (Some(d), Err(e)) => (Class::OursRejects, format!("dll: {d}, ours: error ({e})")),
        (Some(d), Ok(o)) if d == o => (Class::Same, String::new()),
        (Some(d), Ok(o)) => (Class::Differ, format!("dll: {d}, ours: {o}")),
    }
}

#[test]
fn replay_dll_results() {
    let path = oracle_dir().join("results.tsv");
    let Ok(body) = std::fs::read_to_string(&path) else {
        println!("no {}; run the Windows step first (see tools/formula-oracle/README.md)", path.display());
        return;
    };

    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    let mut examples: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    let mut bad = 0;
    let mut dump = String::new();
    for line in body.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        assert_eq!(f.len(), 8, "bad results line: {line}");
        let case = Case::from_fields(&f[..5]);
        let dll = parse_dll(case.kind, f[5], &unescape(f[6]));
        let (class, detail) = classify(&case, &dll);
        let key = format!("{:?}", class);
        *counts.entry(key.clone()).or_default() += 1;
        if !matches!(class, Class::Same | Class::Garbage) {
            let shown: String = case.text.chars().take(120).collect();
            let ex = examples.entry(key.clone()).or_default();
            if ex.len() < 15 {
                ex.push(format!("[{}] {:?}  {}  (dll error text: {})", case.ftype, shown, detail, unescape(f[7]).trim()));
            }
            dump.push_str(&format!(
                "{key}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                case.kind,
                case.ftype,
                case.decimals,
                escape(&case.text),
                hex::encode(&case.buffer[..case.buffer.len().min(24)]),
                escape(&format!("{detail} | {}", unescape(f[7]).trim())),
            ));
        }
        bad += usize::from(matches!(class, Class::OursRejects | Class::Differ));
    }

    if let Ok(path) = std::env::var("ORACLE_DUMP") {
        std::fs::write(path, dump).unwrap();
    }
    println!("{counts:#?}");
    for (class, ex) in &examples {
        println!("{class}:");
        for e in ex {
            println!("    {e}");
        }
    }
    assert_eq!(bad, 0, "{bad} cases where we reject what the DLL accepts or disagree with it");
}

/// Every hand-written case with an expected value, checked against what the
/// DLL returned for the same input: where the DLL accepts the input it must give
/// our expected value. Cases the DLL rejects are the documented extensions.
#[test]
fn production_expectations_match_dll() {
    let path = oracle_dir().join("results.tsv");
    let Ok(body) = std::fs::read_to_string(&path) else {
        println!("no {}; run the Windows step first", path.display());
        return;
    };
    let mut recorded = std::collections::HashMap::new();
    for line in body.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let case = Case::from_fields(&f[..5]);
        recorded.insert(
            (case.kind, case.ftype, case.text.clone(), case.buffer.clone(), case.decimals),
            parse_dll(case.kind, f[5], &unescape(f[6])),
        );
    }

    let (mut confirmed, mut rejected, mut wrong) = (0, Vec::new(), Vec::new());
    let mut check = |key: (char, char, String, Vec<u8>, i32), expected: Dll| match recorded.get(&key) {
        None => wrong.push(format!("not in results.tsv (rerun the Windows step): {}", key.2)),
        Some(Dll::Error) => rejected.push(key.2.clone()),
        // the DLL answers (it reads the right side as 0), but the case is a documented extension
        Some(_) if is_extension(&Case { kind: key.0, ftype: key.1, text: key.2.clone(), buffer: vec![], decimals: 0 }) => {
            rejected.push(key.2.clone())
        }
        Some(Dll::Unusable) => {}
        Some(got) if *got == expected => confirmed += 1,
        Some(got) => wrong.push(format!("{}: expected {expected:?}, DLL gave {got:?}", key.2)),
    };
    for c in super::production::formula_cases() {
        let ftype = c.formula.chars().next().unwrap().to_ascii_lowercase();
        check(('v', ftype, c.formula.to_string(), c.buffer, c.decimals), Dll::Value(c.expected.to_string()));
    }
    for c in super::production::condition_cases() {
        let ftype = c.formula_type.chars().next().unwrap();
        check(('c', ftype, c.condition.to_string(), c.buffer, 0), Dll::Check(c.expected));
    }

    println!("confirmed by the DLL: {confirmed}; rejected by the DLL (extensions): {}", rejected.len());
    for r in &rejected {
        println!("    {r}");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(kind: char, ftype: char, text: &str, buffer: &[u8], decimals: i32) -> Case {
        Case { kind, ftype, text: text.to_string(), buffer: buffer.to_vec(), decimals }
    }

    #[test]
    fn fields_round_trip_with_awkward_text() {
        let c = case('c', 'i', "a\tb\nc\\d", &[0, 255, 7], 2);
        let line = c.to_fields();
        assert_eq!(Case::from_fields(&line.split('\t').collect::<Vec<_>>()), c);
    }

    #[test]
    fn needed_len_covers_offset_expressions() {
        assert_eq!(needed_len("i(b{0})"), 1);
        assert_eq!(needed_len("i(b{0 + 4}/100)"), 5);
        assert_eq!(needed_len("i(b{3,2,1,0})"), 4);
        assert_eq!(needed_len("1?==1"), 0);
    }

    #[test]
    fn classification_covers_every_outcome() {
        let v = case('v', 'i', "i(b{0}+1)", &[4], 0);
        assert_eq!(classify(&v, &Dll::Value(" 5".trim().into())).0, Class::Same);
        assert_eq!(classify(&v, &Dll::Value("6".into())).0, Class::Differ);
        assert_eq!(classify(&v, &Dll::Error).0, Class::OursMorePermissive);
        assert_eq!(classify(&v, &Dll::Unusable).0, Class::NotComparable);

        let bad = case('v', 'i', "i(b{0}", &[4], 0);
        assert_eq!(classify(&bad, &Dll::Error).0, Class::Same);
        assert_eq!(classify(&bad, &Dll::Value("5".into())).0, Class::OursRejects);

        let c = case('c', 'i', "b{0}?==4", &[4], 0);
        assert_eq!(classify(&c, &Dll::Check(true)).0, Class::Same);
        assert_eq!(classify(&c, &Dll::Check(false)).0, Class::Differ);
    }

    #[test]
    fn dll_return_codes() {
        assert_eq!(parse_dll('v', "1", " 12"), Dll::Value("12".into()));
        assert_eq!(parse_dll('v', "-1", ""), Dll::Error);
        assert_eq!(parse_dll('c', "0", ""), Dll::Check(false));
        assert_eq!(parse_dll('c', "EXC", ""), Dll::Error);
        assert_eq!(parse_dll('c', "CRASH", ""), Dll::Unusable);
    }
}
