// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Output;

use serde_json::Value;
use serde_json::from_slice;
use serde_json::from_str;

use super::super::ExampleMode;
use super::super::MarkdownExample;

const REQUIRED_EXTERN_NAMES: &[&str] = &[
    "bigdecimal",
    "time",
    "qubit_budget",
    "qubit_datatype",
    "qubit_json",
    "qubit_redact",
    "qubit_value",
    "serde",
    "serde_json",
    "url",
    "num_bigint",
];

/// Builds the shared artifact set, checks runner failure handling, and executes
/// every example.
pub(crate) fn run_markdown_examples(
    root: &Path,
    documents: &[(&str, BTreeMap<String, MarkdownExample>)],
) -> Result<(), String> {
    let total: usize = documents.iter().map(|(_, examples)| examples.len()).sum();
    if total == 0 {
        return Err("Markdown example execution received zero examples".to_owned());
    }
    let runner = Runner::build(root)?;
    check_runner_behavior(root, &runner)?;
    let mut executed = 0;
    for (document_index, (document, examples)) in documents.iter().enumerate() {
        for example in examples.values() {
            runner.run_one(root, document, example, document_index)?;
            executed += 1;
        }
    }
    if executed != total {
        return Err(format!(
            "Markdown example execution count mismatch: expected {total}, executed {executed}"
        ));
    }
    runner.finish()
}

/// Checks compile/run semantics and diagnostic context using synthetic success
/// and failure cases.
fn check_runner_behavior(root: &Path, runner: &Runner) -> Result<(), String> {
    let examples = [
        (
            "ok",
            ExampleMode::Run,
            "let value: i32 = \"42\".parse()?; assert_eq!(value, 42);",
        ),
        (
            "type-error",
            ExampleMode::Compile,
            "let value: i32 = \"not an integer\";",
        ),
        (
            "panic-run",
            ExampleMode::Run,
            "panic!(\"run mode must observe this\");",
        ),
        (
            "panic-compile",
            ExampleMode::Compile,
            "panic!(\"compile mode must not run this\");",
        ),
    ];
    for (id, mode, source) in examples {
        let example = MarkdownExample {
            id: id.to_owned(),
            mode,
            source: source.to_owned(),
        };
        let result = runner.run_one(root, "synthetic.md", &example, 0);
        match id {
            "ok" | "panic-compile" => result?,
            "type-error" | "panic-run" => {
                let error = result.expect_err("synthetic failure should be reported");
                for context in ["synthetic.md", id, source] {
                    if !error.contains(context) {
                        return Err(format!("synthetic diagnostic omitted {context:?}: {error}"));
                    }
                }
                if !error.contains(" failed\n") || !error.contains("stderr:\n") {
                    return Err(format!(
                        "synthetic example did not reach rustdoc failure: {error}"
                    ));
                }
                runner.discard_expected_failure(&error)?;
            }
            _ => unreachable!(),
        }
    }
    Ok(())
}

/// Runs Markdown doctests against the root crate and its selected direct
/// dependency artifacts.
pub(crate) struct Runner {
    rustdoc: OsString,
    externs: Vec<(String, PathBuf)>,
    dependency_paths: BTreeSet<PathBuf>,
    build_temp: Option<TempDir>,
}

impl Runner {
    /// Explicitly removes the build directory when this runner owns it.
    fn finish(self) -> Result<(), String> {
        if let Some(build_temp) = self.build_temp {
            build_temp.close()?;
        }
        Ok(())
    }

