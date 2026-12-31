// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================

//! Checks bilingual examples in isolated consumers with documented minimal
//! dependencies.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process;
use std::process::Command;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use semver::Version;
use semver::VersionReq;
use serde_json::Value as JsonValue;
use serde_json::from_slice;
use toml::Table;

use super::super::ExampleMode;
use super::super::MarkdownExample;

// Package name, enabled features, and whether default features are enabled.
type ProfileDependency = (&'static str, &'static [&'static str], bool);

struct Profile {
    id: &'static str,
    examples: [(&'static str, &'static str); 2],
    dependencies: &'static [ProfileDependency],
}

type CanonicalDeclarations = BTreeMap<String, (String, Vec<String>, bool)>;

const PROFILES: &[Profile] = &[
    Profile {
        id: "quick-start",
        examples: [("README.md", "quick-start"), ("README.zh_CN.md", "quick-start")],
        dependencies: &[("qubit-value", &["converter"], false), ("qubit-datatype", &[], false)],
    },
    Profile {
        id: "time-type",
        examples: [
            ("doc/user_guide.md", "time-type"),
            ("doc/user_guide.zh_CN.md", "time-type"),
        ],
        dependencies: &[("qubit-value", &["time"], false), ("time", &["parsing"], true)],
    },
    Profile {
        id: "complete-install",
        examples: [
            ("doc/user_guide.md", "time-type"),
            ("doc/user_guide.zh_CN.md", "time-type"),
        ],
        dependencies: &[
            ("qubit-value", &["all"], true),
            ("qubit-datatype", &["converter"], false),
            ("bigdecimal", &[], true),
            ("qubit-budget", &["json"], true),
            ("qubit-json", &[], true),
            ("qubit-redact", &[], false),
            ("serde", &["derive"], true),
            ("serde_json", &[], true),
            ("time", &["parsing"], true),
        ],
    },
    Profile {
        id: "conversion",
        examples: [
            ("doc/user_guide.md", "conversion"),
            ("doc/user_guide.zh_CN.md", "conversion"),
        ],
        dependencies: &[
            ("qubit-value", &["converter"], false),
            ("qubit-datatype", &["converter"], false),
        ],
    },
    Profile {
        id: "natural-json",
        examples: [
            ("doc/user_guide.md", "natural-json"),
            ("doc/user_guide.zh_CN.md", "natural-json"),
        ],
        dependencies: &[
            ("qubit-value", &["natural-json"], false),
            ("qubit-datatype", &[], false),
        ],
    },
    Profile {
        id: "redacted-output",
        examples: [
            ("doc/user_guide.md", "redacted-output"),
            ("doc/user_guide.zh_CN.md", "redacted-output"),
        ],
        dependencies: &[("qubit-value", &["redact"], false), ("qubit-redact", &[], false)],
    },
];

/// Checks each documented dependency profile and retains failed fixtures for
/// diagnosis.
pub(crate) fn run_minimal_examples(
    root: &Path,
    documents: &[(&str, BTreeMap<String, MarkdownExample>)],
) -> Result<(), String> {
    let temp_root = temp_root();
    fs::create_dir_all(&temp_root).map_err(|error| format!("cannot create {}: {error}", temp_root.display()))?;
    let result: Result<(), String> = (|| {
        for profile in PROFILES {
            profile_declarations(root, profile)?;
            for (document, example_id) in profile.examples {
                let extracted = documents
                    .iter()
                    .find(|(path, _)| *path == document)
                    .map(|(_, examples)| examples)
                    .ok_or_else(|| format!("{document}: minimal profile `{}` has no extracted document", profile.id))?;
                let example = extracted.get(example_id).ok_or_else(|| {
                    format!(
                        "{document}: minimal profile `{}` is missing example `{example_id}`",
                        profile.id
                    )
                })?;
                let text = fs::read_to_string(root.join(document)).map_err(|error| format!("{document}: {error}"))?;
                let declarations = marked_toml_block(&text, profile.id).ok_or_else(|| {
                    format!(
                        "{document}: missing marked TOML dependencies for profile `{}`",
                        profile.id
                    )
                })?;
                check_profile(root, &temp_root, profile.id, &[(document, example)], &declarations)?;
            }
        }
        check_negative_examples(root, &temp_root)?;
        Ok(())
    })();
    if let Err(error) = result {
        // A failed fixture is intentionally retained for diagnosis.
        return Err(format!("{error}\nfixture retained at {}", temp_root.display()));
    }
    fs::remove_dir_all(&temp_root).map_err(|error| format!("cannot remove {}: {error}", temp_root.display()))?;
    Ok(())
}

/// Extracts matching bilingual dependency blocks and checks the required
/// versions and features.
fn profile_declarations(root: &Path, profile: &Profile) -> Result<String, String> {
    let mut blocks = Vec::new();
    for (document, _) in profile.examples {
        let text = fs::read_to_string(root.join(document)).map_err(|error| format!("{document}: {error}"))?;
        let block = marked_toml_block(&text, profile.id).ok_or_else(|| {
            format!(
                "{document}: missing marked TOML dependencies for profile `{}`",
                profile.id
            )
        })?;
        blocks.push(block);
    }
    let block = matching_blocks(profile.id, &blocks)?;
    validate_declarations(root, profile, &block)?;
    Ok(block)
}

/// Returns the shared dependency declaration, rejecting missing or divergent
/// language blocks.
fn matching_blocks(profile: &str, blocks: &[String]) -> Result<String, String> {
    let first = blocks.first().ok_or("profile has no language documents")?;
    let expected =
        canonical_declarations(first).ok_or_else(|| format!("profile `{profile}` has invalid dependency TOML"))?;
    if blocks
        .iter()
        .skip(1)
        .any(|block| canonical_declarations(block).as_ref() != Some(&expected))
    {
        return Err(format!("bilingual dependency blocks differ for profile `{profile}`"));
    }
    Ok(first.clone())
}

/// Extracts the first TOML fence following the dependency marker for one
/// profile.
#[must_use]
fn marked_toml_block(document: &str, profile: &str) -> Option<String> {
    let marker = format!("<!-- minimal-dependencies: {profile} -->");
    let tail = document.split_once(&marker)?.1;
    let fence = tail.find("```toml")? + "```toml".len();
    let body = tail[fence..].trim_start_matches(['\r', '\n']);
    Some(body.split_once("```")?.0.trim().to_owned())
}

/// Canonicalizes declaration fields so semantically equal caret spellings
/// compare equally.
fn canonical_declarations(block: &str) -> Option<CanonicalDeclarations> {
    let mut result = BTreeMap::new();
    let mut in_dependencies = false;
    for line in block.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if line == "[dependencies]" {
            in_dependencies = true;
            continue;
        }
        if !in_dependencies {
            return None;
        }
        let (name, value) = line.split_once('=')?;
        let (version, features, defaults) = parse_inline_dependency(value.trim())?;
        let name = name.trim().to_owned();
        if result.contains_key(&name) {
            return None;
        }
        result.insert(name, (canonicalize_version_requirement(&version)?, features, defaults));
    }
    Some(result)
}

/// Checks dependency declarations against the package, compatible version,
/// feature, and defaults contract.
fn validate_declarations(root: &Path, profile: &Profile, block: &str) -> Result<(), String> {
    let mut parsed = BTreeMap::new();
    let mut in_dependencies = false;
    for line in block.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if line == "[dependencies]" {
            in_dependencies = true;
            continue;
        }
        if !in_dependencies {
            return Err(format!("profile `{}` TOML must begin with [dependencies]", profile.id));
        }
        let (name, value) = line
            .split_once('=')
            .ok_or_else(|| format!("profile `{}` has invalid dependency line `{line}`", profile.id))?;
        let (version, features, default_features) = parse_inline_dependency(value.trim())
            .ok_or_else(|| format!("profile `{}` has invalid inline dependency `{line}`", profile.id))?;
        let name = name.trim().to_owned();
        if parsed.contains_key(&name) {
            return Err(format!("profile `{}` repeats dependency `{name}`", profile.id));
        }
        let version = normalize_version_requirement(&version)
            .ok_or_else(|| format!("profile `{}` has invalid version requirement `{version}`", profile.id))?;
        parsed.insert(name, (version, features, default_features));
    }
    let manifest = read_package_manifest(root)?;
    let package_version = current_package_version(&manifest)?;
    let mut expected = BTreeMap::new();
    for &(name, features, defaults) in profile.dependencies {
        let version = if name == "qubit-value" {
            None
        } else {
            let requirement = manifest_dependency_requirement(&manifest, name)?;
            Some(normalize_version_requirement(requirement).ok_or_else(|| {
                format!("package Cargo.toml has invalid version requirement `{requirement}` for `{name}`")
            })?)
        };
        expected.insert(name, (version, features, defaults));
    }
    let versions_match = expected.iter().all(|(name, (version, _, _))| {
        let Some((actual, _, _)) = parsed.get(*name) else {
            return false;
        };
        match version {
            Some(version) => actual == version,
            None => VersionReq::parse(actual).is_ok_and(|requirement| requirement.matches(&package_version)),
        }
    });
    let fields_match = parsed.iter().all(|(name, (_, features, defaults))| {
        expected
            .get(name.as_str())
            .is_some_and(|(_, expected_features, expected_defaults)| {
                features.as_slice() == *expected_features && defaults == expected_defaults
            })
    });
    if parsed.len() != expected.len() || !versions_match || !fields_match {
        return Err(format!(
            "profile `{}` dependencies differ from the required package/version/feature set; got {parsed:?}, expected {expected:?} (qubit-value package version: {})",
            profile.id, package_version,
        ));
    }
    Ok(())
}

