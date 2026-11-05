//! Multi-platform CI/CD pipeline generator (`cargo linda generate ci`) with
//! first-class Windows 10/11 MSVC (`x86_64-pc-windows-msvc`) and Linux jobs for
//! GitHub Actions (`.github/workflows/ci.yml`), Azure DevOps (`azure-pipelines.yml`),
//! and GitLab CI (`.gitlab-ci.yml`).

use super::error::input_error;
use super::infra_gen::detect_package_name;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CiProvider {
    GitHub,
    AzureDevOps,
    GitLab,
    All,
}

impl CiProvider {
    fn parse(raw: &str) -> Result<Self, Box<dyn Error>> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "github" | "gh" | "github-actions" => Ok(Self::GitHub),
            "azure" | "azure-devops" | "ado" => Ok(Self::AzureDevOps),
            "gitlab" | "gitlab-ci" => Ok(Self::GitLab),
            "all" => Ok(Self::All),
            other => Err(input_error(format!(
                "unknown CI provider `{other}` (expected `github`, `azure-devops`, `gitlab`, or `all`)"
            ))),
        }
    }
}

pub(super) fn generate_ci(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut provider = CiProvider::GitHub;
    let mut root = PathBuf::from(".");
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--provider" | "-p" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing provider after `--provider`"))?;
                provider = CiProvider::parse(raw)?;
            }
            "--path" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing directory after `--path`"))?;
                root = PathBuf::from(raw);
            }
            "--force" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate ci [--provider github|azure-devops|gitlab|all] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate ci` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    if !root.exists() {
        return Err(input_error(format!(
            "target directory `{}` does not exist",
            root.display()
        )));
    }

    let app_name = detect_package_name(&root).unwrap_or_else(|| "linda-app".to_owned());
    let mut written = Vec::new();

    if matches!(provider, CiProvider::GitHub | CiProvider::All) {
        let gh_path = root.join(".github/workflows/ci.yml");
        write_ci_file(&gh_path, &render_github_actions(&app_name), force)?;
        written.push(gh_path);
    }
    if matches!(provider, CiProvider::AzureDevOps | CiProvider::All) {
        let ado_path = root.join("azure-pipelines.yml");
        write_ci_file(&ado_path, &render_azure_pipelines(&app_name), force)?;
        written.push(ado_path);
    }
    if matches!(provider, CiProvider::GitLab | CiProvider::All) {
        let gl_path = root.join(".gitlab-ci.yml");
        write_ci_file(&gl_path, &render_gitlab_ci(&app_name), force)?;
        written.push(gl_path);
    }

    println!(
        "Generated {} CI/CD pipeline file(s) for `{app_name}` in {}",
        written.len(),
        root.display()
    );
    Ok(())
}

fn write_ci_file(path: &Path, content: &str, force: bool) -> Result<(), Box<dyn Error>> {
    if path.exists() && !force {
        return Err(input_error(format!(
            "CI file `{}` already exists (pass `--force` to overwrite)",
            path.display()
        )));
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, content)?;
    Ok(())
}

fn render_github_actions(app_name: &str) -> String {
    format!(
        "name: {app_name} CI\n\n\
         on:\n\
         \x20 push:\n\
         \x20   branches: [main, master]\n\
         \x20 pull_request:\n\n\
         env:\n\
         \x20 CARGO_TERM_COLOR: always\n\
         \x20 RUSTFLAGS: \"-D warnings\"\n\n\
         jobs:\n\
         \x20 verify:\n\
         \x20   name: Verify (${{{{ matrix.os }}}})\n\
         \x20   runs-on: ${{{{ matrix.os }}}}\n\
         \x20   strategy:\n\
         \x20     fail-fast: false\n\
         \x20     matrix:\n\
         \x20       os: [windows-latest, ubuntu-latest]\n\
         \x20   steps:\n\
         \x20     - uses: actions/checkout@v4\n\
         \x20     - uses: dtolnay/rust-toolchain@stable\n\
         \x20       with:\n\
         \x20         components: rustfmt, clippy\n\
         \x20     - uses: Swatinem/rust-cache@v2\n\
         \x20     - name: Check formatting\n\
         \x20       run: cargo fmt --all -- --check\n\
         \x20     - name: Clippy strict lints\n\
         \x20       run: cargo clippy --all-targets -- -D warnings\n\
         \x20     - name: Run unit and integration tests\n\
         \x20       run: cargo test --all-targets\n"
    )
}

fn render_azure_pipelines(app_name: &str) -> String {
    format!(
        "# Azure DevOps CI pipeline for {app_name} (Windows 10/11 MSVC + Ubuntu)\n\
         trigger:\n\
         \x20 - main\n\n\
         strategy:\n\
         \x20 matrix:\n\
         \x20   Windows_MSVC:\n\
         \x20     imageName: 'windows-latest'\n\
         \x20   Linux_GNU:\n\
         \x20     imageName: 'ubuntu-latest'\n\n\
         pool:\n\
         \x20 vmImage: $(imageName)\n\n\
         steps:\n\
         \x20 - script: |\n\
         \x20     rustup update stable\n\
         \x20     rustup default stable\n\
         \x20     rustup component add rustfmt clippy\n\
         \x20   displayName: 'Install stable Rust toolchain'\n\
         \x20 - script: cargo fmt --all -- --check\n\
         \x20   displayName: 'Check Rust formatting'\n\
         \x20 - script: cargo clippy --all-targets -- -D warnings\n\
         \x20   displayName: 'Run Clippy strict lints'\n\
         \x20 - script: cargo test --all-targets\n\
         \x20   displayName: 'Execute test suite'\n"
    )
}

fn render_gitlab_ci(app_name: &str) -> String {
    format!(
        "# GitLab CI pipeline for {app_name}\n\
         image: rust:1.88\n\n\
         variables:\n\
         \x20 CARGO_HOME: $CI_PROJECT_DIR/.cargo\n\n\
         cache:\n\
         \x20 paths:\n\
         \x20   - .cargo/bin/\n\
         \x20   - .cargo/registry/index/\n\
         \x20   - .cargo/registry/cache/\n\
         \x20   - target/\n\n\
         stages:\n\
         \x20 - lint\n\
         \x20 - test\n\n\
         lint:\n\
         \x20 stage: lint\n\
         \x20 script:\n\
         \x20   - rustup component add rustfmt clippy\n\
         \x20   - cargo fmt --all -- --check\n\
         \x20   - cargo clippy --all-targets -- -D warnings\n\n\
         test:\n\
         \x20 stage: test\n\
         \x20 script:\n\
         \x20   - cargo test --all-targets\n"
    )
}