    /// Resolves Cargo metadata and builds the library artifacts passed
    /// to rustdoc.
    pub(crate) fn build(root: &Path) -> Result<Self, String> {
        let manifest = root.join("Cargo.toml");
        let cargo = cargo_command();
        let metadata = Command::new(&cargo)
            .args([
                "metadata",
                "--manifest-path",
                manifest.to_str().ok_or("manifest path is not UTF-8")?,
                "--all-features",
                "--locked",
                "--format-version",
                "1",
            ])
            .current_dir(root)
            .output()
            .map_err(|error| format!("failed to run cargo metadata: {error}"))?;
        if !metadata.status.success() {
            return Err(process_error("cargo metadata", &metadata));
        }
        let metadata_json: Value = from_slice(&metadata.stdout)
            .map_err(|error| format!("could not parse cargo metadata JSON: {error}"))?;
        let root_package_id = metadata_json["resolve"]["root"]
            .as_str()
            .ok_or("cargo metadata did not identify the root package")?;
        let packages = metadata_json["packages"]
            .as_array()
            .ok_or("cargo metadata did not return packages")?;
        let root_package = packages
            .iter()
            .find(|package| package["id"].as_str() == Some(root_package_id))
            .ok_or("root package missing from cargo metadata")?;
        let root_target = root_package["targets"]
            .as_array()
            .and_then(|targets| {
                targets.iter().find(|target| {
                    target["kind"]
                        .as_array()
                        .is_some_and(|kinds| kinds.iter().any(|kind| kind == "lib"))
                })
            })
            .ok_or("root library target missing from cargo metadata")?;
        let root_target_name = root_target["name"]
            .as_str()
            .ok_or("root library target has no name")?
            .to_owned();
        let direct_dependencies: BTreeSet<String> = metadata_json["resolve"]["nodes"]
            .as_array()
            .and_then(|nodes| nodes.iter().find(|node| node["id"] == root_package_id))
            .and_then(|node| node["deps"].as_array())
            .ok_or("root dependency graph missing from cargo metadata")?
            .iter()
            .filter_map(|dependency| dependency["pkg"].as_str().map(str::to_owned))
            .collect();
        let mut package_targets = BTreeMap::new();
        for package in packages {
            let Some(package_id) = package["id"].as_str() else {
                continue;
            };
            if package_id != root_package_id && !direct_dependencies.contains(package_id) {
                continue;
            }
            if let Some(targets) = package["targets"].as_array() {
                for target in targets {
                    if let (Some(target_name), Some(target_kind)) =
                        (target["name"].as_str(), target["kind"].as_array())
                        && target_kind.iter().any(|kind| kind == "lib")
                    {
                        package_targets.insert(
                            (package_id.to_owned(), target_name.to_owned()),
                            target_name.to_owned(),
                        );
                    }
                }
            }
        }

        // The enclosing `cargo test` may run crate doctests alongside this
        // integration test. Keep this nested build out of Cargo's shared
        // target directory so it cannot replace artifacts that those doctests
        // are compiling against.
        let external_target = std::env::var_os("CARGO_TARGET_DIR");
        let build_temp = if external_target.is_none() {
            Some(TempDir::create()?)
        } else {
            None
        };
        let build_target = external_target.unwrap_or_else(|| {
            build_temp
                .as_ref()
                .unwrap()
                .path
                .join("target")
                .into_os_string()
        });
        let build = Command::new(&cargo)
            .args([
                "build",
                "--manifest-path",
                manifest.to_str().ok_or("manifest path is not UTF-8")?,
                "--lib",
                "--all-features",
                "--locked",
                "--offline",
                "--message-format=json",
                "--profile",
                "markdown-examples",
            ])
            .env("CARGO_TARGET_DIR", &build_target)
            .current_dir(root)
            .output()
            .map_err(|error| format!("failed to run cargo build: {error}"))?;
        if !build.status.success() {
            return Err(process_error("cargo build --lib --all-features", &build));
        }
        let mut artifacts: BTreeMap<(String, String), Vec<PathBuf>> = BTreeMap::new();
        let mut dependency_paths = BTreeSet::new();
        for line in String::from_utf8_lossy(&build.stdout).lines() {
            let Ok(message) = from_str::<Value>(line) else {
                continue;
            };
            if message["reason"] != "compiler-artifact" {
                continue;
            }
            let Some(filenames) = message["filenames"].as_array() else {
                continue;
            };
            // Cargo can place each crate in its own directory. Rustdoc needs
            // the search paths for transitive artifacts as well as direct ones.
            let is_proc_macro = message["target"]["kind"]
                .as_array()
                .is_some_and(|kinds| kinds.iter().any(|kind| kind == "proc-macro"));
            for filename in filenames.iter().filter_map(Value::as_str) {
                if (filename.ends_with(".rlib") || is_proc_macro)
                    && let Some(directory) = Path::new(filename).parent()
                {
                    dependency_paths.insert(directory.to_path_buf());
                }
            }
            let (Some(package_id), Some(target_name)) = (
                message["package_id"].as_str(),
                message["target"]["name"].as_str(),
            ) else {
                continue;
            };
            if !package_targets.contains_key(&(package_id.to_owned(), target_name.to_owned())) {
                continue;
            }
            let rlibs: Vec<PathBuf> = filenames
                .iter()
                .filter_map(Value::as_str)
                .filter(|filename| filename.ends_with(".rlib"))
                .map(PathBuf::from)
                .collect();
            if !rlibs.is_empty() {
                artifacts.insert((package_id.to_owned(), target_name.to_owned()), rlibs);
            }
        }

        let mut externs = Vec::new();
        let mut needed = BTreeSet::new();
        needed.insert((root_package_id.to_owned(), root_target_name.clone()));
        for package in packages {
            let Some(package_id) = package["id"].as_str() else {
                continue;
            };
            if !direct_dependencies.contains(package_id) {
                continue;
            }
            if let Some(targets) = package["targets"].as_array() {
                for target in targets {
                    let (Some(name), Some(kinds)) =
                        (target["name"].as_str(), target["kind"].as_array())
                    else {
                        continue;
                    };
                    if kinds.iter().any(|kind| kind == "lib") {
                        needed.insert((package_id.to_owned(), name.to_owned()));
                    }
                }
            }
        }
        for key in needed {
            let target_name = &key.1;
            let extern_name = target_name.clone();
            if key.0 != root_package_id && !REQUIRED_EXTERN_NAMES.contains(&extern_name.as_str()) {
                continue;
            }
            let files = artifacts.get(&key).ok_or_else(|| {
                format!("Cargo build JSON has no .rlib artifact for {target_name}")
            })?;
            if files.len() != 1 {
                return Err(format!(
                    "expected exactly one .rlib for {target_name}, found {}",
                    files.len()
                ));
            }
            let path = files[0].canonicalize().map_err(|error| {
                format!("could not resolve artifact {}: {error}", files[0].display())
            })?;
            dependency_paths.insert(
                path.parent()
                    .ok_or_else(|| format!("artifact has no parent: {}", path.display()))?
                    .to_path_buf(),
            );
            externs.push((extern_name, path));
        }
        externs.sort_by(|left, right| left.0.cmp(&right.0));
        let rustdoc: OsString = std::env::var_os("RUSTDOC").unwrap_or_else(|| "rustdoc".into());
        Ok(Self {
            rustdoc,
            externs,
            dependency_paths,
            build_temp,
        })
    }