fn read_package_manifest(root: &Path) -> Result<Table, String> {
    let manifest = fs::read_to_string(root.join("Cargo.toml"))
        .map_err(|error| format!("cannot read package Cargo.toml: {error}"))?;
    manifest
        .parse::<Table>()
        .map_err(|error| format!("cannot parse package Cargo.toml: {error}"))
}

/// Reads the candidate crate version from its package manifest.
fn current_package_version(manifest: &Table) -> Result<Version, String> {
    let value = manifest
        .get("package")
        .and_then(toml::Value::as_table)
        .and_then(|package| package.get("version"))
        .and_then(toml::Value::as_str)
        .ok_or("package Cargo.toml has no literal package version")?;
    Version::parse(value).map_err(|error| format!("invalid package version `{value}`: {error}"))
}

/// Reads a registry requirement from a string or a dependency table.
fn manifest_dependency_requirement<'a>(manifest: &'a Table, name: &str) -> Result<&'a str, String> {
    manifest
        .get("dependencies")
        .and_then(toml::Value::as_table)
        .and_then(|dependencies| dependencies.get(name))
        .and_then(|dependency| {
            dependency
                .as_str()
                .or_else(|| dependency.get("version").and_then(toml::Value::as_str))
        })
        .ok_or_else(|| format!("package Cargo.toml has no version requirement for dependency `{name}`"))
}

