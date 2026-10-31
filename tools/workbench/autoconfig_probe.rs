//! Real Rust auto-configuration probe executing `linda_autoconfigure::enterprise()`
//! (`49` Spring-grade auto-configurations) and emitting JSON over stdout.

use autoconfig_lib::{autoconfigure, json_string_literal, ApplicationContext, EnvironmentBuilder};
use std::io::Read;

fn main() {
    let mut raw = String::new();
    let _ = std::io::stdin().read_to_string(&mut raw);

    let mut env_builder = EnvironmentBuilder::new();
    let mut parsed_props: Vec<(String, String)> = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim().to_owned();
            let val = v.trim().trim_matches('"').to_owned();
            if !key.is_empty() {
                env_builder = env_builder.property(key.clone(), val.clone());
                parsed_props.push((key, val));
            }
        }
    }

    let context = ApplicationContext::new(env_builder.build());
    let suite = autoconfigure::enterprise();
    let suite_names: Vec<&'static str> = suite.iter().map(|c| c.name()).collect();
    let outcome = autoconfigure::apply_all(&suite, &context);
    let entries = context.conditions().entries();

    let (applied_flags, error_text) = match outcome {
        Ok(flags) => (flags, None),
        Err(err) => (Vec::new(), Some(err.to_string())),
    };

    let matched_modules = applied_flags.iter().filter(|&&b| b).count();
    let skipped_modules = applied_flags.iter().filter(|&&b| !b).count();

    let mut modules_json = String::from("[");
    for (idx, name) in suite_names.iter().enumerate() {
        if idx > 0 {
            modules_json.push(',');
        }
        let applied = applied_flags.get(idx).copied().unwrap_or(false);
        modules_json.push_str(&format!(
            "{{\"index\":{},\"name\":{},\"applied\":{}}}",
            idx + 1,
            json_string_literal(name),
            applied
        ));
    }
    modules_json.push(']');

    let mut conditions_json = String::from("[");
    for (idx, entry) in entries.iter().enumerate() {
        if idx > 0 {
            conditions_json.push(',');
        }
        conditions_json.push_str(&format!(
            "{{\"name\":{},\"condition\":{},\"matched\":{},\"message\":{}}}",
            json_string_literal(&entry.name),
            json_string_literal(&entry.condition),
            entry.matched,
            json_string_literal(&entry.message),
        ));
    }
    conditions_json.push(']');

    let err_json = match error_text {
        Some(ref msg) => json_string_literal(msg),
        None => "null".to_owned(),
    };

    println!(
        "{{\"ok\":{},\"suite_total\":{},\"matched_modules\":{},\"skipped_modules\":{},\"property_overrides\":{},\"error\":{},\"modules\":{},\"condition_entries\":{}}}",
        error_text.is_none(),
        suite_names.len(),
        matched_modules,
        skipped_modules,
        parsed_props.len(),
        err_json,
        modules_json,
        conditions_json
    );
}
