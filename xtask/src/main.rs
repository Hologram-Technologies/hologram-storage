//! Repository gates exposed through `cargo xtask`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use repo_model::{Model, codegen};

type Fail = Box<dyn std::error::Error>;

fn main() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_else(|| "help".into());
    let root = repo_model::repo_root();
    let write = std::env::args().any(|arg| arg == "--write");
    let result = match task.as_str() {
        "check-model" => check_model(&root, write),
        "audit-deferral" => audit_deferral(&root),
        "audit-limits" => audit_limits(&root),
        "validate" => validate(&root),
        _ => {
            eprintln!(
                "cargo xtask <task>\n\n\
                 check-model       regenerate and verify CONFORMANCE.md\n\
                 audit-deferral    reject unfinished markers in shipped code\n\
                 audit-limits      verify the model contains every registered claim\n\
                 validate          run the repository model gates\n\n\
                 --write           check-model only: rewrite CONFORMANCE.md"
            );
            return ExitCode::from(2);
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("gate failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn check_model(root: &Path, write: bool) -> Result<(), Fail> {
    let model = Model::load(&root.join("model"))?;
    model.check()?;
    let rendered = codegen::render_conformance(&model);
    let path = root.join(codegen::CONFORMANCE_PATH);

    if write {
        std::fs::write(&path, rendered)?;
        println!("wrote {}", path.display());
        return Ok(());
    }

    let committed = std::fs::read_to_string(&path).map_err(|error| {
        format!(
            "{}: {error}; run `cargo xtask check-model --write`",
            path.display()
        )
    })?;
    if committed != rendered {
        return Err(format!(
            "{} is stale; run `cargo xtask check-model --write`",
            path.display()
        )
        .into());
    }
    println!(
        "check-model: {} registered IDs are current",
        model.ids.id.len()
    );
    Ok(())
}

fn validate(root: &Path) -> Result<(), Fail> {
    check_model(root, false)?;
    audit_deferral(root)?;
    audit_limits(root)?;
    println!("validate: all repository gates passed");
    Ok(())
}

fn audit_limits(root: &Path) -> Result<(), Fail> {
    let model = Model::load(&root.join("model"))?;
    model.check()?;
    let registered = model.ids.id.len();
    let claims = model.ledger.claim.len();
    if registered != claims {
        return Err(format!(
            "R1: {registered} IDs but {claims} ledger claims; every capability needs both"
        )
        .into());
    }
    println!("audit-limits: all {registered} registered claims have model rows");
    Ok(())
}

fn audit_deferral(root: &Path) -> Result<(), Fail> {
    let mut files = Vec::new();
    for directory in ["src", "crates", "xtask"] {
        let path = root.join(directory);
        if path.exists() {
            collect(&path, &mut files)?;
        }
    }
    for entry in std::fs::read_dir(root)? {
        let path = entry?.path();
        if path.extension().is_some_and(|extension| extension == "md") {
            files.push(path);
        }
    }

    let markers = [
        concat!("TO", "DO"),
        concat!("FIX", "ME"),
        concat!("XX", "X"),
        concat!("unimplemented", "!"),
        concat!("for ", "now"),
        concat!("later ", "version"),
    ];
    let mut violations = Vec::new();
    for path in files {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        for (line, content) in text.lines().enumerate() {
            for marker in markers {
                if content.contains(marker) && !content.contains("concat!") {
                    let relative = path.strip_prefix(root).unwrap_or(&path).display();
                    violations.push(format!("{relative}:{}: {}", line + 1, content.trim()));
                }
            }
        }
    }
    if !violations.is_empty() {
        return Err(format!(
            "R4: deferred work markers are not allowed:\n{}",
            violations.join("\n")
        )
        .into());
    }
    println!("audit-deferral: no deferred-work markers found");
    Ok(())
}

fn collect(directory: &Path, files: &mut Vec<PathBuf>) -> Result<(), std::io::Error> {
    for entry in std::fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name == "target") {
                continue;
            }
            collect(&path, files)?;
        } else if path
            .extension()
            .is_some_and(|extension| matches!(extension.to_str(), Some("rs" | "toml" | "md")))
        {
            files.push(path);
        }
    }
    Ok(())
}