/// Parses Cargo-compatible semver requirements, treating omitted caret
/// operators as implicit carets.
fn normalize_version_requirement(value: &str) -> Option<String> {
    let normalized = if value
        .chars()
        .next()
        .is_some_and(|ch| matches!(ch, '^' | '~' | '=' | '>' | '<' | '*'))
    {
        value.to_owned()
    } else {
        format!("^{value}")
    };
    VersionReq::parse(&normalized)
        .ok()
        .map(|requirement| requirement.to_string())
}

/// Parses a TOML inline dependency table, rejecting unknown keys and invalid
/// field types.
#[must_use]
fn parse_inline_dependency(value: &str) -> Option<(String, Vec<String>, bool)> {
    let document = format!("dependency = {value}").parse::<Table>().ok()?;
    if document.len() != 1 {
        return None;
    }
    if let Some(version) = document.get("dependency")?.as_str() {
        return Some((version.to_owned(), Vec::new(), true));
    }
    let table = document.get("dependency")?.as_table()?;
    if table
        .keys()
        .any(|key| !matches!(key.as_str(), "version" | "features" | "default-features"))
    {
        return None;
    }
    let version = normalize_version_requirement(table.get("version")?.as_str()?)?;
    let features = match table.get("features") {
        None => Vec::new(),
        Some(value) => value
            .as_array()?
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()?,
    };
    let defaults = match table.get("default-features") {
        None => true,
        Some(value) => value.as_bool()?,
    };
    Some((version, features, defaults))
}

/// Canonicalizes a Cargo semantic version requirement for profile comparison.
#[must_use]
fn canonicalize_version_requirement(version: &str) -> Option<String> {
    VersionReq::parse(version)
        .ok()
        .map(|requirement| requirement.to_string())
}

/// Checks one isolated consumer, returning compiler diagnostics for
/// negative-case assertions.
fn check_consumer(
    root: &Path,
    temp_root: &Path,
    profile: &str,
    document: &str,
    example: &MarkdownExample,
    declarations: &str,
) -> Result<process::Output, String> {
    let bin = format!("{}_{}", profile.replace('-', "_"), language_suffix(document));
    let fixture = temp_root.join(profile).join(language_suffix(document));
    fs::create_dir_all(fixture.join("src/bin")).map_err(|error| error.to_string())?;
    let dependency_block = local_dependency_block(root, declarations)?;
    let manifest = format!(
        "[package]\nname = \"minimal-{bin}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n{dependency_block}\n\n[workspace]\n"
    );
    fs::write(fixture.join("Cargo.toml"), manifest).map_err(|error| error.to_string())?;
    let source = format!(
        "fn main() -> Result<(), Box<dyn std::error::Error>> {{\n{}\nOk(())\n}}\n",
        example.source
    );
    fs::write(fixture.join("src/bin/main.rs"), source).map_err(|error| error.to_string())?;
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let target = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| fixture.join("target"));
    let output = Command::new(&cargo)
        .args(["check", "--message-format=json", "--manifest-path"])
        .arg(fixture.join("Cargo.toml"))
        .args(["--bin", "main"])
        .env("CARGO_TARGET_DIR", &target)
        .current_dir(root)
        .output()
        .map_err(|error| {
            format!(
                "cannot run cargo for {document} example `{}` profile `{profile}` with manifest {}: {error}",
                example.id,
                fixture.join("Cargo.toml").display(),
            )
        })?;
    Ok(output)
}