    /// Executes one doctest, retaining its temporary output when execution or
    /// summary checks fail.
    pub(crate) fn run_one(
        &self,
        root: &Path,
        document: &str,
        example: &MarkdownExample,
        document_index: usize,
    ) -> Result<(), String> {
        let mut temp = TempDir::create()?;
        let markdown = temp
            .path
            .join(format!("{document_index}-{}.md", example.id));
        let output_dir = temp.path.join("doctests");
        fs::create_dir(&output_dir).map_err(|error| {
            format!(
                "{}: could not create doctest output directory: {error}",
                markdown.display()
            )
        })?;
        let fence = match example.mode {
            ExampleMode::Run => "rust",
            ExampleMode::Compile => "rust,no_run",
        };
        let content = format!(
            "```{fence}\nfn main() -> Result<(), Box<dyn std::error::Error>> {{\n{}\n    Ok(())\n}}\n```\n",
            indent_source(&example.source),
        );
        fs::write(&markdown, content).map_err(|error| {
            format!(
                "{}: could not write temporary Markdown: {error}",
                markdown.display()
            )
        })?;
        let mut command = Command::new(&self.rustdoc);
        command
            .arg("--test")
            .arg("--edition=2024")
            .arg(&markdown)
            .arg("--out-dir")
            .arg(&output_dir)
            .arg("--test-run-directory")
            .arg(root)
            .env("TMPDIR", &output_dir)
            .current_dir(root);
        for (name, path) in &self.externs {
            command
                .arg("--extern")
                .arg(format!("{name}={}", path.display()));
        }
        for path in &self.dependency_paths {
            command
                .arg("-L")
                .arg(format!("dependency={}", path.display()));
        }
        let output = command.output().map_err(|error| {
            temp.preserve_on_drop = true;
            format!(
                "{}: example `{}` ({}) could not start rustdoc: {error}; source:\n{}\ntemporary output: {}",
                document,
                example.id,
                example.mode.as_str(),
                example.source,
                temp.path.display(),
            )
        })?;
        if !output.status.success() {
            temp.preserve_on_drop = true;
            return Err(format!(
                "{}: example `{}` ({}) failed\nsource:\n{}\nstdout:\n{}\nstderr:\n{}\ntemporary output: {}",
                document,
                example.id,
                example.mode.as_str(),
                example.source,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
                temp.path.display(),
            ));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        let expected_summary = match example.mode {
            ExampleMode::Run => "1 passed",
            ExampleMode::Compile => "1 passed",
        };
        if !stdout.contains(expected_summary) {
            temp.preserve_on_drop = true;
            return Err(format!(
                "{}: example `{}` ({}) did not report exactly one expected doctest; stdout:\n{}\nstderr:\n{}\nsource:\n{}\ntemporary output: {}",
                document,
                example.id,
                example.mode.as_str(),
                stdout,
                String::from_utf8_lossy(&output.stderr),
                example.source,
                temp.path.display(),
            ));
        }
        temp.close()
    }

    /// Removes a synthetic failure directory only after validating its parent
    /// and process prefix.
    fn discard_expected_failure(&self, error: &str) -> Result<(), String> {
        let Some((_, directory)) = error.rsplit_once("\ntemporary output: ") else {
            return Err(format!(
                "expected failure has no temporary output path: {error}"
            ));
        };
        let directory = Path::new(directory);
        let expected_parent = std::env::temp_dir();
        let expected_prefix = format!("qubit-value-markdown-{}-", std::process::id());
        if directory.parent() != Some(expected_parent.as_path())
            || !directory
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&expected_prefix))
        {
            return Err(format!(
                "refusing to remove unexpected synthetic failure directory {}",
                directory.display()
            ));
        }
        fs::remove_dir_all(directory).map_err(|error| {
            format!(
                "could not remove expected synthetic failure directory {}: {error}",
                directory.display()
            )
        })
    }
}

