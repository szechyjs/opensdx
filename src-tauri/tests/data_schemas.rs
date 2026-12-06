//! Every YAML file under `data/` must validate against its JSON Schema.

use std::path::{Path, PathBuf};

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../data")
}

fn validate_dir(dir: &str, schema_file: &str) {
    let schema_path = data_dir().join("schema").join(schema_file);
    let schema: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&schema_path).unwrap()).unwrap();
    let validator = jsonschema::validator_for(&schema).expect("valid schema");

    let mut files: Vec<PathBuf> = std::fs::read_dir(data_dir().join(dir))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "yaml"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no YAML files in data/{dir}");

    let mut problems = Vec::new();
    for file in &files {
        let name = file.file_name().unwrap().to_string_lossy();
        let value: serde_json::Value = match serde_yaml::from_str(&std::fs::read_to_string(file).unwrap()) {
            Ok(v) => v,
            Err(e) => {
                problems.push(format!("{name}: not valid YAML: {e}"));
                continue;
            }
        };
        for error in validator.iter_errors(&value) {
            problems.push(format!("{name}: {}: {error}", error.instance_path()));
        }
    }

    let shown: Vec<_> = problems.iter().take(40).cloned().collect();
    assert!(
        problems.is_empty(),
        "{} problem(s) in data/{dir} against {schema_file}:\n{}{}",
        problems.len(),
        shown.join("\n"),
        if problems.len() > shown.len() { "\n..." } else { "" }
    );
}

#[test]
fn ecu_files_match_schema() {
    validate_dir("ecus", "ecu.schema.json");
}

#[test]
fn vehicle_files_match_schema() {
    validate_dir("vehicles", "vehicle.schema.json");
}

#[test]
fn schema_rejects_bad_data() {
    let schema: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(data_dir().join("schema/ecu.schema.json")).unwrap(),
    )
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let missing_bus = serde_json::json!({"id": 1, "name": "X", "protocol": "kwp2000"});
    let unknown_key = serde_json::json!({"id": 1, "name": "X", "protocol": "kwp2000", "bus": "can_b", "typo": 1});
    let bad_enum = serde_json::json!({"id": 1, "name": "X", "protocol": "kwp2000", "bus": "usb"});
    for bad in [missing_bus, unknown_key, bad_enum] {
        assert!(!validator.is_valid(&bad), "should be rejected: {bad}");
    }
}