/// Checks both language examples together using only the documented dependency
/// profile.
fn check_profile(
    root: &Path,
    temp_root: &Path,
    profile: &str,
    examples: &[(&str, &MarkdownExample)],
    declarations: &str,
) -> Result<(), String> {
    let language = examples
        .first()
        .map(|(document, _)| language_suffix(document))
        .ok_or_else(|| format!("profile `{profile}` has no language examples"))?;
    let fixture = temp_root.join(profile).join(language);
    fs::create_dir_all(fixture.join("src/bin")).map_err(|error| error.to_string())?;
    let manifest = consumer_manifest(root, profile, declarations)?;
    fs::write(fixture.join("Cargo.toml"), manifest).map_err(|error| error.to_string())?;
    for (document, example) in examples {
        let bin = format!("{}_{}", profile.replace('-', "_"), language_suffix(document));
        let source = format!(
            "fn main() -> Result<(), Box<dyn std::error::Error>> {{\n{}\nOk(())\n}}\n",
            example.source
        );
        fs::write(fixture.join("src/bin").join(format!("{bin}.rs")), source).map_err(|error| error.to_string())?;
    }
    check_local_package_sources(root, &fixture.join("Cargo.toml"))?;
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let target = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| fixture.join("target"));
    let output = Command::new(&cargo)
        .args(["check", "--manifest-path"])
        .arg(fixture.join("Cargo.toml"))
        .arg("--bins")
        .env("CARGO_TARGET_DIR", &target)
        .current_dir(root)
        .output()
        .map_err(|error| format!("cannot run cargo for profile `{profile}`: {error}"))?;
    if !output.status.success() {
        let source_examples = examples
            .iter()
            .map(|(document, example)| format!("{document} example `{}`", example.id))
            .collect::<Vec<_>>();
        return Err(format!(
            "profile `{profile}` examples {source_examples:?} failed: cargo check --manifest-path {} --bins\nstderr:\n{}",
            fixture.join("Cargo.toml").display(),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(())
}

/// Builds an isolated consumer manifest with the candidate qubit-value source.
fn consumer_manifest(root: &Path, profile: &str, declarations: &str) -> Result<String, String> {
    let dependency_block = local_dependency_block(root, declarations)?;
    let manifest = format!(
        "[package]\nname = \"minimal-{}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n{}\n\n[workspace]\n",
        profile.replace('-', "_"),
        dependency_block
    );
    Ok(manifest)
}

/// Verifies that the candidate value crate is local and each qubit package has
/// only one resolved source.
fn check_local_package_sources(root: &Path, manifest: &Path) -> Result<(), String> {
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .args(["metadata", "--offline", "--format-version", "1", "--manifest-path"])
        .arg(manifest)
        .current_dir(root)
        .output()
        .map_err(|error| format!("cannot inspect consumer dependency metadata: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "consumer cargo metadata failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let metadata: JsonValue =
        from_slice(&output.stdout).map_err(|error| format!("invalid consumer cargo metadata JSON: {error}"))?;
    let (name, expected_manifest) = ("qubit-value", root.join("Cargo.toml"));
    let package = metadata["packages"]
        .as_array()
        .and_then(|packages| packages.iter().find(|package| package["name"] == name));
    let actual = package
        .and_then(|package| package["manifest_path"].as_str())
        .ok_or_else(|| format!("consumer metadata has no package `{name}`"))?;
    let actual = Path::new(actual)
        .canonicalize()
        .map_err(|error| format!("cannot resolve {actual}: {error}"))?;
    let expected = expected_manifest
        .canonicalize()
        .map_err(|error| format!("cannot resolve {}: {error}", expected_manifest.display()))?;
    if actual != expected {
        return Err(format!(
            "consumer `{name}` resolves from {}, expected {}",
            actual.display(),
            expected.display()
        ));
    }
    let datatype_packages = metadata["packages"]
        .as_array()
        .ok_or("consumer metadata has no package list")?
        .iter()
        .filter(|package| package["name"] == "qubit-datatype")
        .count();
    if datatype_packages != 1 {
        return Err(format!(
            "consumer resolves {datatype_packages} `qubit-datatype` packages; expected exactly one"
        ));
    }
    Ok(())
}

/// Rewrites only the candidate crate path, preserving documented dependency
/// sources, versions, and feature flags for the isolated consumer.
fn local_dependency_block(root: &Path, declarations: &str) -> Result<String, String> {
    let value_path = toml_string(root.to_str().ok_or("local qubit-value path is not UTF-8")?);
    Ok(declarations.replace("qubit-value = {", &format!("qubit-value = {{ path = {value_path},")))
}

/// Confirms isolated consumers cannot use undeclared crates or disabled feature
/// APIs.
fn check_negative_examples(root: &Path, temp_root: &Path) -> Result<(), String> {
    let manifest = read_package_manifest(root)?;
    let package_version = current_package_version(&manifest)?;
    let datatype_requirement = manifest_dependency_requirement(&manifest, "qubit-datatype")?;
    let quick_start = format!(
        "[dependencies]\nqubit-value = {{ version = \"^{}.{}\", default-features = false, features = [\"converter\"] }}\nqubit-datatype = {{ version = \"{datatype_requirement}\", default-features = false }}",
        package_version.major, package_version.minor
    );
    for (id, source, code, expected) in [
        (
            "undeclared-crate",
            "let _: serde_json::Value = serde_json::Value::Null;",
            "E0433",
            "serde_json",
        ),
        (
            "missing-feature",
            "let _ = qubit_value::Value::new(1).to_json_value()?;",
            "E0599",
            "to_json_value",
        ),
    ] {
        let example = MarkdownExample {
            id: id.to_owned(),
            mode: ExampleMode::Run,
            source: source.to_owned(),
        };
        let output = check_consumer(root, temp_root, "quick-start", "README.md", &example, &quick_start)?;
        let expected_source = temp_root.join("quick-start/en/src/bin/main.rs");
        require_negative_diagnostic(&output, &expected_source, code, expected).map_err(|error| {
            format!(
                "negative example `{id}` with manifest {} failed diagnostic validation: {error}",
                temp_root.join("quick-start/en/Cargo.toml").display(),
            )
        })?;
        let _ = fs::remove_dir_all(temp_root.join("quick-start").join("en"));
    }
    Ok(())
}

/// Requires a failed Cargo process to report only the expected primary error
/// for the generated `main` binary source.
fn require_negative_diagnostic(
    output: &process::Output,
    expected_source: &Path,
    expected_code: &str,
    expected_symbol: &str,
) -> Result<(), String> {
    if output.status.success() {
        return Err("cargo check unexpectedly succeeded".to_owned());
    }
    let source_text = fs::read_to_string(expected_source)
        .map_err(|error| format!("cannot read expected source {}: {error}", expected_source.display()))?;
    let expected_target_source = comparable_path(expected_source);
    let mut saw_target = false;
    let mut saw_expected = false;
    let mut errors = Vec::new();
    for (line_number, line) in output.stdout.split(|byte| *byte == b'\n').enumerate() {
        if line.is_empty() {
            continue;
        }
        let record: JsonValue = match from_slice(line) {
            Ok(record) => record,
            Err(_) => continue,
        };
        if record["reason"] != "compiler-message" {
            continue;
        }
        let target = &record["target"];
        let message = &record["message"];
        if message["level"] != "error" {
            continue;
        }
        let is_expected_target = target["name"] == "main"
            && target["kind"]
                .as_array()
                .is_some_and(|kinds| kinds.iter().any(|kind| kind == "bin"))
            && target["src_path"]
                .as_str()
                .is_some_and(|path| comparable_path(Path::new(path)) == expected_target_source);
        if !is_expected_target {
            errors.push(format!(
                "unexpected compiler error from Cargo target {:?} at {:?} with code {:?}",
                target["name"],
                target["src_path"],
                message["code"]["code"].as_str(),
            ));
            continue;
        }
        saw_target = true;
        let primary_spans = message["spans"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|span| span["is_primary"] == true)
            .collect::<Vec<_>>();
        let source_spans = primary_spans
            .iter()
            .filter_map(|span| span["file_name"].as_str().map(|file| (span, file)))
            .filter(|(_, file)| span_path(expected_source, file).as_ref() == Some(&expected_target_source))
            .collect::<Vec<_>>();
        if source_spans.is_empty() {
            errors.push("expected Cargo target error has no primary span in its source".to_owned());
            continue;
        }
        let code = message["code"]["code"].as_str();
        if code != Some(expected_code) {
            errors.push(format!(
                "unexpected error code {code:?} in Cargo JSON line {}",
                line_number + 1
            ));
            continue;
        }
        let symbol_span_matches = source_spans.iter().any(|(span, _)| {
            let Some(start) = span["byte_start"]
                .as_u64()
                .and_then(|value| usize::try_from(value).ok())
            else {
                return false;
            };
            let Some(end) = span["byte_end"].as_u64().and_then(|value| usize::try_from(value).ok()) else {
                return false;
            };
            start <= end && source_text.get(start..end) == Some(expected_symbol)
        });
        if !symbol_span_matches {
            errors.push(format!(
                "error {expected_code} has no primary span over `{expected_symbol}`"
            ));
            continue;
        }
        saw_expected = true;
    }
    if !saw_target {
        return Err(format!(
            "Cargo did not compile target bin `main` at {}\nstatus: {}\nstdout:\n{}\nstderr:\n{}",
            expected_source.display(),
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        ));
    }
    if !errors.is_empty() {
        return Err(format!(
            "target source has unexpected primary errors: {}\nstdout:\n{}\nstderr:\n{}",
            errors.join("; "),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        ));
    }
    if !saw_expected {
        return Err(format!(
            "no primary error {expected_code} over `{expected_symbol}` in {}\nstdout:\n{}\nstderr:\n{}",
            expected_source.display(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        ));
    }
    Ok(())
}

/// Resolves a Cargo span path against the generated package when it is
/// relative.
fn span_path(expected_source: &Path, file_name: &str) -> Option<PathBuf> {
    let path = Path::new(file_name);
    if path.is_absolute() {
        Some(comparable_path(path))
    } else {
        let package_root = expected_source.parent()?.parent()?.parent()?;
        Some(comparable_path(&package_root.join(path)))
    }
}

/// Canonicalizes existing paths while preserving synthetic paths in unit tests.
fn comparable_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Maps a document path to the binary suffix used for its language.
#[must_use]
#[inline]
fn language_suffix(document: &str) -> &'static str {
    if document.ends_with("zh_CN.md") { "zh" } else { "en" }
}

/// Quotes a local path as a TOML basic string, escaping delimiters and control
/// characters.
#[must_use]
fn toml_string(value: &str) -> String {
    format!(
        "\"{}\"",
        value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
            .replace('\t', "\\t")
    )
}

/// Builds a process- and timestamp-qualified fixture path without creating it.
#[must_use]
fn temp_root() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    env::temp_dir().join(format!("qubit-value-minimal-examples-{}-{nanos}", process::id()))
}

#[cfg(test)]
mod tests {
    use std::process::Output;

    fn diagnostic_output(messages: Vec<super::JsonValue>, success: bool, stderr: &str) -> Output {
        let status = super::Command::new(env!("CARGO"))
            .arg(if success { "--version" } else { "--invalid-test-option" })
            .output()
            .unwrap()
            .status;
        Output {
            status,
            stdout: messages
                .into_iter()
                .map(|message| serde_json::to_vec(&message).unwrap())
                .collect::<Vec<_>>()
                .join(&b'\n'),
            stderr: stderr.as_bytes().to_vec(),
        }
    }

    fn compiler_message(
        source: &str,
        code: &str,
        symbol: &str,
        target_name: &str,
        target_kind: &[&str],
        src_path: &str,
    ) -> super::JsonValue {
        let start = source.find(symbol).unwrap();
        serde_json::json!({
            "reason": "compiler-message",
            "target": {
                "name": target_name,
                "kind": target_kind,
                "src_path": src_path,
            },
            "message": {
                "level": "error",
                "code": { "code": code },
                "message": format!("cannot find `{symbol}`"),
                "spans": [{
                    "file_name": src_path,
                    "byte_start": start,
                    "byte_end": start + symbol.len(),
                    "is_primary": true,
                }],
            },
        })
    }

    fn expected_diagnostic(code: &str, symbol: &str) -> (String, String, super::JsonValue) {
        let source = "fn main() { serde_json; to_json_value; }";
        let path = super::temp_root().join("src/bin/main.rs");
        super::fs::create_dir_all(path.parent().unwrap()).unwrap();
        super::fs::write(&path, source).unwrap();
        let path = path.to_string_lossy().into_owned();
        (
            source.to_owned(),
            path.clone(),
            compiler_message(source, code, symbol, "main", &["bin"], &path),
        )
    }

    #[test]
    fn test_negative_diagnostic_accepts_expected_e0433_and_e0599() {
        for (code, symbol) in [("E0433", "serde_json"), ("E0599", "to_json_value")] {
            let (source, path, message) = expected_diagnostic(code, symbol);
            let result = super::require_negative_diagnostic(
                &diagnostic_output(vec![message], false, ""),
                super::Path::new(&path),
                code,
                symbol,
            );
            assert!(result.is_ok(), "{code}/{symbol}: {result:?}; source={source}");
            let fixture_root = super::Path::new(&path)
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .parent()
                .unwrap();
            super::fs::remove_dir_all(fixture_root).unwrap();
        }
    }

    #[test]
    fn test_negative_diagnostic_rejects_wrong_or_unrelated_diagnostics() {
        let (source, path, expected) = expected_diagnostic("E0433", "serde_json");
        let wrong_code = compiler_message(&source, "E0599", "serde_json", "main", &["bin"], &path);
        let wrong_target = compiler_message(&source, "E0433", "serde_json", "other", &["bin"], &path);
        let wrong_kind = compiler_message(&source, "E0433", "serde_json", "main", &["test"], &path);
        let wrong_source = compiler_message(
            &source,
            "E0433",
            "serde_json",
            "main",
            &["bin"],
            "/fixture/src/bin/other.rs",
        );
        let wrong_span = serde_json::json!({
            "reason": "compiler-message",
            "target": { "name": "main", "kind": ["bin"], "src_path": path },
            "message": {
                "level": "error", "code": { "code": "E0433" },
                "message": "missing name at a different byte range",
                "spans": [{ "file_name": path, "byte_start": 0, "byte_end": 1, "is_primary": true }]
            }
        });
        let wrong_span_file = serde_json::json!({
            "reason": "compiler-message",
            "target": { "name": "main", "kind": ["bin"], "src_path": path },
            "message": {
                "level": "error", "code": { "code": "E0433" },
                "message": "primary span points at another file",
                "spans": [{ "file_name": "/fixture/src/lib.rs", "byte_start": 12, "byte_end": 22, "is_primary": true }]
            }
        });
        let symbol_start = source.find("serde_json").unwrap();
        let wrong_level = serde_json::json!({
            "reason": "compiler-message",
            "target": { "name": "main", "kind": ["bin"], "src_path": path },
            "message": {
                "level": "warning", "code": { "code": "E0433" },
                "message": "warning only",
                "spans": [{ "file_name": path, "byte_start": symbol_start, "byte_end": symbol_start + 10, "is_primary": true }]
            }
        });
        let unrelated = compiler_message(&source, "E0308", "to_json_value", "main", &["bin"], &path);
        let dependency_error = compiler_message(
            "fn dependency_error() {}",
            "E0123",
            "dependency_error",
            "upstream-lib",
            &["lib"],
            "/dependency/src/lib.rs",
        );

        let cases = [
            ("wrong code", vec![wrong_code], ""),
            ("non-target binary", vec![wrong_target], ""),
            ("non-bin target", vec![wrong_kind], ""),
            ("same target name, different source", vec![wrong_source], ""),
            ("wrong primary span", vec![wrong_span], ""),
            ("wrong primary span file", vec![wrong_span_file], ""),
            ("wrong level", vec![wrong_level], ""),
            (
                "help text only",
                vec![serde_json::json!({
                    "reason": "compiler-message",
                    "target": { "name": "main", "kind": ["bin"], "src_path": path },
                    "message": {
                        "level": "error", "code": { "code": "E0433" },
                        "message": "unrelated",
                        "rendered": "error: unrelated\nhelp: serde_json is available",
                        "spans": []
                    }
                })],
                "",
            ),
            ("stderr only", vec![], "error E0433: serde_json"),
            (
                "target not compiled",
                vec![serde_json::json!({ "reason": "build-finished", "success": false })],
                "",
            ),
            ("unexpected success", vec![expected.clone()], ""),
            (
                "expected plus dependency target error",
                vec![expected.clone(), dependency_error],
                "",
            ),
            ("expected plus unrelated source error", vec![expected, unrelated], ""),
        ];
        for (name, messages, stderr) in cases {
            let success = name == "unexpected success";
            let result = super::require_negative_diagnostic(
                &diagnostic_output(messages, success, stderr),
                super::Path::new(&path),
                "E0433",
                "serde_json",
            );
            assert!(result.is_err(), "{name} must be rejected: {result:?}");
        }
        let fixture_root = super::Path::new(&path)
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        super::fs::remove_dir_all(fixture_root).unwrap();
    }

    #[test]
    fn test_consumer_manifest_registry_dependencies() {
        let root = super::Path::new(env!("CARGO_MANIFEST_DIR"));
        let manifest = super::read_package_manifest(root).unwrap();
        let version = super::current_package_version(&manifest).unwrap();
        let requirement = format!("^{}.{}", version.major, version.minor);
        let redact_requirement = super::manifest_dependency_requirement(&manifest, "qubit-redact").unwrap();
        let declarations = format!(
            "[dependencies]\nqubit-value = {{ version = \"{requirement}\", default-features = false, features = [\"redact\"] }}\nqubit-redact = {{ version = \"{redact_requirement}\", default-features = false }}"
        );
        let manifest = super::consumer_manifest(root, "redacted-output", &declarations).unwrap();
        let parsed = manifest.parse::<super::Table>().unwrap();
        assert!(
            !parsed.contains_key("patch"),
            "manifest must not patch crates.io: {manifest}"
        );
        let dependencies = parsed["dependencies"].as_table().unwrap();
        let value = dependencies["qubit-value"].as_table().unwrap();
        assert_eq!(value["path"].as_str(), Some(root.to_str().unwrap()));
        let redact = dependencies["qubit-redact"].as_table().unwrap();
        assert_eq!(redact["version"].as_str(), Some(redact_requirement));
        assert_eq!(redact["default-features"].as_bool(), Some(false));
        assert!(!redact.contains_key("features"));
        assert!(!redact.contains_key("path"));
        assert!(!redact.contains_key("git"));
    }

    #[test]
    fn test_consumer_manifest_candidate_path() {
        let root = super::Path::new(env!("CARGO_MANIFEST_DIR"));
        let manifest = super::read_package_manifest(root).unwrap();
        let version = super::current_package_version(&manifest).unwrap();
        let requirement = format!("^{}.{}", version.major, version.minor);
        let datatype_requirement = super::manifest_dependency_requirement(&manifest, "qubit-datatype").unwrap();
        let declarations = format!(
            "[dependencies]\nqubit-value = {{ version = \"{requirement}\", default-features = false, features = [\"converter\"] }}\nqubit-datatype = {{ version = \"{datatype_requirement}\", default-features = false }}"
        );
        let manifest = super::consumer_manifest(root, "quick-start", &declarations).unwrap();
        let parsed = manifest.parse::<super::Table>().unwrap();
        let dependencies = parsed["dependencies"].as_table().unwrap();
        let value = dependencies["qubit-value"].as_table().unwrap();
        assert_eq!(value["path"].as_str(), Some(root.to_str().unwrap()));
        assert_eq!(value["version"].as_str(), Some(requirement.as_str()));
        assert_eq!(value["default-features"].as_bool(), Some(false));
        assert_eq!(value["features"].as_array().unwrap()[0].as_str(), Some("converter"));
        let datatype = dependencies["qubit-datatype"].as_table().unwrap();
        assert_eq!(datatype["version"].as_str(), Some(datatype_requirement));
        assert!(!datatype.contains_key("path"));
        assert!(!parsed.contains_key("patch"));
    }

    #[test]
    fn test_inline_dependency_table_cases() {
        let cases = [
            (
                "empty feature array",
                r#"{ version = "0.13", features = [] }"#,
                Some(("^0.13".to_owned(), vec![], true)),
            ),
            (
                "single feature",
                r#"{ version = "0.13", features = ["converter"] }"#,
                Some(("^0.13".to_owned(), vec!["converter".to_owned()], true)),
            ),
            (
                "reordered fields",
                r#"{ features = ["converter", "json"], default-features = false, version = "0.13" }"#,
                Some((
                    "^0.13".to_owned(),
                    vec!["converter".to_owned(), "json".to_owned()],
                    false,
                )),
            ),
            (
                "default feature and default-features values",
                r#"{ version = "0.13" }"#,
                Some(("^0.13".to_owned(), vec![], true)),
            ),
            (
                "comma in feature string",
                r#"{ version = "0.13", features = ["json,wire"] }"#,
                Some(("^0.13".to_owned(), vec!["json,wire".to_owned()], true)),
            ),
            ("missing version", r#"{ features = [] }"#, None),
            ("invalid version requirement", r#"{ version = "not-a-version" }"#, None),
            ("non-string version", r#"{ version = 13 }"#, None),
            (
                "non-boolean default-features",
                r#"{ version = "0.13", default-features = "false" }"#,
                None,
            ),
            ("non-array features", r#"{ version = "0.13", features = "json" }"#, None),
            (
                "non-string feature",
                r#"{ version = "0.13", features = ["json", 1] }"#,
                None,
            ),
            ("unknown key", r#"{ version = "0.13", optional = true }"#, None),
            (
                "unterminated array",
                r#"{ version = "0.13", features = ["json" }"#,
                None,
            ),
        ];

        for (name, input, expected) in cases {
            assert_eq!(super::parse_inline_dependency(input), expected, "{name}");
        }
    }

    #[test]
    fn test_inline_dependency_multiple_features() {
        let actual = super::parse_inline_dependency(
            r#"{ version = "0.13", default-features = false, features = ["converter", "json"] }"#,
        );
        assert_eq!(
            actual,
            Some((
                "^0.13".to_owned(),
                vec!["converter".to_owned(), "json".to_owned()],
                false,
            ))
        );
    }

    #[test]
    fn test_validate_declarations_multiple_features() {
        let root = super::Path::new(env!("CARGO_MANIFEST_DIR"));
        let manifest = super::read_package_manifest(root).unwrap();
        let requirement = super::manifest_dependency_requirement(&manifest, "qubit-datatype").unwrap();
        let profile = super::Profile {
            id: "multi-feature",
            examples: [("README.md", "example"), ("README.zh_CN.md", "example")],
            dependencies: &[("qubit-datatype", &["converter", "json"], false)],
        };
        let declarations = |version, features| {
            format!(
                "[dependencies]\nqubit-datatype = {{ version = \"{version}\", default-features = false, features = [{features}] }}"
            )
        };
        let features = r#""converter", "json""#;
        let valid = declarations(requirement, features);
        assert!(super::validate_declarations(root, &profile, &valid).is_ok());

        let missing_feature = declarations(requirement, r#""converter""#);
        let error = super::validate_declarations(root, &profile, &missing_feature).unwrap_err();
        assert!(error.contains("dependencies differ"), "{error}");

        let wrong_version = declarations("=0.0.0", features);
        let error = super::validate_declarations(root, &profile, &wrong_version).unwrap_err();
        assert!(error.contains("dependencies differ"), "{error}");
    }

    #[test]
    fn test_complete_install_profile_executes_time_example() {
        let profile = super::PROFILES
            .iter()
            .find(|profile| profile.id == "complete-install")
            .expect("complete-install consumer profile");
        assert_eq!(profile.examples[0].1, "time-type");
        assert_eq!(profile.examples[1].1, "time-type");
        assert!(profile.dependencies.contains(&("time", &["parsing"], true)));
    }

    #[test]
    fn test_version_requirements_compare_semantically() {
        let implicit = "[dependencies]\nexample-package = { version = \"1.2\", default-features = false }";
        let explicit = "[dependencies]\nexample-package = { version = \"^1.2\", default-features = false }";
        let exact = "[dependencies]\nexample-package = { version = \"=1.2.0\", default-features = false }";
        assert!(super::matching_blocks("versions", &[implicit.into(), explicit.into()]).is_ok());
        assert!(super::matching_blocks("versions", &[implicit.into(), exact.into()]).is_err());
        assert!(super::normalize_version_requirement("not-a-version").is_none());

        let root = super::Path::new(env!("CARGO_MANIFEST_DIR"));
        let profile = &super::PROFILES[0];
        let declarations = super::profile_declarations(root, profile).unwrap();
        let dependency = declarations
            .lines()
            .find(|line| line.starts_with("qubit-value ="))
            .unwrap();
        let duplicate = format!("{declarations}\n{dependency}");
        let error = super::validate_declarations(root, profile, &duplicate).unwrap_err();
        assert!(error.contains("repeats"), "{error}");
    }

    #[test]
    fn test_complete_install_dependencies_match_bilingually() {
        let profile = super::PROFILES
            .iter()
            .find(|profile| profile.id == "complete-install")
            .unwrap();
        let result = super::profile_declarations(super::Path::new(env!("CARGO_MANIFEST_DIR")), profile);
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn test_minimal_example_profiles_reject_missing_and_different_blocks() {
        assert!(super::marked_toml_block("no marker", "quick-start").is_none());
        assert!(super::matching_blocks("quick-start", &["a".into(), "b".into()]).is_err());
        let profile = super::PROFILES
            .iter()
            .find(|profile| profile.id == "quick-start")
            .unwrap();
        let result = super::profile_declarations(super::Path::new(env!("CARGO_MANIFEST_DIR")), profile);
        assert!(result.is_ok(), "{result:?}");
    }
}