/// Indents each source line for the generated fallible doctest entry point.
#[must_use]
fn indent_source(source: &str) -> String {
    source
        .lines()
        .map(|line| format!("    {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Includes the exit status and both output streams in a failed process
/// diagnostic.
#[must_use]
fn process_error(name: &str, output: &Output) -> String {
    format!(
        "{name} exited with {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// Honors the Cargo executable override used by the invoking test environment.
#[must_use]
fn cargo_command() -> OsString {
    std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into())
}

/// Owns a process-specific scratch directory, retaining it only for
/// failed-example diagnosis.
struct TempDir {
    path: PathBuf,
    preserve_on_drop: bool,
}

impl TempDir {
    /// Claims a fresh directory atomically, retrying names that already exist.
    fn create() -> Result<Self, String> {
        let parent = std::env::temp_dir();
        for attempt in 0..100_u32 {
            let path = parent.join(format!(
                "qubit-value-markdown-{}-{attempt}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => {
                    return Ok(Self {
                        path,
                        preserve_on_drop: false,
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(format!(
                        "could not create temporary Markdown runner directory {}: {error}",
                        path.display()
                    ));
                }
            }
        }
        Err(format!(
            "could not allocate a unique temporary Markdown runner directory under {}",
            parent.display()
        ))
    }

    /// Removes this directory once and prevents Drop from retrying on error.
    fn close(mut self) -> Result<(), String> {
        self.preserve_on_drop = true;
        fs::remove_dir_all(&self.path).map_err(|error| {
            format!(
                "could not remove temporary Markdown runner directory {}: {error}",
                self.path.display()
            )
        })
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        if !self.preserve_on_drop {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runner(build_temp: Option<TempDir>) -> Runner {
        Runner {
            rustdoc: OsString::from("rustdoc"),
            externs: Vec::new(),
            dependency_paths: BTreeSet::new(),
            build_temp,
        }
    }

    #[test]
    fn test_markdown_temp_cleanup_close_removes_directory() {
        let temp = TempDir::create().unwrap();
        let path = temp.path.clone();

        temp.close().unwrap();

        assert!(!path.exists(), "temporary directory should be removed");
    }

    #[test]
    fn test_markdown_temp_cleanup_close_reports_path_and_does_not_retry() {
        let temp = TempDir::create().unwrap();
        let path = temp.path.clone();
        fs::remove_dir(&path).unwrap();
        fs::write(&path, "replacement file").unwrap();

        let error = temp.close().unwrap_err();

        assert!(
            error.contains(&path.display().to_string()),
            "error omitted path: {error}"
        );
        assert!(path.is_file(), "Drop retried failed explicit cleanup");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn test_markdown_temp_cleanup_finish_removes_owned_build_directory() {
        let temp = TempDir::create().unwrap();
        let path = temp.path.clone();

        runner(Some(temp)).finish().unwrap();

        assert!(!path.exists(), "runner build directory should be removed");
    }

    #[test]
    fn test_markdown_temp_cleanup_finish_without_owned_directory_succeeds() {
        runner(None).finish().unwrap();
    }

    #[test]
    fn test_markdown_temp_cleanup_preserves_expected_failure_until_discarded() {
        let mut temp = TempDir::create().unwrap();
        let path = temp.path.clone();
        temp.preserve_on_drop = true;
        drop(temp);

        assert!(
            path.is_dir(),
            "expected failure directory was removed on drop"
        );
        let error = format!("synthetic failure\ntemporary output: {}", path.display());
        runner(None).discard_expected_failure(&error).unwrap();

        assert!(
            !path.exists(),
            "discard_expected_failure did not remove directory"
        );
    }
}
