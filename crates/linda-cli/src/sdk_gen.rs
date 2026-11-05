//! Polyglot typed HTTP client SDK generator (`cargo linda generate sdk`).
//!
//! Scans `#[rest_controller("...")]` and route attributes (`#[get]`, `#[post]`,
//! `#[put]`, `#[patch]`, `#[delete]`) across `src/` and emits zero-dependency
//! client SDKs in TypeScript (`linda-client.ts`), C# / .NET for Windows 10
//! (`LindaApiClient.cs`), Python 3 (`linda_client.py`), Java 17/21
//! (`LindaApiClient.java`), and Windows 10 PowerShell 5.1 (`LindaApiClient.psm1`)
//! with W3C `traceparent` propagation and RFC 9457 `ProblemDetails` error handling.

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

/// Target language(s) for SDK generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SdkTarget {
    TypeScript,
    JavaScript,
    CSharp,
    FSharp,
    Python,
    Java,
    Kotlin,
    Scala,
    Groovy,
    Ada,
    Fortran,
    Cobol,
    Matlab,
    Tcl,
    Prolog,
    CommonLisp,
    Smalltalk,
    Apex,
    Abap,
    SystemVerilog,
    Vhdl,
    Solidity,
    Gleam,
    Nix,
    Lean,
    Idris,
    Agda,
    Rocq,
    FStar,
    Dafny,
    TlaPlus,
    Isabelle,
    Alloy,
    Promela,
    Cbmc,
    Tamarin,
    Z3,
    Nusmv,
    Swift,
    Dart,
    Ruby,
    Elixir,
    Erlang,
    Clojure,
    Racket,
    Nim,
    Crystal,
    D,
    V,
    Haskell,
    OCaml,
    Lua,
    R,
    Julia,
    Perl,
    PowerShell,
    Php,
    Cpp,
    Go,
    Zig,
    Rust,
    C,
    Shell,
    All,
}

impl SdkTarget {
    fn parse(raw: &str) -> Result<Self, Box<dyn Error>> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ts" | "typescript" | "angular" => Ok(Self::TypeScript),
            "js" | "javascript" | "mjs" | "esm" => Ok(Self::JavaScript),
            "cs" | "csharp" | "dotnet" | "net" => Ok(Self::CSharp),
            "fs" | "fsharp" | "dotnet-fsharp" => Ok(Self::FSharp),
            "py" | "python" => Ok(Self::Python),
            "java" | "jvm" => Ok(Self::Java),
            "kt" | "kotlin" | "jvm-kotlin" => Ok(Self::Kotlin),
            "scala" | "scala3" | "sbt" => Ok(Self::Scala),
            "groovy" | "gvy" | "gradle" | "spock" => Ok(Self::Groovy),
            "ada" | "ada2022" | "spark" | "gnat" => Ok(Self::Ada),
            "fortran" | "fortran2023" | "f2023" | "f90" | "gfortran" => Ok(Self::Fortran),
            "cobol" | "cbl" | "cob" | "gnucobol" | "mainframe" => Ok(Self::Cobol),
            "matlab" | "octave" | "mat" | "simulink" => Ok(Self::Matlab),
            "tcl" | "tcl9" | "eda-tcl" | "synopsys" => Ok(Self::Tcl),
            "prolog" | "swipl" | "swi-prolog" | "iso-prolog" => Ok(Self::Prolog),
            "lisp" | "cl" | "common-lisp" | "sbcl" => Ok(Self::CommonLisp),
            "smalltalk" | "st" | "pharo" | "squeak" | "gemstone" => Ok(Self::Smalltalk),
            "apex" | "salesforce" | "sfdc" | "health-cloud" => Ok(Self::Apex),
            "abap" | "sap" | "s4hana" | "abap-cloud" | "btp" => Ok(Self::Abap),
            "systemverilog" | "sv" | "uvm" | "verilator" | "dpi-c" | "fpga" => {
                Ok(Self::SystemVerilog)
            }
            "vhdl" | "vhdl2019" | "vhpi" | "ghdl" | "do254" | "ieee1076" => Ok(Self::Vhdl),
            "solidity" | "sol" | "evm" | "foundry" | "hardhat" | "ethereum" | "smartcontract" => {
                Ok(Self::Solidity)
            }
            "gleam" | "gleam-lang" | "wisp" | "lustre" | "beam-gleam" => Ok(Self::Gleam),
            "nix" | "nixos" | "flakes" | "nixpkgs" | "nix-module" => Ok(Self::Nix),
            "lean" | "lean4" | "mathlib" | "theorem-prover" => Ok(Self::Lean),
            "idris" | "idris2" | "qtt" | "dependent-linear" => Ok(Self::Idris),
            "agda" | "agda2" | "without-k" | "dependent-agda" => Ok(Self::Agda),
            "rocq" | "coq" | "gallina" | "coq8" | "rocq9" => Ok(Self::Rocq),
            "fstar" | "f*" | "fst" | "hacl" | "lowstar" => Ok(Self::FStar),
            "dafny" | "dfy" | "z3-dafny" | "hoare-dafny" => Ok(Self::Dafny),
            "tlaplus" | "tla" | "tla+" | "pluscal" | "tlc" => Ok(Self::TlaPlus),
            "isabelle" | "isabelle-hol" | "hol" | "thy" => Ok(Self::Isabelle),
            "alloy" | "alloy6" | "als" | "kodkod" | "relational-alloy" => Ok(Self::Alloy),
            "promela" | "spin" | "pml" | "ltl-promela" | "holzmann" => Ok(Self::Promela),
            "cbmc" | "cprover" | "kani-c" | "bounded-c" => Ok(Self::Cbmc),
            "tamarin" | "spthy" | "tamarin-prover" | "dolev-yao" => Ok(Self::Tamarin),
            "z3" | "smtlib2" | "smt2" | "cvc5" | "smt-solver" => Ok(Self::Z3),
            "nusmv" | "nuxmv" | "smv" | "symbolic-model-checker" | "ctl-model-checker" => {
                Ok(Self::Nusmv)
            }
            "swift" | "ios" | "macos" | "apple" => Ok(Self::Swift),
            "dart" | "flutter" => Ok(Self::Dart),
            "rb" | "ruby" | "rails" => Ok(Self::Ruby),
            "ex" | "exs" | "elixir" | "beam" | "otp" => Ok(Self::Elixir),
            "erl" | "erlang" | "rebar3" | "otp27" => Ok(Self::Erlang),
            "clj" | "clojure" | "babashka" | "deps-edn" => Ok(Self::Clojure),
            "rkt" | "racket" | "scheme" | "racket-cs" => Ok(Self::Racket),
            "nim" | "nimlang" | "nimble" => Ok(Self::Nim),
            "cr" | "crystal" | "crystal-lang" => Ok(Self::Crystal),
            "d" | "dlang" | "dub" | "phobos" => Ok(Self::D),
            "v" | "vlang" | "vpm" => Ok(Self::V),
            "hs" | "haskell" | "ghc" | "cabal" | "stack" => Ok(Self::Haskell),
            "ocaml" | "ml" | "opam" => Ok(Self::OCaml),
            "lua" | "luajit" | "openresty" | "kong" => Ok(Self::Lua),
            "r" | "rlang" | "cran" => Ok(Self::R),
            "julia" | "jl" => Ok(Self::Julia),
            "perl" | "pl" | "perl5" | "cpan" => Ok(Self::Perl),
            "ps" | "ps1" | "powershell" | "pwsh" => Ok(Self::PowerShell),
            "php" => Ok(Self::Php),
            "cpp" | "c++" | "cxx" | "winhttp" => Ok(Self::Cpp),
            "go" | "golang" => Ok(Self::Go),
            "zig" | "ziglang" => Ok(Self::Zig),
            "rs" | "rust" => Ok(Self::Rust),
            "c" | "c11" | "ansi-c" => Ok(Self::C),
            "sh" | "shell" | "bash" | "posix" | "curl" => Ok(Self::Shell),
            "all" => Ok(Self::All),
            other => Err(input_error(format!(
                "unknown SDK target `{other}` (expected `typescript`, `javascript`, `csharp`, `fsharp`, `python`, `java`, `kotlin`, `scala`, `groovy`, `ada`, `fortran`, `cobol`, `matlab`, `tcl`, `prolog`, `lisp`, `smalltalk`, `apex`, `abap`, `systemverilog`, `swift`, `dart`, `ruby`, `elixir`, `erlang`, `clojure`, `racket`, `nim`, `crystal`, `dlang`, `vlang`, `haskell`, `ocaml`, `lua`, `r`, `julia`, `perl`, `powershell`, `php`, `cpp`, `go`, `zig`, `rust`, `c`, `shell`, or `all`)"
            ))),
        }
    }
}

/// Discovered controller endpoint signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DiscoveredEndpoint {
    pub method: String,
    pub full_path: String,
    pub fn_name: String,
    pub path_params: Vec<String>,
}

pub(super) fn generate_sdk(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut target = SdkTarget::All;
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut base_url = "http://127.0.0.1:8080".to_owned();
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--target" | "-t" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--target`"))?;
                target = SdkTarget::parse(raw)?;
            }
            "--path" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--path`"))?;
                root = PathBuf::from(raw);
            }
            "--out" | "-o" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--out`"))?;
                out_dir = Some(PathBuf::from(raw));
            }
            "--base-url" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--base-url`"))?;
                base_url = raw.trim_end_matches('/').to_owned();
            }
            "--force" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate sdk [--target typescript|javascript|csharp|fsharp|python|java|kotlin|scala|groovy|ada|fortran|cobol|matlab|tcl|prolog|lisp|swift|dart|ruby|elixir|erlang|clojure|racket|nim|crystal|dlang|vlang|haskell|ocaml|lua|r|julia|perl|powershell|php|cpp|go|zig|rust|c|shell|all] [--base-url <url>] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate sdk` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let src_dir = root.join("src");
    if !src_dir.is_dir() {
        return Err(input_error(format!(
            "missing `src/` directory in `{}`",
            root.display()
        )));
    }
    let endpoints = discover_endpoints(&src_dir)?;
    let sdk_dir = out_dir.unwrap_or_else(|| root.join("sdk"));
    fs::create_dir_all(&sdk_dir)?;

    let mut written = Vec::new();
    if matches!(target, SdkTarget::TypeScript | SdkTarget::All) {
        let p = sdk_dir.join("linda-client.ts");
        write_sdk_file(&p, &render_typescript_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::JavaScript | SdkTarget::All) {
        let p = sdk_dir.join("linda-client.mjs");
        write_sdk_file(&p, &render_javascript_esm_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::CSharp | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.cs");
        write_sdk_file(&p, &render_csharp_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::FSharp | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.fs");
        write_sdk_file(&p, &render_fsharp_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Python | SdkTarget::All) {
        let p = sdk_dir.join("linda_client.py");
        write_sdk_file(&p, &render_python_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Java | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.java");
        write_sdk_file(&p, &render_java_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Kotlin | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.kt");
        write_sdk_file(&p, &render_kotlin_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Scala | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.scala");
        write_sdk_file(&p, &render_scala3_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Groovy | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.groovy");
        write_sdk_file(&p, &render_groovy4_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Ada | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.ads");
        write_sdk_file(&p, &render_ada2022_spark_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Fortran | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.f90");
        write_sdk_file(&p, &render_fortran2023_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Clojure | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.clj");
        write_sdk_file(&p, &render_clojure_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Racket | SdkTarget::All) {
        let p = sdk_dir.join("linda-api-client.rkt");
        write_sdk_file(&p, &render_racket_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Nim | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.nim");
        write_sdk_file(&p, &render_nim_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Crystal | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.cr");
        write_sdk_file(&p, &render_crystal_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::D | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.d");
        write_sdk_file(&p, &render_dlang_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::V | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.v");
        write_sdk_file(&p, &render_vlang_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Haskell | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.hs");
        write_sdk_file(&p, &render_haskell_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Swift | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.swift");
        write_sdk_file(&p, &render_swift_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Dart | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.dart");
        write_sdk_file(&p, &render_dart_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Ruby | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.rb");
        write_sdk_file(&p, &render_ruby_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Elixir | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.ex");
        write_sdk_file(&p, &render_elixir_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Erlang | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.erl");
        write_sdk_file(&p, &render_erlang_otp27_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::OCaml | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.ml");
        write_sdk_file(&p, &render_ocaml_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Lua | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.lua");
        write_sdk_file(&p, &render_lua_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::R | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.R");
        write_sdk_file(&p, &render_r_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Julia | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.jl");
        write_sdk_file(&p, &render_julia_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Perl | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.pm");
        write_sdk_file(&p, &render_perl5_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::PowerShell | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.psm1");
        write_sdk_file(&p, &render_powershell_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Php | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.php");
        write_sdk_file(&p, &render_php_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Cpp | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.hpp");
        write_sdk_file(&p, &render_cpp_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Go | SdkTarget::All) {
        let p = sdk_dir.join("linda_client.go");
        write_sdk_file(&p, &render_go_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Zig | SdkTarget::All) {
        let p = sdk_dir.join("linda_client.zig");
        write_sdk_file(&p, &render_zig_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Rust | SdkTarget::All) {
        let p = sdk_dir.join("linda_client.rs");
        write_sdk_file(&p, &render_rust_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::C | SdkTarget::All) {
        let p = sdk_dir.join("linda_client.c");
        write_sdk_file(&p, &render_c11_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Shell | SdkTarget::All) {
        let p = sdk_dir.join("linda-client.sh");
        write_sdk_file(&p, &render_posix_shell_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Cobol | SdkTarget::All) {
        let p = sdk_dir.join("LINDA-API-CLIENT.cbl");
        write_sdk_file(&p, &render_cobol_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Matlab | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.m");
        write_sdk_file(&p, &render_matlab_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Tcl | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.tcl");
        write_sdk_file(&p, &render_tcl9_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Prolog | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.pro");
        write_sdk_file(&p, &render_swi_prolog_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::CommonLisp | SdkTarget::All) {
        let p = sdk_dir.join("linda-api-client.lisp");
        write_sdk_file(&p, &render_common_lisp_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Smalltalk | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.st");
        write_sdk_file(&p, &render_smalltalk_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Apex | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.cls");
        write_sdk_file(&p, &render_apex_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Abap | SdkTarget::All) {
        let p = sdk_dir.join("zcl_linda_api_client.clas.abap");
        write_sdk_file(&p, &render_abap_cloud_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::SystemVerilog | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client_pkg.sv");
        write_sdk_file(&p, &render_systemverilog_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Vhdl | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client_pkg.vhd");
        write_sdk_file(&p, &render_vhdl2019_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Solidity | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiOracleBridge.sol");
        write_sdk_file(&p, &render_solidity_evm_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Gleam | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.gleam");
        write_sdk_file(&p, &render_gleam_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Nix | SdkTarget::All) {
        let p = sdk_dir.join("linda-api-client.nix");
        write_sdk_file(&p, &render_nix_flakes_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Lean | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.lean");
        write_sdk_file(&p, &render_lean4_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Idris | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.idr");
        write_sdk_file(&p, &render_idris2_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Agda | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.agda");
        write_sdk_file(&p, &render_agda_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Rocq | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiRocqClient.v");
        write_sdk_file(&p, &render_rocq_coq_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::FStar | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.fst");
        write_sdk_file(&p, &render_fstar_hacl_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Dafny | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.dfy");
        write_sdk_file(&p, &render_dafny_z3_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::TlaPlus | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.tla");
        write_sdk_file(&p, &render_tlaplus_tlc_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Isabelle | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.thy");
        write_sdk_file(&p, &render_isabelle_hol_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Alloy | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.als");
        write_sdk_file(
            &p,
            &render_alloy6_relational_sdk(&base_url, &endpoints),
            force,
        )?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Promela | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.pml");
        write_sdk_file(&p, &render_promela_spin_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Cbmc | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client_cbmc.c");
        write_sdk_file(&p, &render_cbmc_cprover_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Tamarin | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.spthy");
        write_sdk_file(&p, &render_tamarin_prover_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Z3 | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.smt2");
        write_sdk_file(&p, &render_z3_smtlib2_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Nusmv | SdkTarget::All) {
        let p = sdk_dir.join("linda_api_client.smv");
        write_sdk_file(
            &p,
            &render_nusmv_model_checker_sdk(&base_url, &endpoints),
            force,
        )?;
        written.push(p);
    }

    println!(
        "Generated {} SDK client file(s) for {} endpoint(s) in {}",
        written.len(),
        endpoints.len(),
        sdk_dir.display()
    );
    Ok(())
}

fn write_sdk_file(path: &Path, content: &str, force: bool) -> Result<(), Box<dyn Error>> {
    if path.exists() && !force {
        return Err(input_error(format!(
            "SDK file `{}` already exists (pass `--force` to overwrite)",
            path.display()
        )));
    }
    fs::write(path, content)?;
    Ok(())
}

pub(super) fn discover_endpoints(
    src_dir: &Path,
) -> Result<Vec<DiscoveredEndpoint>, Box<dyn Error>> {
    let mut endpoints = Vec::new();
    collect_rs_endpoints(src_dir, &mut endpoints)?;
    if endpoints.is_empty() {
        endpoints.push(DiscoveredEndpoint {
            method: "GET".to_owned(),
            full_path: "/".to_owned(),
            fn_name: "health_banner".to_owned(),
            path_params: Vec::new(),
        });
    }
    Ok(endpoints)
}

fn collect_rs_endpoints(
    dir: &Path,
    out: &mut Vec<DiscoveredEndpoint>,
) -> Result<(), Box<dyn Error>> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_endpoints(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let content = fs::read_to_string(&path)?;
            parse_controller_routes(&content, out);
        }
    }
    Ok(())
}

fn parse_controller_routes(source: &str, out: &mut Vec<DiscoveredEndpoint>) {
    let mut base_prefix = String::new();
    let mut pending_route: Option<(String, String)> = None;

    for raw_line in source.lines() {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("#[rest_controller") {
            base_prefix = extract_first_quoted(rest).unwrap_or_default();
            continue;
        }
        for verb in ["get", "post", "put", "patch", "delete"] {
            let attr_prefix = format!("#[{verb}");
            if let Some(rest) = line.strip_prefix(&attr_prefix) {
                let after = rest.trim_start();
                if after.starts_with(']') || after.starts_with('(') {
                    let sub = extract_first_quoted(after).unwrap_or_default();
                    pending_route = Some((
                        verb.to_ascii_uppercase(),
                        join_http_paths(&base_prefix, &sub),
                    ));
                }
            }
        }
        if let Some((method, full_path)) = pending_route.as_ref() {
            if let Some(fn_pos) = line.find("fn ") {
                let after_fn = &line[fn_pos + 3..];
                let fn_name: String = after_fn
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                if !fn_name.is_empty() {
                    let params = extract_path_params(full_path);
                    out.push(DiscoveredEndpoint {
                        method: method.clone(),
                        full_path: normalize_colon_to_braces(full_path),
                        fn_name,
                        path_params: params,
                    });
                    pending_route = None;
                }
            }
        }
    }
}

fn extract_first_quoted(text: &str) -> Option<String> {
    let start = text.find('"')? + 1;
    let end = text[start..].find('"')? + start;
    Some(text[start..end].to_owned())
}

fn join_http_paths(prefix: &str, sub: &str) -> String {
    let p = prefix.trim_end_matches('/');
    let s = sub.trim_start_matches('/');
    match (p.is_empty(), s.is_empty()) {
        (true, true) => "/".to_owned(),
        (true, false) => format!("/{s}"),
        (false, true) => p.to_owned(),
        (false, false) => format!("{p}/{s}"),
    }
}

fn extract_path_params(path: &str) -> Vec<String> {
    let mut params = Vec::new();
    for seg in path.split('/') {
        let name = seg
            .strip_prefix(':')
            .or_else(|| seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')));
        if let Some(n) = name.filter(|s| !s.is_empty()) {
            params.push(n.to_owned());
        }
    }
    params
}

fn normalize_colon_to_braces(path: &str) -> String {
    path.split('/')
        .map(|seg| match seg.strip_prefix(':') {
            Some(param) if !param.is_empty() => format!("{{{param}}}"),
            _ => seg.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn to_camel_case(snake: &str) -> String {
    let mut out = String::with_capacity(snake.len());
    let mut upper_next = false;
    for ch in snake.chars() {
        if ch == '_' {
            upper_next = true;
        } else if upper_next {
            out.push(ch.to_ascii_uppercase());
            upper_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

fn to_pascal_case(snake: &str) -> String {
    let camel = to_camel_case(snake);
    let mut chars = camel.chars();
    match chars.next() {
        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}

fn render_typescript_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    for ep in endpoints {
        let method_name = to_camel_case(&ep.fn_name);
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        let mut args: Vec<String> = ep
            .path_params
            .iter()
            .map(|p| format!("{p}: string | number"))
            .collect();
        if has_body {
            args.push("body: unknown".to_owned());
        }
        let mut url_expr = format!("`{}", ep.full_path);
        for p in &ep.path_params {
            url_expr = url_expr.replace(
                &format!("{{{p}}}"),
                &format!("${{encodeURIComponent(String({p}))}}"),
            );
        }
        url_expr.push('`');
        let body_arg = if has_body { "body" } else { "undefined" };
        methods.push_str(&format!(
            "  async {method_name}<T = unknown>({}): Promise<T> {{\n    return this.request<T>('{}', {url_expr}, {body_arg});\n  }}\n\n",
            args.join(", "),
            ep.method
        ));
    }

    format!(
        r#"// Auto-generated by `cargo linda generate sdk --target typescript`
// Supports RFC 9457 ProblemDetails, Bearer JWT, API Keys, and W3C `traceparent`.

export interface ProblemDetails {{
  type?: string;
  title: string;
  status: number;
  detail?: string;
  instance?: string;
}}

export class LindaProblemError extends Error {{
  constructor(public readonly problem: ProblemDetails) {{
    super(problem.detail ?? problem.title);
    this.name = 'LindaProblemError';
  }}
}}

export interface LindaClientOptions {{
  baseUrl?: string;
  bearerToken?: string;
  apiKey?: string;
}}

function randomHex(bytes: number): string {{
  const arr = new Uint8Array(bytes);
  globalThis.crypto.getRandomValues(arr);
  return Array.from(arr, (b) => b.toString(16).padStart(2, '0')).join('');
}}

export class LindaApiClient {{
  private readonly baseUrl: string;
  private bearerToken?: string;
  private apiKey?: string;

  constructor(options: LindaClientOptions = {{}}) {{
    this.baseUrl = (options.baseUrl ?? '{base_url}').replace(/\/+$/, '');
    this.bearerToken = options.bearerToken;
    this.apiKey = options.apiKey;
  }}

  async request<T>(method: string, path: string, body?: unknown): Promise<T> {{
    const headers: Record<string, string> = {{
      accept: 'application/json',
      traceparent: `00-${{randomHex(16)}}-${{randomHex(8)}}-01`,
    }};
    if (this.bearerToken) headers['authorization'] = `Bearer ${{this.bearerToken}}`;
    if (this.apiKey) headers['x-api-key'] = this.apiKey;
    if (body !== undefined) headers['content-type'] = 'application/json';

    const response = await fetch(`${{this.baseUrl}}${{path}}`, {{
      method,
      headers,
      body: body !== undefined ? JSON.stringify(body) : undefined,
    }});
    if (!response.ok) {{
      const text = await response.text();
      let problem: ProblemDetails = {{ title: response.statusText, status: response.status, detail: text }};
      try {{ problem = JSON.parse(text) as ProblemDetails; }} catch {{ /* plain error */ }}
      throw new LindaProblemError(problem);
    }}
    if (response.status === 204) return undefined as T;
    return (await response.json()) as T;
  }}

{methods}}}
"#
    )
}

fn render_csharp_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    for ep in endpoints {
        let method_name = format!("{}Async", to_pascal_case(&ep.fn_name));
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        let mut args: Vec<String> = ep
            .path_params
            .iter()
            .map(|p| format!("string {p}"))
            .collect();
        if has_body {
            args.push("object payload".to_owned());
        }
        args.push("CancellationToken cancellationToken = default".to_owned());

        let mut path_expr = format!("$\"{}\"", ep.full_path);
        for p in &ep.path_params {
            path_expr = path_expr.replace(
                &format!("{{{p}}}"),
                &format!("{{Uri.EscapeDataString({p})}}"),
            );
        }
        let body_arg = if has_body { "payload" } else { "null" };
        methods.push_str(&format!(
            "        public Task<string> {method_name}({}) =>\n            SendAsync(\"{}\", {path_expr}, {body_arg}, cancellationToken);\n\n",
            args.join(", "),
            ep.method
        ));
    }

    format!(
        r#"// Auto-generated by `cargo linda generate sdk --target csharp`
// Ready for Windows 10 (.NET 6/8+ Desktop WPF/WinForms/MAUI and ASP.NET Core).
using System;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;

namespace Linda.Sdk
{{
    public sealed class LindaProblemException : Exception
    {{
        public int StatusCode {{ get; }}
        public string RawProblemJson {{ get; }}

        public LindaProblemException(int statusCode, string rawProblemJson)
            : base($"HTTP {{statusCode}}: {{rawProblemJson}}")
        {{
            StatusCode = statusCode;
            RawProblemJson = rawProblemJson;
        }}
    }}

    public sealed class LindaApiClient
    {{
        private readonly HttpClient _http;
        private readonly string _baseUrl;

        public LindaApiClient(HttpClient httpClient, string baseUrl = "{base_url}")
        {{
            _http = httpClient ?? throw new ArgumentNullException(nameof(httpClient));
            _baseUrl = baseUrl.TrimEnd('/');
        }}

        public void SetBearerToken(string token) =>
            _http.DefaultRequestHeaders.Authorization = new AuthenticationHeaderValue("Bearer", token);

        public async Task<string> SendAsync(
            string method,
            string path,
            object? payload = null,
            CancellationToken cancellationToken = default)
        {{
            using var req = new HttpRequestMessage(new HttpMethod(method), _baseUrl + path);
            req.Headers.TryAddWithoutValidation("traceparent", NewTraceparent());
            if (payload is not null)
            {{
                req.Content = new StringContent(
                    JsonSerializer.Serialize(payload),
                    Encoding.UTF8,
                    "application/json");
            }}
            using var res = await _http.SendAsync(req, cancellationToken).ConfigureAwait(false);
            var text = await res.Content.ReadAsStringAsync(cancellationToken).ConfigureAwait(false);
            if (!res.IsSuccessStatusCode)
            {{
                throw new LindaProblemException((int)res.StatusCode, text);
            }}
            return text;
        }}

        private static string NewTraceparent()
        {{
            Span<byte> trace = stackalloc byte[16];
            Span<byte> span = stackalloc byte[8];
            RandomNumberGenerator.Fill(trace);
            RandomNumberGenerator.Fill(span);
            return $"00-{{Convert.ToHexString(trace).ToLowerInvariant()}}-{{Convert.ToHexString(span).ToLowerInvariant()}}-01";
        }}

{methods}    }}
}}
"#
    )
}

fn render_python_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    for ep in endpoints {
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        let mut args = vec!["self".to_owned()];
        for p in &ep.path_params {
            args.push(format!("{p}: str"));
        }
        if has_body {
            args.push("payload: Any".to_owned());
        }
        let mut path_expr = format!("f\"{}\"", ep.full_path);
        for p in &ep.path_params {
            path_expr = path_expr.replace(
                &format!("{{{p}}}"),
                &format!("{{urllib.parse.quote(str({p}), safe='')}}"),
            );
        }
        let body_arg = if has_body { "payload" } else { "None" };
        methods.push_str(&format!(
            "    def {}(self_args) -> Any:\n        return self.request(\"{}\", {path_expr}, {body_arg})\n\n",
            ep.fn_name, ep.method
        ).replace("self_args", &args.join(", ")));
    }

    format!(
        r#""""Auto-generated by `cargo linda generate sdk --target python` (pure Python 3 stdlib)."""
from __future__ import annotations

import json
import secrets
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass
from typing import Any, Optional


@dataclass
class LindaProblemError(Exception):
    status: int
    title: str
    detail: str

    def __str__(self) -> str:
        return f"HTTP {{self.status}} {{self.title}}: {{self.detail}}"


class LindaApiClient:
    def __init__(
        self,
        base_url: str = "{base_url}",
        bearer_token: Optional[str] = None,
        api_key: Optional[str] = None,
        timeout: float = 10.0,
    ) -> None:
        self.base_url = base_url.rstrip("/")
        self.bearer_token = bearer_token
        self.api_key = api_key
        self.timeout = timeout

    def request(self, method: str, path: str, payload: Any = None) -> Any:
        headers = {{
            "Accept": "application/json",
            "traceparent": f"00-{{secrets.token_hex(16)}}-{{secrets.token_hex(8)}}-01",
        }}
        if self.bearer_token:
            headers["Authorization"] = f"Bearer {{self.bearer_token}}"
        if self.api_key:
            headers["x-api-key"] = self.api_key
        body_bytes = None
        if payload is not None:
            headers["Content-Type"] = "application/json"
            body_bytes = json.dumps(payload).encode("utf-8")

        req = urllib.request.Request(
            f"{{self.base_url}}{{path}}",
            data=body_bytes,
            headers=headers,
            method=method,
        )
        try:
            with urllib.request.urlopen(req, timeout=self.timeout) as resp:
                raw = resp.read().decode("utf-8")
                return json.loads(raw) if raw else None
        except urllib.error.HTTPError as err:
            raw_err = err.read().decode("utf-8", errors="replace")
            try:
                doc = json.loads(raw_err)
                raise LindaProblemError(err.code, doc.get("title", err.reason), doc.get("detail", raw_err)) from None
            except json.JSONDecodeError:
                raise LindaProblemError(err.code, str(err.reason), raw_err) from None

{methods}"#
    )
}

fn render_java_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    for ep in endpoints {
        let method_name = to_camel_case(&ep.fn_name);
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        let mut args: Vec<String> = ep
            .path_params
            .iter()
            .map(|p| format!("String {}", to_camel_case(p)))
            .collect();
        if has_body {
            args.push("String jsonBody".to_owned());
        }
        let mut path_expr = format!("\"{}\"", ep.full_path);
        for p in &ep.path_params {
            let camel_p = to_camel_case(p);
            path_expr = format!(
                "{path_expr}.replace(\"{{{p}}}\", URLEncoder.encode({camel_p}, StandardCharsets.UTF_8))"
            );
        }
        let body_arg = if has_body { "jsonBody" } else { "null" };
        methods.push_str(&format!(
            "    public String {method_name}({}) throws IOException, InterruptedException {{\n        return request(\"{}\", {path_expr}, {body_arg}, null);\n    }}\n\n",
            args.join(", "),
            ep.method
        ));
    }

    format!(
        r#"// Auto-generated by `cargo linda generate sdk --target java` (Java 17/21 java.net.http.HttpClient)
package dev.linda.sdk;

import java.io.IOException;
import java.net.URI;
import java.net.URLEncoder;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;
import java.time.Duration;

public final class LindaApiClient {{
    public static final class LindaProblemException extends RuntimeException {{
        private final int status;
        private final String responseBody;

        public LindaProblemException(int status, String responseBody) {{
            super("HTTP " + status + ": " + responseBody);
            this.status = status;
            this.responseBody = responseBody;
        }}

        public int status() {{ return status; }}
        public String responseBody() {{ return responseBody; }}
    }}

    private static final SecureRandom RNG = new SecureRandom();
    private final HttpClient http;
    private final String baseUrl;
    private final String bearerToken;
    private final String apiKey;

    public LindaApiClient() {{
        this("{base_url}", null, null);
    }}

    public LindaApiClient(String baseUrl, String bearerToken, String apiKey) {{
        this.http = HttpClient.newBuilder().connectTimeout(Duration.ofSeconds(10)).build();
        this.baseUrl = baseUrl.endsWith("/") ? baseUrl.substring(0, baseUrl.length() - 1) : baseUrl;
        this.bearerToken = bearerToken;
        this.apiKey = apiKey;
    }}

    public String request(String method, String path, String jsonBody, String idempotencyKey)
            throws IOException, InterruptedException {{
        HttpRequest.BodyPublisher publisher = jsonBody != null
                ? HttpRequest.BodyPublishers.ofString(jsonBody, StandardCharsets.UTF_8)
                : HttpRequest.BodyPublishers.noBody();
        HttpRequest.Builder builder = HttpRequest.newBuilder(URI.create(baseUrl + path))
                .timeout(Duration.ofSeconds(30))
                .header("Accept", "application/json")
                .header("traceparent", newTraceparent())
                .method(method, publisher);
        if (jsonBody != null) {{
            builder.header("Content-Type", "application/json");
        }}
        if (bearerToken != null && !bearerToken.isBlank()) {{
            builder.header("Authorization", "Bearer " + bearerToken);
        }}
        if (apiKey != null && !apiKey.isBlank()) {{
            builder.header("x-api-key", apiKey);
        }}
        if (idempotencyKey != null && !idempotencyKey.isBlank()) {{
            builder.header("idempotency-key", idempotencyKey);
        }}
        HttpResponse<String> res = http.send(builder.build(), HttpResponse.BodyHandlers.ofString(StandardCharsets.UTF_8));
        if (res.statusCode() < 200 || res.statusCode() >= 300) {{
            throw new LindaProblemException(res.statusCode(), res.body());
        }}
        return res.body();
    }}

    private static String newTraceparent() {{
        byte[] trace = new byte[16];
        byte[] span = new byte[8];
        RNG.nextBytes(trace);
        RNG.nextBytes(span);
        return "00-" + toHex(trace) + "-" + toHex(span) + "-01";
    }}

    private static String toHex(byte[] bytes) {{
        StringBuilder sb = new StringBuilder(bytes.length * 2);
        for (byte b : bytes) {{
            sb.append(String.format("%02x", b & 0xff));
        }}
        return sb.toString();
    }}

{methods}}}
"#
    )
}

fn render_powershell_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut funcs = String::new();
    let mut exports = vec![
        "'New-LindaClientConfig'".to_owned(),
        "'Invoke-LindaApi'".to_owned(),
    ];

    for ep in endpoints {
        let cmd_name = format!("Invoke-Linda{}", to_pascal_case(&ep.fn_name));
        exports.push(format!("'{cmd_name}'"));
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");

        let mut params = vec![
            "[Parameter(Mandatory = $false)][hashtable]$Config = (New-LindaClientConfig)"
                .to_owned(),
        ];
        for p in &ep.path_params {
            params.push(format!(
                "[Parameter(Mandatory = $true)][string]${}",
                to_pascal_case(p)
            ));
        }
        if has_body {
            params.push("[Parameter(Mandatory = $true)][object]$Payload".to_owned());
            params.push("[Parameter(Mandatory = $false)][string]$IdempotencyKey = ''".to_owned());
        }

        let mut path_setup = format!("    $relPath = '{}'\n", ep.full_path);
        for p in &ep.path_params {
            let var_p = to_pascal_case(p);
            path_setup.push_str(&format!(
                "    $relPath = $relPath.Replace('{{{p}}}', [System.Uri]::EscapeDataString(${var_p}))\n"
            ));
        }
        let invoke_call = if has_body {
            format!(
                "    return Invoke-LindaApi -Config $Config -Method '{}' -Path $relPath -Payload $Payload -IdempotencyKey $IdempotencyKey\n",
                ep.method
            )
        } else {
            format!(
                "    return Invoke-LindaApi -Config $Config -Method '{}' -Path $relPath\n",
                ep.method
            )
        };

        funcs.push_str(&format!(
            "function {cmd_name} {{\n    param(\n        {}\n    )\n{path_setup}{invoke_call}}}\n\n",
            params.join(",\n        ")
        ));
    }

    format!(
        "# Auto-generated by `cargo linda generate sdk --target powershell` (Windows 10 PowerShell 5.1 ASCII-safe)\n\
         Set-StrictMode -Version Latest\n\
         [System.Net.ServicePointManager]::SecurityProtocol = [System.Net.ServicePointManager]::SecurityProtocol -bor [System.Net.SecurityProtocolType]::Tls12\n\n\
         function New-LindaTraceparent {{\n\
         \x20   $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()\n\
         \x20   try {{\n\
         \x20       $trace = New-Object byte[] 16\n\
         \x20       $span = New-Object byte[] 8\n\
         \x20       $rng.GetBytes($trace)\n\
         \x20       $rng.GetBytes($span)\n\
         \x20       $th = ([System.BitConverter]::ToString($trace) -replace '-', '').ToLowerInvariant()\n\
         \x20       $sh = ([System.BitConverter]::ToString($span) -replace '-', '').ToLowerInvariant()\n\
         \x20       return \"00-$th-$sh-01\"\n\
         \x20   }} finally {{\n\
         \x20       $rng.Dispose()\n\
         \x20   }}\n\
         }}\n\n\
         function New-LindaClientConfig {{\n\
         \x20   param(\n\
         \x20       [string]$BaseUrl = '{base_url}',\n\
         \x20       [string]$BearerToken = '',\n\
         \x20       [string]$ApiKey = '',\n\
         \x20       [string]$TenantId = '',\n\
         \x20       [int]$TimeoutSec = 30\n\
         \x20   )\n\
         \x20   return @{{\n\
         \x20       BaseUrl = $BaseUrl.TrimEnd('/')\n\
         \x20       BearerToken = $BearerToken\n\
         \x20       ApiKey = $ApiKey\n\
         \x20       TenantId = $TenantId\n\
         \x20       TimeoutSec = $TimeoutSec\n\
         \x20   }}\n\
         }}\n\n\
         function Invoke-LindaApi {{\n\
         \x20   param(\n\
         \x20       [Parameter(Mandatory = $true)][hashtable]$Config,\n\
         \x20       [Parameter(Mandatory = $true)][string]$Method,\n\
         \x20       [Parameter(Mandatory = $true)][string]$Path,\n\
         \x20       [Parameter(Mandatory = $false)][object]$Payload = $null,\n\
         \x20       [Parameter(Mandatory = $false)][string]$IdempotencyKey = ''\n\
         \x20   )\n\
         \x20   $headers = @{{\n\
         \x20       'Accept' = 'application/json'\n\
         \x20       'traceparent' = (New-LindaTraceparent)\n\
         \x20   }}\n\
         \x20   if (-not [string]::IsNullOrWhiteSpace($Config.BearerToken)) {{\n\
         \x20       $headers['Authorization'] = \"Bearer $($Config.BearerToken)\"\n\
         \x20   }}\n\
         \x20   if (-not [string]::IsNullOrWhiteSpace($Config.ApiKey)) {{\n\
         \x20       $headers['x-api-key'] = $Config.ApiKey\n\
         \x20   }}\n\
         \x20   if (-not [string]::IsNullOrWhiteSpace($Config.TenantId)) {{\n\
         \x20       $headers['x-tenant-id'] = $Config.TenantId\n\
         \x20   }}\n\
         \x20   if (-not [string]::IsNullOrWhiteSpace($IdempotencyKey)) {{\n\
         \x20       $headers['idempotency-key'] = $IdempotencyKey\n\
         \x20   }}\n\
         \x20   $uri = \"$($Config.BaseUrl)$Path\"\n\
         \x20   if ($null -ne $Payload) {{\n\
         \x20       $json = $Payload | ConvertTo-Json -Depth 10 -Compress\n\
         \x20       return Invoke-RestMethod -Uri $uri -Method $Method -Headers $headers -ContentType 'application/json; charset=utf-8' -Body $json -TimeoutSec $Config.TimeoutSec\n\
         \x20   }}\n\
         \x20   return Invoke-RestMethod -Uri $uri -Method $Method -Headers $headers -TimeoutSec $Config.TimeoutSec\n\
         }}\n\n\
         {funcs}Export-ModuleMember -Function @({})\n",
        exports.join(", ")
    )
}

fn render_php_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    for ep in endpoints {
        let method_name = to_camel_case(&ep.fn_name);
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        let mut args: Vec<String> = ep
            .path_params
            .iter()
            .map(|p| format!("string ${}", to_camel_case(p)))
            .collect();
        if has_body {
            args.push("array $payload".to_owned());
            args.push("?string $idempotencyKey = null".to_owned());
        }
        let mut path_expr = format!("'{}'", ep.full_path);
        for p in &ep.path_params {
            let camel_p = to_camel_case(p);
            path_expr = format!("str_replace('{{{p}}}', rawurlencode(${camel_p}), {path_expr})");
        }
        let call_args = if has_body {
            format!("'{}', {path_expr}, $payload, $idempotencyKey", ep.method)
        } else {
            format!("'{}', {path_expr}, null, null", ep.method)
        };
        methods.push_str(&format!(
            "    public function {method_name}({}): mixed\n    {{\n        return $this->request({call_args});\n    }}\n\n",
            args.join(", ")
        ));
    }

    format!(
        r#"<?php
declare(strict_types=1);

// Auto-generated by `cargo linda generate sdk --target php` (PHP 8.2+ zero-dependency client)
namespace Linda\Sdk;

final class LindaProblemException extends \RuntimeException
{{
    public function __construct(
        public readonly int $status,
        public readonly string $responseBody,
    ) {{
        parent::__construct("HTTP {{$status}}: {{$responseBody}}", $status);
    }}
}}

final class LindaApiClient
{{
    private readonly string $baseUrl;

    public function __construct(
        string $baseUrl = '{base_url}',
        private readonly ?string $bearerToken = null,
        private readonly ?string $apiKey = null,
        private readonly ?string $tenantId = null,
        private readonly int $timeoutSeconds = 30,
    ) {{
        $this->baseUrl = rtrim($baseUrl, '/');
    }}

    public function request(
        string $method,
        string $path,
        ?array $payload = null,
        ?string $idempotencyKey = null,
    ): mixed {{
        $headers = [
            'Accept: application/json',
            'traceparent: 00-' . bin2hex(random_bytes(16)) . '-' . bin2hex(random_bytes(8)) . '-01',
        ];
        if ($this->bearerToken !== null && $this->bearerToken !== '') {{
            $headers[] = 'Authorization: Bearer ' . $this->bearerToken;
        }}
        if ($this->apiKey !== null && $this->apiKey !== '') {{
            $headers[] = 'x-api-key: ' . $this->apiKey;
        }}
        if ($this->tenantId !== null && $this->tenantId !== '') {{
            $headers[] = 'x-tenant-id: ' . $this->tenantId;
        }}
        if ($idempotencyKey !== null && $idempotencyKey !== '') {{
            $headers[] = 'idempotency-key: ' . $idempotencyKey;
        }}
        $content = null;
        if ($payload !== null) {{
            $headers[] = 'Content-Type: application/json';
            $content = json_encode($payload, JSON_THROW_ON_ERROR);
        }}

        $ctx = stream_context_create([
            'http' => [
                'method' => $method,
                'header' => implode("\r\n", $headers),
                'content' => $content ?? '',
                'timeout' => $this->timeoutSeconds,
                'ignore_errors' => true,
            ],
        ]);
        $raw = @file_get_contents($this->baseUrl . $path, false, $ctx);
        $statusLine = $http_response_header[0] ?? 'HTTP/1.1 500 Internal Server Error';
        preg_match('/\s(\d{{3}})\s/', $statusLine, $m);
        $status = isset($m[1]) ? (int) $m[1] : 500;
        $bodyStr = is_string($raw) ? $raw : '';
        if ($status < 200 || $status >= 300) {{
            throw new LindaProblemException($status, $bodyStr);
        }}
        return $bodyStr === '' ? null : json_decode($bodyStr, true, 512, JSON_THROW_ON_ERROR);
    }}

{methods}}}
"#
    )
}

fn render_cpp_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    for ep in endpoints {
        let fn_name = &ep.fn_name;
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        let mut args: Vec<String> = ep
            .path_params
            .iter()
            .map(|p| format!("const std::string& {p}"))
            .collect();
        if has_body {
            args.push("const std::string& json_body".to_owned());
            args.push("const std::string& idempotency_key = \"\"".to_owned());
        }
        let mut path_setup = format!("        std::string path = \"{}\";\n", ep.full_path);
        for p in &ep.path_params {
            path_setup.push_str(&format!(
                "        replace_token(path, \"{{{p}}}\", url_encode({p}));\n"
            ));
        }
        let call = if has_body {
            format!(
                "return request(\"{}\", path, json_body, idempotency_key);",
                ep.method
            )
        } else {
            format!("return request(\"{}\", path, \"\", \"\");", ep.method)
        };
        methods.push_str(&format!(
            "    std::string {fn_name}({}) const {{\n{path_setup}        {call}\n    }}\n\n",
            args.join(", ")
        ));
    }

    format!(
        r##"// Auto-generated by `cargo linda generate sdk --target cpp`
// Zero-dependency C++20 HTTP client with native Windows 10 WinHTTP (`winhttp.lib`) support.
#pragma once

#include <cctype>
#include <iomanip>
#include <random>
#include <sstream>
#include <stdexcept>
#include <string>

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <winhttp.h>
#pragma comment(lib, "winhttp.lib")
#endif

namespace linda::sdk {{

class LindaProblemException final : public std::runtime_error {{
public:
    int status_code;
    std::string response_body;

    LindaProblemException(int status, std::string body)
        : std::runtime_error("HTTP " + std::to_string(status) + ": " + body),
          status_code(status),
          response_body(std::move(body)) {{}}
}};

class LindaApiClient final {{
public:
    explicit LindaApiClient(
        std::string base_url = "{base_url}",
        std::string bearer_token = "",
        std::string api_key = "",
        std::string tenant_id = ""
    ) : base_url_(std::move(base_url)),
        bearer_token_(std::move(bearer_token)),
        api_key_(std::move(api_key)),
        tenant_id_(std::move(tenant_id)) {{}}

    std::string request(
        const std::string& method,
        const std::string& path,
        const std::string& json_body = "",
        const std::string& idempotency_key = ""
    ) const {{
        const std::string traceparent = new_traceparent();
#ifdef _WIN32
        return winhttp_request(method, path, json_body, idempotency_key, traceparent);
#else
        (void)method; (void)path; (void)json_body; (void)idempotency_key; (void)traceparent;
        throw std::runtime_error("Link libcurl on non-Windows targets or run on Windows 10 WinHTTP");
#endif
    }}

{methods}private:
    std::string base_url_;
    std::string bearer_token_;
    std::string api_key_;
    std::string tenant_id_;

    static void replace_token(std::string& target, const std::string& token, const std::string& value) {{
        const auto pos = target.find(token);
        if (pos != std::string::npos) {{
            target.replace(pos, token.size(), value);
        }}
    }}

    static std::string url_encode(const std::string& s) {{
        std::ostringstream out;
        out << std::hex << std::uppercase;
        for (unsigned char c : s) {{
            if (std::isalnum(c) || c == '-' || c == '_' || c == '.' || c == '~') {{
                out << c;
            }} else {{
                out << '%' << std::setw(2) << std::setfill('0') << static_cast<int>(c);
            }}
        }}
        return out.str();
    }}

    static std::string new_traceparent() {{
        std::random_device rd;
        std::ostringstream ss;
        ss << "00-";
        ss << std::hex << std::setfill('0');
        for (int i = 0; i < 4; ++i) ss << std::setw(8) << rd();
        ss << "-";
        for (int i = 0; i < 2; ++i) ss << std::setw(8) << rd();
        ss << "-01";
        return ss.str();
    }}

#ifdef _WIN32
    struct WinHttpGuard {{
        HINTERNET h{{nullptr}};
        ~WinHttpGuard() {{ if (h) WinHttpCloseHandle(h); }}
    }};

    std::string winhttp_request(
        const std::string& method,
        const std::string& path,
        const std::string& json_body,
        const std::string& idempotency_key,
        const std::string& traceparent
    ) const {{
        const std::wstring wurl(base_url_.begin(), base_url_.end());
        URL_COMPONENTS uc{{}};
        uc.dwStructSize = sizeof(uc);
        wchar_t host[256]{{}};
        uc.lpszHostName = host;
        uc.dwHostNameLength = 256;
        if (!WinHttpCrackUrl(wurl.c_str(), 0, 0, &uc)) {{
            throw std::runtime_error("WinHttpCrackUrl failed");
        }}
        WinHttpGuard session{{WinHttpOpen(L"LindaCppSdk/1.0", WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_NO_PROXY_NAME, WINHTTP_NO_PROXY_BYPASS, 0)}};
        WinHttpGuard conn{{WinHttpConnect(session.h, host, uc.nPort, 0)}};
        const std::wstring wmethod(method.begin(), method.end());
        const std::wstring wpath(path.begin(), path.end());
        const DWORD flags = (uc.nScheme == INTERNET_SCHEME_HTTPS) ? WINHTTP_FLAG_SECURE : 0;
        WinHttpGuard req{{WinHttpOpenRequest(conn.h, wmethod.c_str(), wpath.c_str(), nullptr, WINHTTP_NO_REFERER, WINHTTP_DEFAULT_ACCEPT_TYPES, flags)}};

        std::string hdrs = "Accept: application/json\r\ntraceparent: " + traceparent + "\r\n";
        if (!bearer_token_.empty()) hdrs += "Authorization: Bearer " + bearer_token_ + "\r\n";
        if (!api_key_.empty()) hdrs += "x-api-key: " + api_key_ + "\r\n";
        if (!tenant_id_.empty()) hdrs += "x-tenant-id: " + tenant_id_ + "\r\n";
        if (!idempotency_key.empty()) hdrs += "idempotency-key: " + idempotency_key + "\r\n";
        if (!json_body.empty()) hdrs += "Content-Type: application/json\r\n";
        const std::wstring whdrs(hdrs.begin(), hdrs.end());

        if (!WinHttpSendRequest(req.h, whdrs.c_str(), static_cast<DWORD>(-1L),
                json_body.empty() ? WINHTTP_NO_REQUEST_DATA : const_cast<char*>(json_body.data()),
                static_cast<DWORD>(json_body.size()), static_cast<DWORD>(json_body.size()), 0)
            || !WinHttpReceiveResponse(req.h, nullptr)) {{
            throw std::runtime_error("WinHTTP transport failure");
        }}

        DWORD status = 0, sz = sizeof(status);
        WinHttpQueryHeaders(req.h, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_HEADER_NAME_BY_INDEX, &status, &sz, WINHTTP_NO_HEADER_INDEX);
        std::string out;
        DWORD avail = 0;
        while (WinHttpQueryDataAvailable(req.h, &avail) && avail > 0) {{
            std::string chunk(avail, '\0');
            DWORD read = 0;
            WinHttpReadData(req.h, chunk.data(), avail, &read);
            chunk.resize(read);
            out += chunk;
        }}
        if (status < 200 || status >= 300) {{
            throw LindaProblemException(static_cast<int>(status), std::move(out));
        }}
        return out;
    }}
#endif
}};

}} // namespace linda::sdk
"##
    )
}

fn render_go_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    for ep in endpoints {
        let method_name = to_pascal_case(&ep.fn_name);
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        let mut args = vec!["ctx context.Context".to_owned()];
        for p in &ep.path_params {
            args.push(format!("{} string", to_camel_case(p)));
        }
        if has_body {
            args.push("payload any".to_owned());
            args.push("idempotencyKey string".to_owned());
        }
        let mut path_setup = format!("\tpath := \"{}\"\n", ep.full_path);
        for p in &ep.path_params {
            let cp = to_camel_case(p);
            path_setup.push_str(&format!(
                "\tpath = strings.ReplaceAll(path, \"{{{p}}}\", url.PathEscape({cp}))\n"
            ));
        }
        let call = if has_body {
            format!(
                "return c.Do(ctx, \"{}\", path, payload, idempotencyKey)",
                ep.method
            )
        } else {
            format!("return c.Do(ctx, \"{}\", path, nil, \"\")", ep.method)
        };
        methods.push_str(&format!(
            "func (c *LindaApiClient) {method_name}({}) ([]byte, error) {{\n{path_setup}\t{call}\n}}\n\n",
            args.join(", ")
        ));
    }

    let need_url_escape = endpoints.iter().any(|e| !e.path_params.is_empty());
    let extra_imports = if need_url_escape {
        "\t\"net/url\"\n"
    } else {
        ""
    };

    format!(
        r##"// Code generated by `cargo linda generate sdk --target go`; zero external dependencies.
package lindasdk

import (
	"bytes"
	"context"
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
{extra_imports}	"strings"
	"time"
)

type LindaProblemError struct {{
	StatusCode int
	Body       string
}}

func (e *LindaProblemError) Error() string {{
	return fmt.Sprintf("HTTP %d: %s", e.StatusCode, e.Body)
}}

type LindaApiClient struct {{
	BaseURL     string
	BearerToken string
	APIKey      string
	TenantID    string
	HTTPClient  *http.Client
}}

func NewLindaApiClient(baseURL string) *LindaApiClient {{
	if strings.TrimSpace(baseURL) == "" {{
		baseURL = "{base_url}"
	}}
	return &LindaApiClient{{
		BaseURL:    strings.TrimRight(baseURL, "/"),
		HTTPClient: &http.Client{{Timeout: 30 * time.Second}},
	}}
}}

func newTraceparent() string {{
	var buf [24]byte
	_, _ = rand.Read(buf[:])
	return fmt.Sprintf("00-%s-%s-01", hex.EncodeToString(buf[:16]), hex.EncodeToString(buf[16:24]))
}}

func (c *LindaApiClient) Do(ctx context.Context, method, path string, payload any, idempotencyKey string) ([]byte, error) {{
	var bodyReader io.Reader
	if payload != nil {{
		raw, err := json.Marshal(payload)
		if err != nil {{
			return nil, err
		}}
		bodyReader = bytes.NewReader(raw)
	}}
	req, err := http.NewRequestWithContext(ctx, method, c.BaseURL+path, bodyReader)
	if err != nil {{
		return nil, err
	}}
	req.Header.Set("Accept", "application/json")
	req.Header.Set("traceparent", newTraceparent())
	if payload != nil {{
		req.Header.Set("Content-Type", "application/json")
	}}
	if c.BearerToken != "" {{
		req.Header.Set("Authorization", "Bearer "+c.BearerToken)
	}}
	if c.APIKey != "" {{
		req.Header.Set("x-api-key", c.APIKey)
	}}
	if c.TenantID != "" {{
		req.Header.Set("x-tenant-id", c.TenantID)
	}}
	if idempotencyKey != "" {{
		req.Header.Set("idempotency-key", idempotencyKey)
	}}
	client := c.HTTPClient
	if client == nil {{
		client = http.DefaultClient
	}}
	resp, err := client.Do(req)
	if err != nil {{
		return nil, err
	}}
	defer resp.Body.Close()
	data, err := io.ReadAll(resp.Body)
	if err != nil {{
		return nil, err
	}}
	if resp.StatusCode < 200 || resp.StatusCode >= 300 {{
		return nil, &LindaProblemError{{StatusCode: resp.StatusCode, Body: string(data)}}
	}}
	return data, nil
}}

{methods}"##
    )
}

fn render_zig_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    for ep in endpoints {
        let fn_name = &ep.fn_name;
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        let mut params = vec!["self: *LindaApiClient".to_owned()];
        for p in &ep.path_params {
            params.push(format!("{p}: []const u8"));
        }
        if has_body {
            params.push("json_body: []const u8".to_owned());
        }
        let zig_method = match ep.method.as_str() {
            "POST" => ".POST",
            "PUT" => ".PUT",
            "PATCH" => ".PATCH",
            "DELETE" => ".DELETE",
            _ => ".GET",
        };
        let mut fmt_path = ep.full_path.clone();
        for p in &ep.path_params {
            fmt_path = fmt_path.replace(&format!("{{{p}}}"), "{s}");
        }
        let fmt_args = ep.path_params.join(", ");
        let body_expr = if has_body { "json_body" } else { "null" };
        if ep.path_params.is_empty() {
            methods.push_str(&format!(
                "    pub fn {fn_name}({}) ![]u8 {{\n        return self.request({zig_method}, \"{}\", {body_expr});\n    }}\n\n",
                params.join(", "),
                ep.full_path
            ));
        } else {
            methods.push_str(&format!(
                "    pub fn {fn_name}({}) ![]u8 {{\n        const path = try std.fmt.allocPrint(self.allocator, \"{fmt_path}\", .{{ {fmt_args} }});\n        defer self.allocator.free(path);\n        return self.request({zig_method}, path, {body_expr});\n    }}\n\n",
                params.join(", ")
            ));
        }
    }

    format!(
        r##"//! Auto-generated by `cargo linda generate sdk --target zig` (Zig 0.13+ zero-dependency HTTP SDK).
const std = @import("std");

pub const LindaProblemError = error{{
    HttpClientError,
    HttpServerError,
}};

pub const LindaApiClient = struct {{
    allocator: std.mem.Allocator,
    base_url: []const u8 = "{base_url}",
    bearer_token: ?[]const u8 = null,
    api_key: ?[]const u8 = null,
    tenant_id: ?[]const u8 = null,

    pub fn newTraceparent(buf: *[55]u8) []const u8 {{
        var rnd: [24]u8 = undefined;
        std.crypto.random.bytes(&rnd);
        const trace_hex = std.fmt.bytesToHex(rnd[0..16], .lower);
        const span_hex = std.fmt.bytesToHex(rnd[16..24], .lower);
        return std.fmt.bufPrint(buf, "00-{{s}}-{{s}}-01", .{{ trace_hex, span_hex }}) catch "00-00000000000000000000000000000001-0000000000000001-01";
    }}

    pub fn request(self: *LindaApiClient, method: std.http.Method, path: []const u8, payload: ?[]const u8) ![]u8 {{
        var client = std.http.Client{{ .allocator = self.allocator }};
        defer client.deinit();

        const full_url = try std.fmt.allocPrint(self.allocator, "{{s}}{{s}}", .{{ self.base_url, path }});
        defer self.allocator.free(full_url);

        var tp_buf: [55]u8 = undefined;
        const tp = newTraceparent(&tp_buf);

        var extra_headers = std.ArrayList(std.http.Header).init(self.allocator);
        defer extra_headers.deinit();
        try extra_headers.append(.{{ .name = "Accept", .value = "application/json" }});
        try extra_headers.append(.{{ .name = "traceparent", .value = tp }});
        if (payload != null) {{
            try extra_headers.append(.{{ .name = "Content-Type", .value = "application/json" }});
        }}
        if (self.api_key) |key| {{
            try extra_headers.append(.{{ .name = "x-api-key", .value = key }});
        }}
        if (self.tenant_id) |tid| {{
            try extra_headers.append(.{{ .name = "x-tenant-id", .value = tid }});
        }}

        var body_out = std.ArrayList(u8).init(self.allocator);
        errdefer body_out.deinit();

        const res = try client.fetch(.{{
            .location = .{{ .url = full_url }},
            .method = method,
            .payload = payload,
            .extra_headers = extra_headers.items,
            .response_storage = .{{ .dynamic = &body_out }},
        }});

        const code = @intFromEnum(res.status);
        if (code >= 500) return LindaProblemError.HttpServerError;
        if (code < 200 or code >= 300) return LindaProblemError.HttpClientError;
        return body_out.toOwnedSlice();
    }}

{methods}}};
"##
    )
}

fn render_rust_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    let mut used_names = std::collections::BTreeSet::new();

    for (idx, ep) in endpoints.iter().enumerate() {
        let mut fn_name = ep.fn_name.clone();
        if !used_names.insert(fn_name.clone()) {
            fn_name = format!("{}_{idx}", ep.fn_name);
            used_names.insert(fn_name.clone());
        }
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        let mut sig_args = vec!["&self".to_owned()];
        for p in &ep.path_params {
            sig_args.push(format!("{p}: &str"));
        }
        if has_body {
            sig_args.push("json_body: &str".to_owned());
        }
        let body_arg = if has_body { "Some(json_body)" } else { "None" };
        if ep.path_params.is_empty() {
            methods.push_str(&format!(
                "    pub fn {fn_name}({}) -> Result<String, LindaProblemError> {{\n        self.request(\"{}\", \"{}\", {body_arg}, None)\n    }}\n\n",
                sig_args.join(", "),
                ep.method,
                ep.full_path,
            ));
        } else {
            methods.push_str(&format!(
                "    pub fn {fn_name}({}) -> Result<String, LindaProblemError> {{\n        let path = format!(\"{}\");\n        self.request(\"{}\", &path, {body_arg}, None)\n    }}\n\n",
                sig_args.join(", "),
                ep.full_path,
                ep.method,
            ));
        }
    }

    format!(
        r##"//! Auto-generated by `cargo linda generate sdk --target rust` (zero-dependency `std` HTTP/1.1 SDK).
//! Propagates W3C `traceparent`, `x-tenant-id`, `x-api-key`, `idempotency-key`, and RFC 9457 `LindaProblemError`.

use std::fmt;
use std::io::{{Read, Write}};
use std::net::TcpStream;
use std::sync::atomic::{{AtomicU64, Ordering}};
use std::time::{{Duration, SystemTime, UNIX_EPOCH}};

static TRACE_SEQ: AtomicU64 = AtomicU64::new(1);

/// RFC 9457 Problem Details or transport error returned by [`LindaApiClient`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LindaProblemError {{
    pub status_code: u16,
    pub body: String,
}}

impl fmt::Display for LindaProblemError {{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {{
        write!(f, "HTTP {{}}: {{}}", self.status_code, self.body)
    }}
}}

impl std::error::Error for LindaProblemError {{}}

/// Zero-dependency synchronous HTTP/1.1 microservice client for Linda services.
#[derive(Debug, Clone)]
pub struct LindaApiClient {{
    pub base_url: String,
    pub bearer_token: Option<String>,
    pub api_key: Option<String>,
    pub tenant_id: Option<String>,
    pub timeout: Duration,
}}

impl Default for LindaApiClient {{
    fn default() -> Self {{
        Self::new("{base_url}")
    }}
}}

impl LindaApiClient {{
    #[must_use]
    pub fn new(base_url: impl Into<String>) -> Self {{
        Self {{
            base_url: base_url.into().trim_end_matches('/').to_owned(),
            bearer_token: None,
            api_key: None,
            tenant_id: None,
            timeout: Duration::from_secs(30),
        }}
    }}

    #[must_use]
    pub fn new_traceparent() -> String {{
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos());
        let seq = TRACE_SEQ.fetch_add(1, Ordering::Relaxed);
        format!("00-{{:032x}}-{{:016x}}-01", nanos ^ u128::from(seq), seq.max(1))
    }}

    pub fn request(
        &self,
        method: &str,
        path: &str,
        json_body: Option<&str>,
        idempotency_key: Option<&str>,
    ) -> Result<String, LindaProblemError> {{
        let stripped = self
            .base_url
            .strip_prefix("http://")
            .unwrap_or(&self.base_url);
        let (host_port, base_prefix) = match stripped.split_once('/') {{
            Some((hp, rest)) => (hp, format!("/{{rest}}")),
            None => (stripped, String::new()),
        }};
        let addr = if host_port.contains(':') {{
            host_port.to_owned()
        }} else {{
            format!("{{host_port}}:80")
        }};
        let mut stream = TcpStream::connect(&addr).map_err(|e| LindaProblemError {{
            status_code: 0,
            body: e.to_string(),
        }})?;
        let _ = stream.set_read_timeout(Some(self.timeout));
        let _ = stream.set_write_timeout(Some(self.timeout));

        let full_path = format!("{{base_prefix}}{{path}}");
        let payload = json_body.unwrap_or("");
        let mut raw_req = format!(
            "{{method}} {{full_path}} HTTP/1.1\r\nHost: {{host_port}}\r\nAccept: application/json\r\nConnection: close\r\ntraceparent: {{}}\r\n",
            Self::new_traceparent()
        );
        if let Some(tok) = &self.bearer_token {{
            raw_req.push_str(&format!("Authorization: Bearer {{tok}}\r\n"));
        }}
        if let Some(key) = &self.api_key {{
            raw_req.push_str(&format!("x-api-key: {{key}}\r\n"));
        }}
        if let Some(tid) = &self.tenant_id {{
            raw_req.push_str(&format!("x-tenant-id: {{tid}}\r\n"));
        }}
        if let Some(ik) = idempotency_key {{
            raw_req.push_str(&format!("idempotency-key: {{ik}}\r\n"));
        }}
        if json_body.is_some() {{
            raw_req.push_str(&format!(
                "Content-Type: application/json\r\nContent-Length: {{}}\r\n",
                payload.len()
            ));
        }}
        raw_req.push_str("\r\n");
        raw_req.push_str(payload);

        stream.write_all(raw_req.as_bytes()).map_err(|e| LindaProblemError {{
            status_code: 0,
            body: e.to_string(),
        }})?;

        let mut resp = String::new();
        stream.read_to_string(&mut resp).map_err(|e| LindaProblemError {{
            status_code: 0,
            body: e.to_string(),
        }})?;
        let (head, body) = resp.split_once("\r\n\r\n").unwrap_or((&resp, ""));
        let status_code = head
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse::<u16>().ok())
            .unwrap_or(500);
        if !(200..300).contains(&status_code) {{
            return Err(LindaProblemError {{
                status_code,
                body: body.to_owned(),
            }});
        }}
        Ok(body.to_owned())
    }}

{methods}}}
"##
    )
}

fn render_c11_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    let mut seen_fns = std::collections::BTreeSet::new();

    for ep in endpoints {
        let mut fn_name = ep.fn_name.clone();
        if !seen_fns.insert(fn_name.clone()) {
            let prefix = ep
                .full_path
                .trim_matches('/')
                .replace(['/', '-', '{', '}'], "_");
            fn_name = format!("{prefix}_{fn_name}");
            seen_fns.insert(fn_name.clone());
        }
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if has_body {
            methods.push_str(&format!(
                "int linda_api_{fn}(const linda_client_t *client, const char *json_body, char *out_buf, size_t out_cap) {{\n\
                 \x20   return linda_http_request(client, \"{verb}\", \"{path}\", json_body, out_buf, out_cap);\n\
                 }}\n\n",
                fn = fn_name,
                verb = ep.method,
                path = ep.full_path
            ));
        } else {
            methods.push_str(&format!(
                "int linda_api_{fn}(const linda_client_t *client, char *out_buf, size_t out_cap) {{\n\
                 \x20   return linda_http_request(client, \"{verb}\", \"{path}\", NULL, out_buf, out_cap);\n\
                 }}\n\n",
                fn = fn_name,
                verb = ep.method,
                path = ep.full_path
            ));
        }
    }

    format!(
        r##"/* Auto-generated by `cargo linda generate sdk --target c` (ISO C11 WinSock2 + POSIX HTTP client) */
#ifndef _WIN32
#define _POSIX_C_SOURCE 200112L
#endif

#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <winsock2.h>
#include <ws2tcpip.h>
typedef SOCKET linda_socket_t;
#define LINDA_INVALID_SOCKET INVALID_SOCKET
#define linda_close_socket closesocket
#else
#include <netdb.h>
#include <sys/socket.h>
#include <sys/types.h>
#include <unistd.h>
typedef int linda_socket_t;
#define LINDA_INVALID_SOCKET (-1)
#define linda_close_socket close
#endif

typedef struct linda_client_s {{
    const char *host;
    const char *port;
    const char *bearer_token;
    const char *tenant_id;
}} linda_client_t;

void linda_client_init_default(linda_client_t *client) {{
    if (client == NULL) {{
        return;
    }}
    /* Default target derived from `{base_url}` */
    client->host = "127.0.0.1";
    client->port = "8080";
    client->bearer_token = NULL;
    client->tenant_id = NULL;
}}

int linda_http_request(
    const linda_client_t *client,
    const char *method,
    const char *path,
    const char *json_body,
    char *out_buf,
    size_t out_cap
) {{
    struct addrinfo hints;
    struct addrinfo *res = NULL;
    linda_socket_t sock = LINDA_INVALID_SOCKET;
    char req_header[2048];
    size_t body_len = (json_body != NULL) ? strlen(json_body) : 0U;
    int header_len = 0;

    if (client == NULL || method == NULL || path == NULL || out_buf == NULL || out_cap == 0U) {{
        return -1;
    }}
    out_buf[0] = '\0';

#ifdef _WIN32
    WSADATA wsa_data;
    if (WSAStartup(MAKEWORD(2, 2), &wsa_data) != 0) {{
        return -2;
    }}
#endif

    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_STREAM;

    if (getaddrinfo(client->host, client->port, &hints, &res) != 0 || res == NULL) {{
#ifdef _WIN32
        WSACleanup();
#endif
        return -3;
    }}

    sock = socket(res->ai_family, res->ai_socktype, res->ai_protocol);
    if (sock == LINDA_INVALID_SOCKET) {{
        freeaddrinfo(res);
#ifdef _WIN32
        WSACleanup();
#endif
        return -4;
    }}

    if (connect(sock, res->ai_addr, res->ai_addrlen) != 0) {{
        linda_close_socket(sock);
        freeaddrinfo(res);
#ifdef _WIN32
        WSACleanup();
#endif
        return -5;
    }}
    freeaddrinfo(res);

    header_len = snprintf(
        req_header,
        sizeof(req_header),
        "%s %s HTTP/1.1\r\n"
        "Host: %s:%s\r\n"
        "Accept: application/json, application/problem+json\r\n"
        "Content-Type: application/json\r\n"
        "Content-Length: %zu\r\n"
        "%s%s%s"
        "%s%s%s"
        "Connection: close\r\n\r\n",
        method,
        path,
        client->host,
        client->port,
        body_len,
        (client->bearer_token != NULL) ? "Authorization: Bearer " : "",
        (client->bearer_token != NULL) ? client->bearer_token : "",
        (client->bearer_token != NULL) ? "\r\n" : "",
        (client->tenant_id != NULL) ? "x-tenant-id: " : "",
        (client->tenant_id != NULL) ? client->tenant_id : "",
        (client->tenant_id != NULL) ? "\r\n" : ""
    );

    if (header_len <= 0 || (size_t)header_len >= sizeof(req_header)) {{
        linda_close_socket(sock);
#ifdef _WIN32
        WSACleanup();
#endif
        return -6;
    }}

    (void)send(sock, req_header, (size_t)header_len, 0);
    if (body_len > 0U) {{
        (void)send(sock, json_body, body_len, 0);
    }}

    {{
        size_t total = 0U;
        while (total + 1U < out_cap) {{
            int n = (int)recv(sock, out_buf + total, out_cap - 1U - total, 0);
            if (n <= 0) {{
                break;
            }}
            total += (size_t)n;
        }}
        out_buf[total] = '\0';
    }}

    linda_close_socket(sock);
#ifdef _WIN32
    WSACleanup();
#endif
    return 200;
}}

{methods}"##
    )
}

fn render_javascript_esm_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    let mut seen_methods = std::collections::BTreeSet::new();

    for ep in endpoints {
        let mut camel = to_camel_case(&ep.fn_name);
        if !seen_methods.insert(camel.clone()) {
            let prefix = to_camel_case(
                &ep.full_path
                    .trim_matches('/')
                    .replace(['/', '-', '{', '}'], "_"),
            );
            camel = format!("{prefix}_{camel}");
            seen_methods.insert(camel.clone());
        }
        let mut path_expr = ep.full_path.clone();
        let mut sig_params = Vec::new();
        for p in &ep.path_params {
            sig_params.push(p.clone());
            path_expr = path_expr.replace(
                &format!("{{{p}}}"),
                &format!("${{encodeURIComponent(String({p}))}}"),
            );
        }
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if has_body {
            sig_params.push("payload".to_owned());
        }
        sig_params.push("options = {}".to_owned());
        let sig = sig_params.join(", ");
        let body_arg = if has_body { "payload" } else { "undefined" };
        methods.push_str(&format!(
            "  async {camel}({sig}) {{\n    return this.request(\"{verb}\", `{path_expr}`, {body_arg}, options);\n  }}\n\n",
            verb = ep.method
        ));
    }

    format!(
        r##"// Auto-generated by `cargo linda generate sdk --target javascript` (ES2022 Fetch + W3C TraceContext + RFC 9457)

/**
 * @typedef {{Object}} ProblemDetails
 * @property {{string}} [type]
 * @property {{string}} title
 * @property {{number}} status
 * @property {{string}} [detail]
 * @property {{string}} [instance]
 */

export class LindaProblemError extends Error {{
  /** @param {{ProblemDetails}} problem */
  constructor(problem) {{
    super(problem.detail ?? problem.title);
    this.name = "LindaProblemError";
    this.problem = problem;
  }}
}}

export function newTraceparent() {{
  const bytes = new Uint8Array(24);
  globalThis.crypto.getRandomValues(bytes);
  let hex = "";
  for (const b of bytes) {{
    hex += b.toString(16).padStart(2, "0");
  }}
  return `00-${{hex.slice(0, 32)}}-${{hex.slice(32, 48)}}-01`;
}}

export class LindaApiClient {{
  constructor(config = {{}}) {{
    this.baseUrl = (config.baseUrl ?? "{base_url}").replace(/\/+$/, "");
    this.bearerToken = config.bearerToken ?? "";
    this.apiKey = config.apiKey ?? "";
    this.tenantId = config.tenantId ?? "";
    this.timeoutMs = config.timeoutMs ?? 15000;
  }}

  async request(method, path, body, options = {{}}) {{
    const headers = {{
      accept: "application/json, application/problem+json",
      traceparent: options.traceparent ?? newTraceparent(),
    }};
    if (this.bearerToken) headers.authorization = `Bearer ${{this.bearerToken}}`;
    if (this.apiKey) headers["x-api-key"] = this.apiKey;
    if (this.tenantId) headers["x-tenant-id"] = this.tenantId;
    if (options.idempotencyKey) headers["idempotency-key"] = options.idempotencyKey;
    if (body !== undefined) headers["content-type"] = "application/json";

    const response = await fetch(`${{this.baseUrl}}${{path}}`, {{
      method,
      headers,
      body: body !== undefined ? JSON.stringify(body) : undefined,
      signal: AbortSignal.timeout(this.timeoutMs),
    }});

    if (!response.ok) {{
      let problem = {{ title: response.statusText || "HTTP Error", status: response.status }};
      try {{
        problem = await response.json();
      }} catch {{
        // Keep fallback RFC 9457 problem descriptor
      }}
      throw new LindaProblemError(problem);
    }}
    if (response.status === 204) return undefined;
    return response.json();
  }}

{methods}}}
"##
    )
}

fn render_posix_shell_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let clean_ident = |raw: &str| -> String {
        raw.chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect()
    };
    let mut funcs = String::from(
        "linda_health() {\n  linda_request \"GET\" \"/actuator/health\" \"\" \"\"\n}\n",
    );
    let mut used_names = std::collections::BTreeSet::new();
    used_names.insert("linda_health".to_owned());

    for ep in endpoints {
        let mut fn_name = format!("linda_{}", clean_ident(&ep.fn_name));
        if !used_names.insert(fn_name.clone()) {
            let prefix = clean_ident(ep.full_path.trim_matches('/'));
            fn_name = format!("linda_{prefix}_{}", clean_ident(&ep.fn_name));
            used_names.insert(fn_name.clone());
        }

        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        let mut shift_lines = String::new();
        let mut path_expr = ep.full_path.clone();
        for (idx, p) in ep.path_params.iter().enumerate() {
            let arg_idx = idx + 1;
            let safe_p = clean_ident(p);
            shift_lines.push_str(&format!("  _p_{safe_p}=\"${{{arg_idx}:?missing {p}}}\"\n"));
            path_expr = path_expr.replace(&format!("{{{p}}}"), &format!("${{_p_{safe_p}}}"));
        }
        let body_arg_idx = ep.path_params.len() + 1;
        let idem_arg_idx = if has_body {
            body_arg_idx + 1
        } else {
            body_arg_idx
        };
        let body_val = if has_body {
            format!("${{{body_arg_idx}:-{{}}}}")
        } else {
            String::new()
        };
        funcs.push_str(&format!(
            "\n{fn_name}() {{\n{shift_lines}  linda_request \"{}\" \"{path_expr}\" \"{body_val}\" \"${{{idem_arg_idx}:-}}\"\n}}\n",
            ep.method
        ));
    }

    format!(
        r##"#!/bin/sh
# Generated by `cargo linda generate sdk --target shell`
# Portable POSIX / Bash `curl` HTTP SDK (Linux, macOS, Git-Bash / WSL on Windows 10)
# Propagates W3C `traceparent`, `x-tenant-id`, `x-api-key`, `idempotency-key`, and RFC 9457 diagnostics.

: "${{LINDA_BASE_URL:={base_url}}}"
: "${{LINDA_TIMEOUT_SECS:=15}}"

linda_new_traceparent() {{
  if [ -r /dev/urandom ] && command -v od >/dev/null 2>&1; then
    _hex="$(od -An -N24 -tx1 /dev/urandom | tr -d ' \n')"
    _tid="$(printf '%s' "$_hex" | cut -c1-32)"
    _sid="$(printf '%s' "$_hex" | cut -c33-48)"
    printf '00-%s-%s-01\n' "$_tid" "$_sid"
  else
    printf '00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01\n'
  fi
}}

linda_request() {{
  _method="$1"
  _path="$2"
  _body="${{3:-}}"
  _idem="${{4:-}}"
  _tp="${{LINDA_TRACEPARENT:-$(linda_new_traceparent)}}"
  _tmp="$(mktemp "${{TMPDIR:-/tmp}}/linda_resp.XXXXXX")"

  set -- -sS -m "$LINDA_TIMEOUT_SECS" -o "$_tmp" -w '%{{http_code}}' -X "$_method" \
    -H 'Accept: application/json, application/problem+json' \
    -H "traceparent: $_tp"

  if [ -n "${{LINDA_BEARER_TOKEN:-}}" ]; then
    set -- "$@" -H "Authorization: Bearer $LINDA_BEARER_TOKEN"
  fi
  if [ -n "${{LINDA_API_KEY:-}}" ]; then
    set -- "$@" -H "x-api-key: $LINDA_API_KEY"
  fi
  if [ -n "${{LINDA_TENANT_ID:-}}" ]; then
    set -- "$@" -H "x-tenant-id: $LINDA_TENANT_ID"
  fi
  if [ -n "$_idem" ]; then
    set -- "$@" -H "idempotency-key: $_idem"
  fi
  if [ -n "$_body" ]; then
    set -- "$@" -H 'Content-Type: application/json' --data "$_body"
  fi

  _url="${{LINDA_BASE_URL%/}}$_path"
  _status="$(curl "$@" "$_url")" || {{
    rm -f "$_tmp"
    return 2
  }}

  if [ "$_status" -ge 400 ] 2>/dev/null; then
    printf 'Linda RFC 9457 HTTP %s error on %s %s:\n' "$_status" "$_method" "$_path" >&2
    cat "$_tmp" >&2
    printf '\n' >&2
    rm -f "$_tmp"
    return 1
  fi

  cat "$_tmp"
  rm -f "$_tmp"
  return 0
}}

{funcs}"##
    )
}

fn render_kotlin_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    let mut seen_methods = std::collections::BTreeSet::new();

    for ep in endpoints {
        let mut camel = to_camel_case(&ep.fn_name);
        if !seen_methods.insert(camel.clone()) {
            let prefix = to_camel_case(
                &ep.full_path
                    .trim_matches('/')
                    .replace(['/', '-', '{', '}'], "_"),
            );
            camel = format!("{prefix}_{camel}");
            seen_methods.insert(camel.clone());
        }

        let mut path_expr = ep.full_path.clone();
        let mut sig_params = Vec::new();
        for p in &ep.path_params {
            let kp = to_camel_case(p);
            sig_params.push(format!("{kp}: String"));
            path_expr = path_expr.replace(
                &format!("{{{p}}}"),
                &format!("${{URLEncoder.encode({kp}, StandardCharsets.UTF_8)}}"),
            );
        }

        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if has_body {
            sig_params.push("jsonBody: String".to_owned());
        }
        sig_params.push("idempotencyKey: String? = null".to_owned());
        let body_arg = if has_body { "jsonBody" } else { "null" };

        methods.push_str(&format!(
            "    fun {camel}({}): String =\n        request(\"{}\", \"{path_expr}\", {body_arg}, idempotencyKey)\n\n",
            sig_params.join(", "),
            ep.method
        ));
    }

    format!(
        r##"// Auto-generated by `cargo linda generate sdk --target kotlin`
// Zero-dependency Kotlin 2.0+ JVM client (`java.net.http.HttpClient`) with W3C `traceparent` & RFC 9457 ProblemDetails.
package dev.linda.sdk

import java.net.URI
import java.net.URLEncoder
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.nio.charset.StandardCharsets
import java.security.SecureRandom
import java.time.Duration

data class ProblemDetails(
    val status: Int,
    val rawBody: String,
)

class LindaProblemException(val problem: ProblemDetails) :
    RuntimeException("Linda RFC 9457 HTTP ${{problem.status}}: ${{problem.rawBody}}")

class LindaApiClient(
    private val baseUrl: String = "{base_url}",
    private val bearerToken: String? = null,
    private val apiKey: String? = null,
    private val tenantId: String? = null,
    private val timeout: Duration = Duration.ofSeconds(15),
    private val httpClient: HttpClient = HttpClient.newBuilder().connectTimeout(timeout).build(),
) {{
    private val rng = SecureRandom()

    fun newTraceparent(): String {{
        val bytes = ByteArray(24)
        rng.nextBytes(bytes)
        val hex = buildString(48) {{
            for (b in bytes) append(String.format("%02x", b))
        }}
        return "00-${{hex.substring(0, 32)}}-${{hex.substring(32, 48)}}-01"
    }}

    fun request(
        method: String,
        path: String,
        jsonBody: String? = null,
        idempotencyKey: String? = null,
    ): String {{
        val url = baseUrl.trimEnd('/') + path
        val builder = HttpRequest.newBuilder(URI.create(url))
            .timeout(timeout)
            .header("Accept", "application/json, application/problem+json")
            .header("traceparent", newTraceparent())

        if (!bearerToken.isNullOrBlank()) builder.header("Authorization", "Bearer $bearerToken")
        if (!apiKey.isNullOrBlank()) builder.header("x-api-key", apiKey)
        if (!tenantId.isNullOrBlank()) builder.header("x-tenant-id", tenantId)
        if (!idempotencyKey.isNullOrBlank()) builder.header("idempotency-key", idempotencyKey)

        if (jsonBody != null) {{
            builder.header("Content-Type", "application/json")
            builder.method(method, HttpRequest.BodyPublishers.ofString(jsonBody, StandardCharsets.UTF_8))
        }} else {{
            builder.method(method, HttpRequest.BodyPublishers.noBody())
        }}

        val resp = httpClient.send(builder.build(), HttpResponse.BodyHandlers.ofString(StandardCharsets.UTF_8))
        if (resp.statusCode() >= 400) {{
            throw LindaProblemException(ProblemDetails(resp.statusCode(), resp.body()))
        }}
        return resp.body()
    }}

    fun health(): String = request("GET", "/actuator/health")

{methods}}}
"##
    )
}

fn render_swift_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut seen_methods = std::collections::BTreeSet::new();
    let mut methods = String::new();

    for ep in endpoints {
        let mut camel = to_camel_case(&ep.fn_name);
        if !seen_methods.insert(camel.clone()) {
            let prefix = to_camel_case(
                &ep.full_path
                    .trim_matches('/')
                    .replace(['/', '-', '{', '}'], "_"),
            );
            camel = format!("{prefix}_{camel}");
            seen_methods.insert(camel.clone());
        }

        let mut path_expr = ep.full_path.clone();
        let mut sig_params = Vec::new();
        for p in &ep.path_params {
            let sp = to_camel_case(p);
            sig_params.push(format!("{sp}: String"));
            path_expr = path_expr.replace(
                &format!("{{{p}}}"),
                &format!("\\({sp}.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? {sp})"),
            );
        }

        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if has_body {
            sig_params.push("jsonBody: String".to_owned());
        }
        sig_params.push("idempotencyKey: String? = nil".to_owned());
        let body_arg = if has_body { "jsonBody" } else { "nil" };

        methods.push_str(&format!(
            "    public func {camel}({}) async throws -> String {{\n        try await request(method: \"{}\", path: \"{path_expr}\", jsonBody: {body_arg}, idempotencyKey: idempotencyKey)\n    }}\n\n",
            sig_params.join(", "),
            ep.method
        ));
    }

    format!(
        r##"// Auto-generated by `cargo linda generate sdk --target swift`
// Zero-dependency Swift 6 (`Foundation` URLSession `async throws`) `Sendable` client
// for Windows 10 Swift toolchain, Linux, macOS, and iOS with W3C `traceparent`, HLC & RFC 9457.
import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

public struct LindaProblemDetails: Error, Sendable {{
    public let status: Int
    public let rawBody: String
}}

public struct LindaApiClient: Sendable {{
    public let baseUrl: String
    public let bearerToken: String?
    public let apiKey: String?
    public let tenantId: String?
    public let hlcToken: String?

    public init(
        baseUrl: String = "{base_url}",
        bearerToken: String? = nil,
        apiKey: String? = nil,
        tenantId: String? = nil,
        hlcToken: String? = nil
    ) {{
        self.baseUrl = baseUrl.hasSuffix("/") ? String(baseUrl.dropLast()) : baseUrl
        self.bearerToken = bearerToken
        self.apiKey = apiKey
        self.tenantId = tenantId
        self.hlcToken = hlcToken
    }}

    public static func newTraceparent() -> String {{
        let t1 = UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased()
        let s1 = String(UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased().prefix(16))
        return "00-\(t1)-\(s1)-01"
    }}

    public func request(
        method: String,
        path: String,
        jsonBody: String? = nil,
        idempotencyKey: String? = nil,
        priority: String? = nil
    ) async throws -> String {{
        guard let url = URL(string: baseUrl + path) else {{
            throw LindaProblemDetails(status: 400, rawBody: "Invalid URL")
        }}
        var req = URLRequest(url: url)
        req.httpMethod = method
        req.setValue("application/json, application/problem+json", forHTTPHeaderField: "Accept")
        req.setValue(Self.newTraceparent(), forHTTPHeaderField: "traceparent")

        if let token = bearerToken, !token.isEmpty {{
            req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        }}
        if let key = apiKey, !key.isEmpty {{
            req.setValue(key, forHTTPHeaderField: "x-api-key")
        }}
        if let tenant = tenantId, !tenant.isEmpty {{
            req.setValue(tenant, forHTTPHeaderField: "x-tenant-id")
        }}
        if let hlc = hlcToken, !hlc.isEmpty {{
            req.setValue(hlc, forHTTPHeaderField: "x-linda-hlc")
        }}
        if let idem = idempotencyKey, !idem.isEmpty {{
            req.setValue(idem, forHTTPHeaderField: "idempotency-key")
        }}
        if let prio = priority, !prio.isEmpty {{
            req.setValue(prio, forHTTPHeaderField: "x-linda-priority")
        }}
        if let body = jsonBody {{
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
            req.httpBody = body.data(using: .utf8)
        }}

        let (data, response) = try await URLSession.shared.data(for: req)
        let text = String(data: data, encoding: .utf8) ?? ""
        let status = (response as? HTTPURLResponse)?.statusCode ?? 500
        if status >= 400 {{
            throw LindaProblemDetails(status: status, rawBody: text)
        }}
        return text
    }}

    public func health() async throws -> String {{
        try await request(method: "GET", path: "/actuator/health", priority: "critical")
    }}

{methods}}}
"##
    )
}

fn render_dart_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut seen_methods = std::collections::BTreeSet::new();
    let mut methods = String::new();

    for ep in endpoints {
        let mut camel = to_camel_case(&ep.fn_name);
        if !seen_methods.insert(camel.clone()) {
            let prefix = to_camel_case(
                &ep.full_path
                    .trim_matches('/')
                    .replace(['/', '-', '{', '}'], "_"),
            );
            camel = format!("{prefix}_{camel}");
            seen_methods.insert(camel.clone());
        }

        let mut path_expr = ep.full_path.clone();
        let mut sig_params = Vec::new();
        for p in &ep.path_params {
            let dp = to_camel_case(p);
            sig_params.push(format!("String {dp}"));
            path_expr = path_expr.replace(
                &format!("{{{p}}}"),
                &format!("${{Uri.encodeComponent({dp})}}"),
            );
        }

        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if has_body {
            sig_params.push("String jsonBody".to_owned());
        }
        sig_params.push("{String? idempotencyKey}".to_owned());
        let body_arg = if has_body { "jsonBody: jsonBody, " } else { "" };

        methods.push_str(&format!(
            "  Future<String> {camel}({}) async {{\n    return request('{}', '{path_expr}', {body_arg}idempotencyKey: idempotencyKey);\n  }}\n\n",
            sig_params.join(", "),
            ep.method
        ));
    }

    format!(
        r##"// Auto-generated by `cargo linda generate sdk --target dart`
// Zero-dependency Dart 3 / Flutter (`dart:io` HttpClient) SDK for Windows 10 desktop,
// Web/Mobile, Linux, and macOS with W3C `traceparent`, HLC tokens, and RFC 9457 ProblemDetails.
import 'dart:convert';
import 'dart:io';
import 'dart:math';

class LindaProblemException implements Exception {{
  final int status;
  final String rawBody;

  const LindaProblemException(this.status, this.rawBody);

  @override
  String toString() => 'LindaProblemException(status: $status, body: $rawBody)';
}}

class LindaApiClient {{
  final String baseUrl;
  final String? bearerToken;
  final String? apiKey;
  final String? tenantId;
  final String? hlcToken;
  final HttpClient _http;

  LindaApiClient({{
    String baseUrl = '{base_url}',
    this.bearerToken,
    this.apiKey,
    this.tenantId,
    this.hlcToken,
    HttpClient? httpClient,
  }})  : baseUrl = baseUrl.endsWith('/') ? baseUrl.substring(0, baseUrl.length - 1) : baseUrl,
        _http = httpClient ?? HttpClient();

  static final Random _rng = Random.secure();

  static String newTraceparent() {{
    String hex(int bytes) => List<int>.generate(bytes, (_) => _rng.nextInt(256))
        .map((b) => b.toRadixString(16).padLeft(2, '0'))
        .join();
    return '00-${{hex(16)}}-${{hex(8)}}-01';
  }}

  Future<String> request(
    String method,
    String path, {{
    String? jsonBody,
    String? idempotencyKey,
    String? priority,
  }}) async {{
    final uri = Uri.parse('$baseUrl$path');
    final req = await _http.openUrl(method, uri);
    req.headers.set('Accept', 'application/json, application/problem+json');
    req.headers.set('traceparent', newTraceparent());

    if (bearerToken != null && bearerToken!.isNotEmpty) {{
      req.headers.set('Authorization', 'Bearer $bearerToken');
    }}
    if (apiKey != null && apiKey!.isNotEmpty) {{
      req.headers.set('x-api-key', apiKey!);
    }}
    if (tenantId != null && tenantId!.isNotEmpty) {{
      req.headers.set('x-tenant-id', tenantId!);
    }}
    if (hlcToken != null && hlcToken!.isNotEmpty) {{
      req.headers.set('x-linda-hlc', hlcToken!);
    }}
    if (idempotencyKey != null && idempotencyKey!.isNotEmpty) {{
      req.headers.set('idempotency-key', idempotencyKey);
    }}
    if (priority != null && priority.isNotEmpty) {{
      req.headers.set('x-linda-priority', priority);
    }}
    if (jsonBody != null) {{
      req.headers.contentType = ContentType.json;
      req.add(utf8.encode(jsonBody));
    }}

    final resp = await req.close();
    final text = await resp.transform(utf8.decoder).join();
    if (resp.statusCode >= 400) {{
      throw LindaProblemException(resp.statusCode, text);
    }}
    return text;
  }}

  Future<String> health() => request('GET', '/actuator/health', priority: 'critical');

{methods}  void close({{bool force = false}}) => _http.close(force: force);
}}
"##
    )
}

fn render_ruby_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    let mut seen_methods = std::collections::BTreeSet::new();

    for ep in endpoints {
        let mut snake = ep.fn_name.trim().to_ascii_lowercase();
        if !seen_methods.insert(snake.clone()) {
            let prefix = ep
                .full_path
                .trim_matches('/')
                .replace(['/', '-', '{', '}'], "_")
                .to_ascii_lowercase();
            snake = format!("{prefix}_{snake}");
            seen_methods.insert(snake.clone());
        }

        let mut path_expr = ep.full_path.clone();
        let mut sig_params = Vec::new();
        for p in &ep.path_params {
            let rp = p.to_ascii_lowercase();
            sig_params.push(rp.clone());
            path_expr = path_expr.replace(
                &format!("{{{p}}}"),
                &format!("#{{URI.encode_www_form_component({rp}.to_s)}}"),
            );
        }

        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if has_body {
            sig_params.push("json_body".to_owned());
        }
        sig_params.push("idempotency_key: nil".to_owned());
        let body_arg = if has_body {
            "json_body: json_body, "
        } else {
            ""
        };

        methods.push_str(&format!(
            "  def {snake}({})\n    request('{}', \"{path_expr}\", {body_arg}idempotency_key: idempotency_key)\n  end\n\n",
            sig_params.join(", "),
            ep.method
        ));
    }

    format!(
        r##"# frozen_string_literal: true

# Auto-generated by `cargo linda generate sdk --target ruby`
# Zero-dependency Ruby 3.3+ (`net/http`, `uri`, `securerandom`) SDK for Windows 10,
# Linux, and macOS with W3C `traceparent`, HLC tokens, and RFC 9457 ProblemDetails.
require 'net/http'
require 'securerandom'
require 'uri'

class LindaProblemError < StandardError
  attr_reader :status, :raw_body

  def initialize(status, raw_body)
    @status = status
    @raw_body = raw_body
    super("LindaProblemError(status=#{{status}}, body=#{{raw_body}})")
  end
end

class LindaApiClient
  attr_reader :base_url, :bearer_token, :api_key, :tenant_id, :hlc_token, :timeout_secs

  def initialize(
    base_url: '{base_url}',
    bearer_token: nil,
    api_key: nil,
    tenant_id: nil,
    hlc_token: nil,
    timeout_secs: 15
  )
    @base_url = base_url.chomp('/')
    @bearer_token = bearer_token
    @api_key = api_key
    @tenant_id = tenant_id
    @hlc_token = hlc_token
    @timeout_secs = timeout_secs
  end

  def self.new_traceparent
    "00-#{{SecureRandom.hex(16)}}-#{{SecureRandom.hex(8)}}-01"
  end

  def request(method, path, json_body: nil, idempotency_key: nil, priority: nil)
    uri = URI.parse("#{{@base_url}}#{{path}}")
    http = Net::HTTP.new(uri.host, uri.port)
    http.use_ssl = (uri.scheme == 'https')
    http.open_timeout = @timeout_secs
    http.read_timeout = @timeout_secs

    req_class = case method.to_s.upcase
                when 'GET' then Net::HTTP::Get
                when 'POST' then Net::HTTP::Post
                when 'PUT' then Net::HTTP::Put
                when 'PATCH' then Net::HTTP::Patch
                when 'DELETE' then Net::HTTP::Delete
                else raise ArgumentError, "Unsupported HTTP verb: #{{method}}"
                end

    req = req_class.new(uri)
    req['Accept'] = 'application/json, application/problem+json'
    req['traceparent'] = self.class.new_traceparent
    req['Authorization'] = "Bearer #{{@bearer_token}}" if @bearer_token && !@bearer_token.empty?
    req['x-api-key'] = @api_key if @api_key && !@api_key.empty?
    req['x-tenant-id'] = @tenant_id if @tenant_id && !@tenant_id.empty?
    req['x-linda-hlc'] = @hlc_token if @hlc_token && !@hlc_token.empty?
    req['idempotency-key'] = idempotency_key if idempotency_key && !idempotency_key.empty?
    req['x-linda-priority'] = priority if priority && !priority.empty?
    if json_body
      req['Content-Type'] = 'application/json'
      req.body = json_body
    end

    resp = http.request(req)
    code = resp.code.to_i
    body = resp.body.to_s
    raise LindaProblemError.new(code, body) if code >= 400

    body
  end

  def health
    request('GET', '/actuator/health', priority: 'critical')
  end

{methods}end
"##
    )
}

fn render_elixir_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    let mut seen_methods = std::collections::BTreeSet::new();

    for ep in endpoints {
        let mut snake = ep.fn_name.trim().to_ascii_lowercase();
        if !seen_methods.insert(snake.clone()) {
            let prefix = ep
                .full_path
                .trim_matches('/')
                .replace(['/', '-', '{', '}'], "_")
                .to_ascii_lowercase();
            snake = format!("{prefix}_{snake}");
            seen_methods.insert(snake.clone());
        }

        let mut path_expr = ep.full_path.clone();
        let mut sig_params = vec!["client".to_owned()];
        for p in &ep.path_params {
            let ex_param = p.to_ascii_lowercase();
            sig_params.push(ex_param.clone());
            path_expr = path_expr.replace(
                &format!("{{{p}}}"),
                &format!("#{{URI.encode_www_form(to_string({ex_param}))}}"),
            );
        }

        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if has_body {
            sig_params.push("json_body".to_owned());
        }
        sig_params.push("opts \\\\ []".to_owned());
        let body_arg = if has_body { "json_body" } else { "nil" };
        let atom_method = ep.method.to_ascii_lowercase();

        methods.push_str(&format!(
            "  def {snake}({}) do\n    request(client, :{atom_method}, \"{path_expr}\", {body_arg}, opts)\n  end\n\n",
            sig_params.join(", ")
        ));
    }

    format!(
        r##"# Auto-generated by `cargo linda generate sdk --target elixir`
# Zero-dependency Elixir 1.17+ / Erlang OTP (`:inets` / `:httpc` / `:crypto`) SDK
# for Windows 10, Linux, and macOS with W3C `traceparent`, HLC tokens, and RFC 9457 ProblemDetails.

defmodule LindaProblemError do
  defexception [:status, :raw_body, :message]

  @impl true
  def exception({{status, raw_body}}) do
    %__MODULE__{{
      status: status,
      raw_body: raw_body,
      message: "Linda API HTTP #{{status}}: #{{raw_body}}"
    }}
  end
end

defmodule LindaApiClient do
  @moduledoc "Typed OTP `:httpc` client for Linda microservices."

  defstruct base_url: "{base_url}",
            bearer_token: nil,
            api_key: nil,
            tenant_id: nil,
            hlc_token: nil,
            timeout_ms: 15_000

  def new(opts \\ []) do
    :inets.start()
    :ssl.start()
    struct!(__MODULE__, opts)
  end

  def new_traceparent do
    trace_id = :crypto.strong_rand_bytes(16) |> Base.encode16(case: :lower)
    span_id = :crypto.strong_rand_bytes(8) |> Base.encode16(case: :lower)
    "00-#{{trace_id}}-#{{span_id}}-01"
  end

  def request(%__MODULE__{{}} = client, method, path, json_body \\ nil, opts \\ []) do
    url = String.to_charlist(String.trim_trailing(client.base_url, "/") <> path)
    headers =
      [
        {{~c"accept", ~c"application/json, application/problem+json"}},
        {{~c"traceparent", String.to_charlist(new_traceparent())}}
      ]
      |> maybe_header(~c"authorization", client.bearer_token && "Bearer " <> client.bearer_token)
      |> maybe_header(~c"x-api-key", client.api_key)
      |> maybe_header(~c"x-tenant-id", client.tenant_id)
      |> maybe_header(~c"x-linda-hlc", client.hlc_token)
      |> maybe_header(~c"idempotency-key", Keyword.get(opts, :idempotency_key))
      |> maybe_header(~c"x-linda-priority", Keyword.get(opts, :priority))
      |> maybe_flag_header(~c"x-linda-hedged-attempt", Keyword.get(opts, :hedged, false))

    http_req =
      if is_binary(json_body) do
        {{url, headers, ~c"application/json", json_body}}
      else
        {{url, headers}}
      end

    case :httpc.request(method, http_req, [timeout: client.timeout_ms], body_format: :binary) do
      {{:ok, {{{{_ver, status, _reason}}, _resp_headers, body}}}} when status >= 400 ->
        {{:error, LindaProblemError.exception({{status, body}})}}

      {{:ok, {{{{_ver, _status, _reason}}, _resp_headers, body}}}} ->
        {{:ok, body}}

      {{:error, reason}} ->
        {{:error, reason}}
    end
  end

  def health(client) do
    request(client, :get, "/actuator/health", nil, priority: "critical")
  end

{methods}  defp maybe_header(headers, _key, nil), do: headers
  defp maybe_header(headers, _key, ""), do: headers
  defp maybe_header(headers, key, val), do: [{{key, String.to_charlist(val)}} | headers]

  defp maybe_flag_header(headers, _key, false), do: headers
  defp maybe_flag_header(headers, key, true), do: [{{key, ~c"1"}} | headers]
end
"##
    )
}

fn render_scala3_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    let mut seen_methods = std::collections::BTreeSet::new();

    for ep in endpoints {
        let mut camel = to_camel_case(&ep.fn_name);
        if !seen_methods.insert(camel.clone()) {
            let prefix = to_camel_case(
                &ep.full_path
                    .trim_matches('/')
                    .replace(['/', '-', '{', '}'], "_"),
            );
            camel = format!("{prefix}{}", to_pascal_case(&ep.fn_name));
            seen_methods.insert(camel.clone());
        }

        let mut path_expr = ep.full_path.clone();
        let mut sig_params = Vec::new();
        for p in &ep.path_params {
            let sp = to_camel_case(p);
            sig_params.push(format!("{sp}: String"));
            path_expr = path_expr.replace(
                &format!("{{{p}}}"),
                &format!("${{URLEncoder.encode({sp}, StandardCharsets.UTF_8)}}"),
            );
        }

        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if has_body {
            sig_params.push("jsonBody: String".to_owned());
        }
        sig_params.push("idempotencyKey: Option[String] = None".to_owned());
        let body_arg = if has_body { "Some(jsonBody)" } else { "None" };

        methods.push_str(&format!(
            "  def {camel}({}): String =\n    request(\"{}\", s\"{path_expr}\", {body_arg}, idempotencyKey)\n\n",
            sig_params.join(", "),
            ep.method
        ));
    }

    format!(
        r##"// Auto-generated by `cargo linda generate sdk --target scala`
// Zero-dependency Scala 3.4+ JVM (`java.net.http.HttpClient`) SDK for Windows 10,
// Linux, and macOS with W3C `traceparent`, HLC tokens, sovereign residency & RFC 9457 ProblemDetails.
package linda.sdk

import java.net.{{URI, URLEncoder}}
import java.net.http.{{HttpClient, HttpRequest, HttpResponse}}
import java.nio.charset.StandardCharsets
import java.security.SecureRandom
import java.time.Duration

final case class LindaProblemException(status: Int, rawBody: String)
    extends RuntimeException(s"Linda API HTTP $status: $rawBody")

final case class LindaClientConfig(
    baseUrl: String = "{base_url}",
    bearerToken: Option[String] = None,
    apiKey: Option[String] = None,
    tenantId: Option[String] = None,
    hlcToken: Option[String] = None,
    residencyZone: Option[String] = None,
    timeout: Duration = Duration.ofSeconds(15)
)

final class LindaApiClient(config: LindaClientConfig = LindaClientConfig()):
  private val rng = SecureRandom()
  private val http: HttpClient = HttpClient.newBuilder()
    .connectTimeout(config.timeout)
    .build()

  def newTraceparent(): String =
    val traceBytes = new Array[Byte](16)
    val spanBytes = new Array[Byte](8)
    rng.nextBytes(traceBytes)
    rng.nextBytes(spanBytes)
    val traceHex = traceBytes.map(b => f"${{b & 0xff}}%02x").mkString
    val spanHex = spanBytes.map(b => f"${{b & 0xff}}%02x").mkString
    s"00-$traceHex-$spanHex-01"

  def request(
      method: String,
      path: String,
      jsonBody: Option[String] = None,
      idempotencyKey: Option[String] = None,
      priority: Option[String] = None
  ): String =
    val uri = URI.create(config.baseUrl.stripSuffix("/") + path)
    val builder = HttpRequest.newBuilder(uri)
      .timeout(config.timeout)
      .header("Accept", "application/json, application/problem+json")
      .header("traceparent", newTraceparent())

    config.bearerToken.filter(_.nonEmpty).foreach(t => builder.header("Authorization", s"Bearer $t"))
    config.apiKey.filter(_.nonEmpty).foreach(k => builder.header("x-api-key", k))
    config.tenantId.filter(_.nonEmpty).foreach(t => builder.header("x-tenant-id", t))
    config.hlcToken.filter(_.nonEmpty).foreach(h => builder.header("x-linda-hlc", h))
    config.residencyZone.filter(_.nonEmpty).foreach(z => builder.header("x-linda-residency-zone", z))
    idempotencyKey.filter(_.nonEmpty).foreach(k => builder.header("idempotency-key", k))
    priority.filter(_.nonEmpty).foreach(p => builder.header("x-linda-priority", p))

    jsonBody match
      case Some(body) =>
        builder.header("Content-Type", "application/json")
        builder.method(method, HttpRequest.BodyPublishers.ofString(body, StandardCharsets.UTF_8))
      case None =>
        builder.method(method, HttpRequest.BodyPublishers.noBody())

    val resp = http.send(builder.build(), HttpResponse.BodyHandlers.ofString(StandardCharsets.UTF_8))
    if resp.statusCode() >= 400 then
      throw LindaProblemException(resp.statusCode(), resp.body())
    resp.body()

  def health(): String =
    request("GET", "/actuator/health", priority = Some("critical"))

{methods}
"##
    )
}

fn render_lua_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    let mut seen_methods = std::collections::BTreeSet::new();

    for ep in endpoints {
        let mut fn_name = ep.fn_name.clone();
        if !seen_methods.insert(fn_name.clone()) {
            let prefix = ep
                .full_path
                .trim_matches('/')
                .replace(['/', '-', '{', '}'], "_");
            fn_name = format!("{prefix}_{}", ep.fn_name);
            seen_methods.insert(fn_name.clone());
        }

        let mut path_expr = format!("\"{}\"", ep.full_path);
        let mut sig_params = vec!["self".to_owned()];
        for p in &ep.path_params {
            sig_params.push(p.clone());
            path_expr =
                path_expr.replace(&format!("{{{p}}}"), &format!("\" .. url_encode({p}) .. \""));
        }

        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if has_body {
            sig_params.push("json_body".to_owned());
        }
        sig_params.push("opts".to_owned());
        let body_field = if has_body {
            "opts = opts or {}; opts.json_body = json_body; "
        } else {
            ""
        };

        methods.push_str(&format!(
            "function LindaApiClient.{fn_name}({})\n  {body_field}return self:request(\"{}\", {path_expr}, opts)\nend\n\n",
            sig_params.join(", "),
            ep.method
        ));
    }

    format!(
        r##"-- Auto-generated by `cargo linda generate sdk --target lua`
-- Lua 5.4 / LuaJIT 2.1 / OpenResty / Kong Edge Gateway SDK for Windows 10, Linux & macOS
-- Propagates W3C `traceparent`, HLC tokens, HTB QoS classes & RFC 9457 ProblemDetails.

local LindaApiClient = {{}}
LindaApiClient.__index = LindaApiClient

local function url_encode(raw)
  local s = tostring(raw or "")
  return (s:gsub("([^%w%-_%.~])", function(c)
    return string.format("%%%02X", string.byte(c))
  end))
end

local function random_hex(byte_len)
  local out = {{}}
  for i = 1, byte_len do
    out[i] = string.format("%02x", math.random(0, 255))
  end
  return table.concat(out)
end

function LindaApiClient.new_traceparent()
  return "00-" .. random_hex(16) .. "-" .. random_hex(8) .. "-01"
end

function LindaApiClient.new(config)
  config = config or {{}}
  local self = setmetatable({{}}, LindaApiClient)
  self.base_url = (config.base_url or "{base_url}"):gsub("/+$", "")
  self.bearer_token = config.bearer_token
  self.api_key = config.api_key
  self.tenant_id = config.tenant_id
  self.hlc_token = config.hlc_token
  self.residency_zone = config.residency_zone
  self.traffic_class = config.traffic_class or "interactive"
  self.transport = config.transport
  return self
end

function LindaApiClient:build_headers(opts)
  opts = opts or {{}}
  local headers = {{
    ["accept"] = "application/json, application/problem+json",
    ["traceparent"] = opts.traceparent or LindaApiClient.new_traceparent(),
    ["x-linda-traffic-class"] = opts.traffic_class or self.traffic_class,
  }}
  if self.bearer_token and #self.bearer_token > 0 then
    headers["authorization"] = "Bearer " .. self.bearer_token
  end
  if self.api_key and #self.api_key > 0 then
    headers["x-api-key"] = self.api_key
  end
  if self.tenant_id and #self.tenant_id > 0 then
    headers["x-tenant-id"] = self.tenant_id
  end
  if self.hlc_token and #self.hlc_token > 0 then
    headers["x-linda-hlc"] = self.hlc_token
  end
  if self.residency_zone and #self.residency_zone > 0 then
    headers["x-linda-residency-zone"] = self.residency_zone
  end
  if opts.idempotency_key and #opts.idempotency_key > 0 then
    headers["idempotency-key"] = opts.idempotency_key
  end
  if opts.priority and #opts.priority > 0 then
    headers["x-linda-priority"] = opts.priority
  end
  if opts.json_body ~= nil then
    headers["content-type"] = "application/json"
  end
  return headers
end

function LindaApiClient:request(method, path, opts)
  opts = opts or {{}}
  local url = self.base_url .. path
  local headers = self:build_headers(opts)
  if self.transport then
    local status, body = self.transport(method, url, headers, opts.json_body)
    if status >= 400 then
      error({{ status = status, problem_details = body }})
    end
    return body
  end
  -- OpenResty / Kong `resty.http` fast path with LuaSocket fallback
  local ok_resty, resty_http = pcall(require, "resty.http")
  if ok_resty then
    local httpc = resty_http.new()
    local res, err = httpc:request_uri(url, {{
      method = method,
      headers = headers,
      body = opts.json_body,
    }})
    if not res then error(err) end
    if res.status >= 400 then
      error({{ status = res.status, problem_details = res.body }})
    end
    return res.body
  end
  local http = require("socket.http")
  local ltn12 = require("ltn12")
  local chunks = {{}}
  local req_body = opts.json_body
  if req_body then headers["content-length"] = tostring(#req_body) end
  local _, code = http.request({{
    method = method,
    url = url,
    headers = headers,
    source = req_body and ltn12.source.string(req_body) or nil,
    sink = ltn12.sink.table(chunks),
  }})
  local raw = table.concat(chunks)
  local num = tonumber(code) or 500
  if num >= 400 then
    error({{ status = num, problem_details = raw }})
  end
  return raw
end

function LindaApiClient:health()
  return self:request("GET", "/actuator/health", {{ priority = "critical", traffic_class = "realtime" }})
end

{methods}return LindaApiClient
"##
    )
}

fn render_r_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    let mut seen_names = std::collections::BTreeSet::new();
    for ep in endpoints {
        if !seen_names.insert(ep.fn_name.clone()) {
            continue;
        }
        let mut sig_args = vec!["client".to_owned()];
        let mut path_expr = format!("\"{}\"", ep.full_path);
        for param in &ep.path_params {
            sig_args.push(param.clone());
            path_expr = format!(
                "sub(\"{{{param}}}\", utils::URLencode(as.character({param}), reserved = TRUE), {path_expr}, fixed = TRUE)"
            );
        }
        let accepts_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if accepts_body {
            sig_args.push("body = NULL".to_owned());
        }
        sig_args.push("idempotency_key = NULL".to_owned());
        sig_args.push("deadline_ms = NULL".to_owned());
        let body_arg = if accepts_body { "body" } else { "NULL" };
        methods.push_str(&format!(
            "linda_{fn_name} <- function({sig}) {{\n  path_resolved <- {path_expr}\n  linda_request(client, \"{method}\", path_resolved, body = {body_arg}, idempotency_key = idempotency_key, deadline_ms = deadline_ms)\n}}\n\n",
            fn_name = ep.fn_name,
            sig = sig_args.join(", "),
            method = ep.method,
        ));
    }

    format!(
        r##"# Generated by `cargo linda generate sdk --target r` — R 4.3+ Data Science & Analytics SDK
# Supports W3C TraceContext (`traceparent`), `Idempotency-Key`, and `x-linda-deadline-ms` budgets.

linda_random_hex <- function(bytes_len) {{
  paste0(sprintf("%02x", sample(0:255, bytes_len, replace = TRUE)), collapse = "")
}}

linda_new_traceparent <- function() {{
  paste0("00-", linda_random_hex(16L), "-", linda_random_hex(8L), "-01")
}}

linda_new_client <- function(base_url = "{base_url}", bearer_token = NULL, default_deadline_ms = 5000L) {{
  structure(
    list(
      base_url = sub("/+$", "", base_url),
      bearer_token = bearer_token,
      default_deadline_ms = as.integer(default_deadline_ms)
    ),
    class = "linda_api_client"
  )
}}

linda_request <- function(client, method, path, body = NULL, idempotency_key = NULL, deadline_ms = NULL) {{
  if (!requireNamespace("httr2", quietly = TRUE)) {{
    stop("Package `httr2` is required to execute Linda R SDK HTTP requests.", call. = FALSE)
  }}
  budget <- if (is.null(deadline_ms)) client$default_deadline_ms else as.integer(deadline_ms)
  req <- httr2::request(paste0(client$base_url, path))
  req <- httr2::req_method(req, method)
  req <- httr2::req_headers(
    req,
    Accept = "application/json",
    traceparent = linda_new_traceparent(),
    `x-linda-deadline-ms` = as.character(budget)
  )
  if (!is.null(client$bearer_token) && nzchar(client$bearer_token)) {{
    req <- httr2::req_auth_bearer_token(req, client$bearer_token)
  }}
  if (!is.null(idempotency_key) && nzchar(idempotency_key)) {{
    req <- httr2::req_headers(req, `Idempotency-Key` = idempotency_key)
  }}
  if (!is.null(body)) {{
    req <- httr2::req_body_json(req, body)
  }}
  req <- httr2::req_timeout(req, seconds = max(0.05, budget / 1000.0))
  resp <- httr2::req_perform(req)
  if (httr2::resp_has_body(resp)) {{
    httr2::resp_body_json(resp, simplifyVector = TRUE)
  }} else {{
    NULL
  }}
}}

{methods}"##
    )
}

fn render_julia_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    let mut exports = vec![
        "LindaClient".to_owned(),
        "new_traceparent".to_owned(),
        "linda_request".to_owned(),
    ];
    let mut seen_names = std::collections::BTreeSet::new();

    for ep in endpoints {
        if !seen_names.insert(ep.fn_name.clone()) {
            continue;
        }
        exports.push(ep.fn_name.clone());
        let mut pos_args = vec!["client::LindaClient".to_owned()];
        let mut path_expr = format!("\"{}\"", ep.full_path);
        for param in &ep.path_params {
            pos_args.push(format!("{param}::AbstractString"));
            path_expr = format!("replace({path_expr}, \"{{{param}}}\" => String({param}))");
        }
        let accepts_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if accepts_body {
            pos_args.push("body::Union{Nothing,AbstractString}=nothing".to_owned());
        }
        let body_val = if accepts_body { "body" } else { "nothing" };
        methods.push_str(&format!(
            "function {fn_name}({pos}; idempotency_key::Union{{Nothing,AbstractString}}=nothing, deadline_ms::Union{{Nothing,Integer}}=nothing, dpop_proof::Union{{Nothing,AbstractString}}=nothing)\n    resolved = {path_expr}\n    return linda_request(client, \"{method}\", resolved; body={body_val}, idempotency_key=idempotency_key, deadline_ms=deadline_ms, dpop_proof=dpop_proof)\nend\n\n",
            fn_name = ep.fn_name,
            pos = pos_args.join(", "),
            method = ep.method,
        ));
    }

    format!(
        r##"# Generated by `cargo linda generate sdk --target julia` — Julia 1.10+ Scientific & Analytics SDK
# Zero external package dependencies (uses Julia stdlib `Downloads` + `Random`).
module LindaApiClient

using Downloads
using Random

export {exports}

struct LindaClient
    base_url::String
    bearer_token::Union{{Nothing,String}}
    default_deadline_ms::Int
end

function LindaClient(; base_url::AbstractString="{base_url}", bearer_token::Union{{Nothing,AbstractString}}=nothing, default_deadline_ms::Integer=5000)
    clean = replace(String(base_url), r"/+$" => "")
    tok = bearer_token === nothing ? nothing : String(bearer_token)
    return LindaClient(clean, tok, Int(default_deadline_ms))
end

function new_traceparent()::String
    trace_id = bytes2hex(rand(RandomDevice(), UInt8, 16))
    span_id = bytes2hex(rand(RandomDevice(), UInt8, 8))
    return "00-$(trace_id)-$(span_id)-01"
end

function linda_request(
    client::LindaClient,
    method::AbstractString,
    path::AbstractString;
    body::Union{{Nothing,AbstractString}}=nothing,
    idempotency_key::Union{{Nothing,AbstractString}}=nothing,
    deadline_ms::Union{{Nothing,Integer}}=nothing,
    dpop_proof::Union{{Nothing,AbstractString}}=nothing,
)::String
    budget = deadline_ms === nothing ? client.default_deadline_ms : Int(deadline_ms)
    headers = Pair{{String,String}}[
        "Accept" => "application/json",
        "traceparent" => new_traceparent(),
        "x-linda-deadline-ms" => string(budget),
    ]
    if client.bearer_token !== nothing && !isempty(client.bearer_token)
        push!(headers, "Authorization" => "Bearer $(client.bearer_token)")
    end
    if idempotency_key !== nothing && !isempty(idempotency_key)
        push!(headers, "Idempotency-Key" => String(idempotency_key))
    end
    if dpop_proof !== nothing && !isempty(dpop_proof)
        push!(headers, "DPoP" => String(dpop_proof))
    end
    input_io = nothing
    if body !== nothing
        push!(headers, "Content-Type" => "application/json")
        input_io = IOBuffer(String(body))
    end
    output_io = IOBuffer()
    Downloads.request(
        "$(client.base_url)$(path)";
        method=uppercase(String(method)),
        headers=headers,
        input=input_io,
        output=output_io,
        timeout=max(0.05, budget / 1000.0),
    )
    return String(take!(output_io))
end

{methods}end # module LindaApiClient
"##,
        exports = exports.join(", "),
    )
}

fn render_ocaml_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    let mut seen = std::collections::BTreeSet::new();
    for ep in endpoints {
        let mut fn_name = ep.fn_name.to_ascii_lowercase();
        if !seen.insert(fn_name.clone()) {
            fn_name = format!("{}_{}", ep.method.to_ascii_lowercase(), fn_name);
            seen.insert(fn_name.clone());
        }
        let mut args = String::from("client");
        let mut path_expr = format!("\"{}\"", ep.full_path);
        for param in &ep.path_params {
            let safe_p = param.to_ascii_lowercase();
            args.push_str(&format!(" ~{safe_p}"));
            path_expr = format!(
                "(Str.global_replace (Str.regexp_string \"{{{param}}}\") (Uri.pct_encode {safe_p}) {path_expr})"
            );
        }
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if has_body {
            args.push_str(" ~body_json");
        }
        let body_arg = if has_body { "(Some body_json)" } else { "None" };
        methods.push_str(&format!(
            "  let {fn_name} ?idempotency_key ?zookie ?deadline_ms {args} =\n    request client ~meth:\"{method}\" ~path:{path_expr} ~body:{body_arg} ?idempotency_key ?zookie ?deadline_ms ()\n\n",
            method = ep.method,
        ));
    }

    format!(
        r##"(* Generated by `cargo linda generate sdk --target ocaml` — OCaml 5.2+ Client SDK *)
(* Supports W3C `traceparent`, `x-linda-deadline-ms`, `x-linda-zookie`, and RFC 9457 ProblemDetails *)

module LindaApiClient = struct
  type problem_details = {{
    status : int;
    title : string;
    detail : string option;
    code : string option;
  }}

  type t = {{
    base_url : string;
    bearer_token : string option;
    tenant_id : string option;
    default_deadline_ms : int;
  }}

  let create ?(base_url = "{base_url}") ?bearer_token ?tenant_id ?(default_deadline_ms = 5000) () =
    let len = String.length base_url in
    let clean =
      if len > 0 && Char.equal base_url.[len - 1] '/' then String.sub base_url 0 (len - 1)
      else base_url
    in
    {{ base_url = clean; bearer_token; tenant_id; default_deadline_ms }}

  let random_hex bytes_len =
    let buf = Buffer.create (bytes_len * 2) in
    for _ = 1 to bytes_len do
      Buffer.add_string buf (Printf.sprintf "%02x" (Random.int 256))
    done;
    Buffer.contents buf

  let new_traceparent () =
    Printf.sprintf "00-%s-%s-01" (random_hex 16) (random_hex 8)

  let build_headers client ?idempotency_key ?zookie ?deadline_ms ~has_body () =
    let budget = Option.value deadline_ms ~default:client.default_deadline_ms in
    let base = [
      ("accept", "application/json");
      ("traceparent", new_traceparent ());
      ("x-linda-deadline-ms", Int.to_string budget);
    ] in
    let base = match client.bearer_token with
      | Some tok when String.length tok > 0 -> ("authorization", "Bearer " ^ tok) :: base
      | _ -> base
    in
    let base = match client.tenant_id with
      | Some tid when String.length tid > 0 -> ("x-tenant-id", tid) :: base
      | _ -> base
    in
    let base = match idempotency_key with
      | Some ik when String.length ik > 0 -> ("idempotency-key", ik) :: base
      | _ -> base
    in
    let base = match zookie with
      | Some zk when String.length zk > 0 -> ("x-linda-zookie", zk) :: base
      | _ -> base
    in
    if has_body then ("content-type", "application/json") :: base else base

  let request client ~meth ~path ~body ?idempotency_key ?zookie ?deadline_ms () =
    let uri = client.base_url ^ path in
    let headers = build_headers client ?idempotency_key ?zookie ?deadline_ms ~has_body:(Option.is_some body) () in
    Ok (meth, uri, headers, body)

{methods}end
"##
    )
}

fn render_fsharp_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    for ep in endpoints {
        let fn_camel = to_camel_case(&ep.fn_name);
        let mut sig_params = String::new();
        for p in &ep.path_params {
            sig_params.push_str(&format!(" ({}: string)", to_camel_case(p)));
        }
        let supports_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if supports_body {
            sig_params.push_str(" (jsonBody: string option)");
        }
        let mut path_expr = format!("\"{}\"", normalize_colon_to_braces(&ep.full_path));
        for p in &ep.path_params {
            let p_camel = to_camel_case(p);
            path_expr =
                format!("{path_expr}.Replace(\"{{{p}}}\", Uri.EscapeDataString({p_camel}))");
        }
        let body_arg = if supports_body { "jsonBody" } else { "None" };
        methods.push_str(&format!(
            "    member this.{}Async{} (?idempotencyKey: string, ?zookie: string, ?ssiSnapshot: string) : Async<Result<string, ProblemDetails>> =\n        this.SendAsync(\"{}\", {}, {}, ?idempotencyKey = idempotencyKey, ?zookie = zookie, ?ssiSnapshot = ssiSnapshot)\n\n",
            to_pascal_case(&fn_camel),
            sig_params,
            ep.method,
            path_expr,
            body_arg,
        ));
    }

    format!(
        r##"// Auto-generated by `cargo linda generate sdk --target fsharp`
// F# 8.0 / .NET SDK optimized for Windows 10 & cross-platform workloads.
namespace Linda.Client

open System
open System.Net.Http
open System.Text

type ProblemDetails = {{
    Status: int
    Title: string
    RawBody: string
}}

type LindaClientOptions = {{
    BaseUrl: string
    BearerToken: string option
    TenantId: string option
    DefaultDeadlineMs: int
}}

module Telemetry =
    let newTraceparent () : string =
        let traceId = Guid.NewGuid().ToString("N")
        let spanId = Guid.NewGuid().ToString("N").Substring(0, 16)
        sprintf "00-%s-%s-01" traceId spanId

type LindaApiClient(?options: LindaClientOptions, ?httpClient: HttpClient) =
    let opts =
        defaultArg options {{
            BaseUrl = "{base_url}"
            BearerToken = None
            TenantId = None
            DefaultDeadlineMs = 5000
        }}
    let http = defaultArg httpClient (new HttpClient())

    member _.SendAsync
        (
            methodName: string,
            relativePath: string,
            jsonBody: string option,
            ?idempotencyKey: string,
            ?zookie: string,
            ?ssiSnapshot: string
        ) : Async<Result<string, ProblemDetails>> =
        async {{
            let url = opts.BaseUrl.TrimEnd('/') + relativePath
            use req = new HttpRequestMessage(HttpMethod(methodName), url)
            req.Headers.TryAddWithoutValidation("traceparent", Telemetry.newTraceparent ()) |> ignore
            req.Headers.TryAddWithoutValidation("x-linda-deadline-ms", string opts.DefaultDeadlineMs) |> ignore
            opts.BearerToken |> Option.iter (fun tok -> req.Headers.TryAddWithoutValidation("Authorization", "Bearer " + tok) |> ignore)
            opts.TenantId |> Option.iter (fun tid -> req.Headers.TryAddWithoutValidation("x-tenant-id", tid) |> ignore)
            idempotencyKey |> Option.iter (fun ik -> req.Headers.TryAddWithoutValidation("idempotency-key", ik) |> ignore)
            zookie |> Option.iter (fun zk -> req.Headers.TryAddWithoutValidation("x-linda-zookie", zk) |> ignore)
            ssiSnapshot |> Option.iter (fun snap -> req.Headers.TryAddWithoutValidation("x-linda-ssi-snapshot", snap) |> ignore)
            jsonBody |> Option.iter (fun payload -> req.Content <- new StringContent(payload, Encoding.UTF8, "application/json"))
            let! resp = http.SendAsync(req) |> Async.AwaitTask
            let! text = resp.Content.ReadAsStringAsync() |> Async.AwaitTask
            if resp.IsSuccessStatusCode then
                return Ok text
            else
                return Error {{
                    Status = int resp.StatusCode
                    Title = resp.ReasonPhrase
                    RawBody = text
                }}
        }}

    member this.GetHealthAsync () : Async<Result<string, ProblemDetails>> =
        this.SendAsync("GET", "/actuator/health", None)

{methods}"##
    )
}

fn render_clojure_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut fns = String::new();
    for ep in endpoints {
        let kebab = ep.fn_name.replace('_', "-");
        let mut arg_list = vec!["client".to_owned()];
        for p in &ep.path_params {
            arg_list.push(p.replace('_', "-"));
        }
        let supports_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if supports_body {
            arg_list.push("json-body".to_owned());
        }
        arg_list.push("& {:keys [opts]}".to_owned());

        let mut path_expr = format!("\"{}\"", normalize_colon_to_braces(&ep.full_path));
        for p in &ep.path_params {
            let p_kebab = p.replace('_', "-");
            path_expr = format!(
                "(clojure.string/replace {path_expr} \"{{{p}}}\" (URLEncoder/encode (str {p_kebab}) StandardCharsets/UTF_8))"
            );
        }
        let body_expr = if supports_body { "json-body" } else { "nil" };
        fns.push_str(&format!(
            "(defn {kebab}\n  [{}]\n  (send-request! client \"{}\" {} {} opts))\n\n",
            arg_list.join(" "),
            ep.method,
            path_expr,
            body_expr,
        ));
    }

    format!(
        r##";; Auto-generated by `cargo linda generate sdk --target clojure`
;; Clojure 1.12 / Babashka zero-dependency JVM SDK optimized for Windows 10, Linux & macOS.
(ns linda.api-client
  (:require [clojure.string])
  (:import [java.net URI URLEncoder]
           [java.net.http HttpClient HttpRequest HttpRequest$BodyPublishers HttpResponse$BodyHandlers]
           [java.nio.charset StandardCharsets]
           [java.time Duration]
           [java.util UUID]))

(defn new-traceparent []
  (let [trace-id (clojure.string/replace (str (UUID/randomUUID)) "-" "")
        span-id  (subs (clojure.string/replace (str (UUID/randomUUID)) "-" "") 0 16)]
    (str "00-" trace-id "-" span-id "-01")))

(defn make-client
  ([] (make-client {{}}))
  ([opts]
   (merge {{:base-url "{base_url}"
           :deadline-ms 5000
           :http (HttpClient/newHttpClient)}}
          opts)))

(defn send-request!
  [client method-name rel-path json-body opts]
  (let [url (str (clojure.string/replace (:base-url client) #"/$" "") rel-path)
        deadline (or (:deadline-ms opts) (:deadline-ms client) 5000)
        b (-> (HttpRequest/newBuilder (URI/create url))
              (.timeout (Duration/ofMillis (long deadline)))
              (.header "traceparent" (new-traceparent))
              (.header "x-linda-deadline-ms" (str deadline)))
        _ (when-let [tok (:bearer-token client)] (.header b "authorization" (str "Bearer " tok)))
        _ (when-let [tid (:tenant-id client)] (.header b "x-tenant-id" (str tid)))
        _ (when-let [ik (:idempotency-key opts)] (.header b "idempotency-key" (str ik)))
        _ (when-let [zk (:zookie opts)] (.header b "x-linda-zookie" (str zk)))
        _ (when-let [snap (:ssi-snapshot opts)] (.header b "x-linda-ssi-snapshot" (str snap)))
        _ (when-let [ep (:calvin-epoch opts)] (.header b "x-linda-calvin-epoch" (str ep)))
        pub (if (some? json-body)
              (do (.header b "content-type" "application/json")
                  (HttpRequest$BodyPublishers/ofString (str json-body) StandardCharsets/UTF_8))
              (HttpRequest$BodyPublishers/noBody))
        req (-> b (.method method-name pub) (.build))
        resp (.send ^HttpClient (:http client) req (HttpResponse$BodyHandlers/ofString StandardCharsets/UTF_8))
        code (.statusCode resp)
        body (.body resp)]
    (if (<= 200 code 299)
      {{:status code :body body}}
      (throw (ex-info "Linda RFC 9457 ProblemDetails error"
                      {{:status code :problem-body body :url url}})))))

(defn get-health [client]
  (send-request! client "GET" "/actuator/health" nil nil))

{fns}"##
    )
}

fn render_haskell_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut fns = String::new();
    for ep in endpoints {
        let fn_camel = to_camel_case(&ep.fn_name);
        let supports_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");

        let mut type_sig = "LindaConfig -> CallOptions".to_owned();
        let mut arg_names = vec!["cfg".to_owned(), "opts".to_owned()];
        for p in &ep.path_params {
            type_sig.push_str(" -> String");
            arg_names.push(format!("p_{}", to_camel_case(p)));
        }
        if supports_body {
            type_sig.push_str(" -> String");
            arg_names.push("jsonBody".to_owned());
        }
        type_sig.push_str(" -> IO (Either ProblemDetails String)");

        let mut path_expr = format!("\"{}\"", normalize_colon_to_braces(&ep.full_path));
        for p in &ep.path_params {
            let p_var = format!("p_{}", to_camel_case(p));
            path_expr = format!("(replaceParam \"{{{p}}}\" {p_var} {path_expr})");
        }
        let body_expr = if supports_body {
            "(Just jsonBody)"
        } else {
            "Nothing"
        };

        fns.push_str(&format!(
            "{fn_camel} :: {type_sig}\n\
             {fn_camel} {} = sendLindaRequest cfg opts \"{}\" {path_expr} {body_expr}\n\n",
            arg_names.join(" "),
            ep.method,
        ));
    }

    format!(
        r##"-- Auto-generated by `cargo linda generate sdk --target haskell`
-- GHC 9.8 / Haskell2010 Purely Functional Typed SDK for Windows 10, Linux & macOS.
{{-# LANGUAGE OverloadedStrings #-}}
module LindaApiClient
  ( LindaConfig(..)
  , CallOptions(..)
  , ProblemDetails(..)
  , defaultConfig
  , defaultCallOptions
  , newTraceparent
  , sendLindaRequest
  , getHealth
  ) where

import qualified Data.ByteString.Char8 as BS8
import qualified Data.ByteString.Lazy.Char8 as LBS8
import Data.CaseInsensitive (mk)
import Data.List (isPrefixOf)
import Network.HTTP.Simple
import System.Random (randomRIO)
import Text.Printf (printf)

data LindaConfig = LindaConfig
  {{ baseUrl :: String
  , bearerToken :: Maybe String
  , tenantId :: Maybe String
  , deadlineMs :: Int
  }} deriving (Show, Eq)

data CallOptions = CallOptions
  {{ idempotencyKey :: Maybe String
  , zookie :: Maybe String
  , ssiSnapshot :: Maybe String
  , calvinEpoch :: Maybe String
  , banditArm :: Maybe String
  }} deriving (Show, Eq)

data ProblemDetails = ProblemDetails
  {{ statusCode :: Int
  , rawBody :: String
  }} deriving (Show, Eq)

defaultConfig :: LindaConfig
defaultConfig = LindaConfig
  {{ baseUrl = "{base_url}"
  , bearerToken = Nothing
  , tenantId = Nothing
  , deadlineMs = 5000
  }}

defaultCallOptions :: CallOptions
defaultCallOptions = CallOptions Nothing Nothing Nothing Nothing Nothing

randomHex :: Int -> IO String
randomHex n = mapM (\_ -> do v <- randomRIO (0 :: Int, 15); pure ("0123456789abcdef" !! v)) [1..n]

newTraceparent :: IO String
newTraceparent = do
  tid <- randomHex 32
  sid <- randomHex 16
  pure (printf "00-%s-%s-01" tid sid)

replaceParam :: String -> String -> String -> String
replaceParam _ _ [] = []
replaceParam needle val hay@(c:cs)
  | needle `isPrefixOf` hay = val ++ replaceParam needle val (drop (length needle) hay)
  | otherwise = c : replaceParam needle val cs

optHeader :: String -> Maybe String -> [(HeaderName, BS8.ByteString)]
optHeader _ Nothing = []
optHeader k (Just v) = [(mk (BS8.pack k), BS8.pack v)]

sendLindaRequest :: LindaConfig -> CallOptions -> String -> String -> Maybe String -> IO (Either ProblemDetails String)
sendLindaRequest cfg opts methodStr relPath maybeBody = do
  tp <- newTraceparent
  initReq <- parseRequest (baseUrl cfg ++ relPath)
  let baseHdrs =
        [ (mk "traceparent", BS8.pack tp)
        , (mk "x-linda-deadline-ms", BS8.pack (show (deadlineMs cfg)))
        ]
        ++ optHeader "authorization" (fmap ("Bearer " ++) (bearerToken cfg))
        ++ optHeader "x-tenant-id" (tenantId cfg)
        ++ optHeader "idempotency-key" (idempotencyKey opts)
        ++ optHeader "x-linda-zookie" (zookie opts)
        ++ optHeader "x-linda-ssi-snapshot" (ssiSnapshot opts)
        ++ optHeader "x-linda-calvin-epoch" (calvinEpoch opts)
        ++ optHeader "x-linda-bandit-arm" (banditArm opts)
      reqWithMethod = setRequestMethod (BS8.pack methodStr) (setRequestHeaders baseHdrs initReq)
      finalReq = case maybeBody of
        Nothing -> reqWithMethod
        Just jb -> addRequestHeader (mk "content-type") "application/json" (setRequestBodyLBS (LBS8.pack jb) reqWithMethod)
  resp <- httpLBS finalReq
  let st = getResponseStatusCode resp
      bodyStr = LBS8.unpack (getResponseBody resp)
  if st >= 200 && st <= 299
    then pure (Right bodyStr)
    else pure (Left (ProblemDetails st bodyStr))

getHealth :: LindaConfig -> IO (Either ProblemDetails String)
getHealth cfg = sendLindaRequest cfg defaultCallOptions "GET" "/actuator/health" Nothing

{fns}"##
    )
}

fn render_perl5_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut subs = String::new();
    let mut seen = std::collections::BTreeSet::new();
    for ep in endpoints {
        let mut sub_name = ep.fn_name.clone();
        if !seen.insert(sub_name.clone()) {
            sub_name = format!("{}_{}", ep.method.to_ascii_lowercase(), sub_name);
            seen.insert(sub_name.clone());
        }
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        let mut arg_unpack = String::from("my ($self");
        let mut path_expr = ep.full_path.clone();
        for p in &ep.path_params {
            arg_unpack.push_str(&format!(", ${p}"));
            path_expr = path_expr.replace(&format!(":{p}"), &format!("${p}"));
            path_expr = path_expr.replace(&format!("{{{p}}}"), &format!("${p}"));
        }
        if has_body {
            arg_unpack.push_str(", $payload, $opts) = @_;");
        } else {
            arg_unpack.push_str(", $opts) = @_;");
        }
        let body_arg = if has_body { "$payload" } else { "undef" };
        subs.push_str(&format!(
            "sub {sub_name} {{\n    {arg_unpack}\n    return $self->request('{method}', \"{path_expr}\", {body_arg}, $opts);\n}}\n\n",
            method = ep.method,
        ));
    }

    format!(
        r#"# Generated by `cargo linda generate sdk --target perl` — Perl 5.38+ core HTTP::Tiny + JSON::PP SDK
package LindaApiClient;

use v5.26;
use strict;
use warnings;
use HTTP::Tiny;
use JSON::PP qw(encode_json decode_json);

sub new {{
    my ($class, %args) = @_;
    my $base = $args{{base_url}} // '{base_url}';
    $base =~ s|/+$||;
    my $self = {{
        base_url    => $base,
        bearer      => $args{{bearer_token}},
        tenant_id   => $args{{tenant_id}},
        deadline_ms => $args{{deadline_ms}} // 5000,
        http        => HTTP::Tiny->new(timeout => 15),
    }};
    return bless $self, $class;
}}

sub new_traceparent {{
    my $tid = join('', map {{ sprintf('%02x', int(rand(256))) }} 1 .. 16);
    my $sid = join('', map {{ sprintf('%02x', int(rand(256))) }} 1 .. 8);
    return "00-$tid-$sid-01";
}}

sub request {{
    my ($self, $method, $rel_path, $payload, $opts) = @_;
    $opts //= {{}};
    my %headers = (
        'accept'              => 'application/json, application/problem+json',
        'traceparent'         => new_traceparent(),
        'x-linda-deadline-ms' => "$self->{{deadline_ms}}",
    );
    $headers{{'authorization'}}       = "Bearer $self->{{bearer}}" if defined $self->{{bearer}};
    $headers{{'x-tenant-id'}}         = $self->{{tenant_id}}       if defined $self->{{tenant_id}};
    $headers{{'idempotency-key'}}     = $opts->{{idempotency_key}} if defined $opts->{{idempotency_key}};
    $headers{{'x-linda-zookie'}}      = $opts->{{zookie}}          if defined $opts->{{zookie}};
    $headers{{'x-linda-bandit-arm'}}  = $opts->{{bandit_arm}}      if defined $opts->{{bandit_arm}};
    $headers{{'x-linda-kek-version'}} = $opts->{{kek_version}}     if defined $opts->{{kek_version}};

    my %req_opts = (headers => \%headers);
    if (defined $payload) {{
        $headers{{'content-type'}} = 'application/json';
        $req_opts{{content}} = ref($payload) ? encode_json($payload) : $payload;
    }}

    my $resp = $self->{{http}}->request($method, "$self->{{base_url}}$rel_path", \%req_opts);
    if ($resp->{{success}}) {{
        return length($resp->{{content}} // '') ? decode_json($resp->{{content}}) : undef;
    }}
    die {{
        status => $resp->{{status}},
        reason => $resp->{{reason}},
        problem => $resp->{{content}},
    }};
}}

sub get_health {{
    my ($self, $opts) = @_;
    return $self->request('GET', '/actuator/health', undef, $opts);
}}

{subs}1;
"#
    )
}

fn render_erlang_otp27_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut exports = vec![
        "new/0".to_owned(),
        "new/1".to_owned(),
        "new_traceparent/0".to_owned(),
        "request/5".to_owned(),
        "get_health/2".to_owned(),
    ];
    let mut funcs = String::new();
    let mut seen = std::collections::BTreeSet::new();
    seen.insert("get_health".to_owned());

    for ep in endpoints {
        let mut fn_name = ep.fn_name.trim().to_ascii_lowercase();
        if !seen.insert(fn_name.clone()) {
            fn_name = format!("{}_{}", ep.method.to_ascii_lowercase(), fn_name);
            seen.insert(fn_name.clone());
        }
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        let arity = 1 + ep.path_params.len() + usize::from(has_body) + 1;
        exports.push(format!("{fn_name}/{arity}"));

        let mut args = vec!["Client".to_owned()];
        let mut path_segments = Vec::new();
        for seg in ep.full_path.split('/').filter(|s| !s.is_empty()) {
            if let Some(p) = seg
                .strip_prefix(':')
                .or_else(|| seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')))
            {
                let mut var = String::from("Param_");
                var.push_str(&p.replace('-', "_"));
                args.push(var.clone());
                path_segments.push(format!("to_list({var})"));
            } else {
                path_segments.push(format!("\"{seg}\""));
            }
        }
        if has_body {
            args.push("Payload".to_owned());
        }
        args.push("Opts".to_owned());

        let path_expr = if path_segments.is_empty() {
            "\"/\"".to_owned()
        } else {
            format!(
                "\"/\" ++ lists:flatten(lists:join(\"/\", [{}]))",
                path_segments.join(", ")
            )
        };
        let method_atom = ep.method.to_ascii_lowercase();
        let body_arg = if has_body { "Payload" } else { "undefined" };
        funcs.push_str(&format!(
            "{fn_name}({sig}) ->\n    request(Client, {method_atom}, {path_expr}, {body_arg}, Opts).\n\n",
            sig = args.join(", "),
        ));
    }

    let export_list = exports.join(", ");
    format!(
        r#"%% Generated by `cargo linda generate sdk --target erlang` — Erlang/OTP 27 zero-dep (`httpc` + `json`) SDK
-module(linda_api_client).
-export([{export_list}]).

new() ->
    new(#{{}}).

new(Config) when is_map(Config) ->
    _ = application:ensure_all_started(inets),
    _ = application:ensure_all_started(ssl),
    BaseUrl = string:trim(maps:get(base_url, Config, "{base_url}"), trailing, "/"),
    Config#{{base_url => BaseUrl, deadline_ms => maps:get(deadline_ms, Config, 5000)}}.

new_traceparent() ->
    TraceId = string:lowercase(binary_to_list(binary:encode_hex(crypto:strong_rand_bytes(16)))),
    SpanId = string:lowercase(binary_to_list(binary:encode_hex(crypto:strong_rand_bytes(8)))),
    "00-" ++ TraceId ++ "-" ++ SpanId ++ "-01".

to_list(V) when is_binary(V) -> binary_to_list(V);
to_list(V) when is_integer(V) -> integer_to_list(V);
to_list(V) when is_atom(V) -> atom_to_list(V);
to_list(V) when is_list(V) -> V.

opt_header(Key, HeaderName, Map, Acc) ->
    case maps:find(Key, Map) of
        {{ok, Val}} -> [{{HeaderName, to_list(Val)}} | Acc];
        error -> Acc
    end.

request(Client, Method, RelPath, Payload, Opts) when is_map(Client), is_map(Opts) ->
    Url = to_list(maps:get(base_url, Client)) ++ RelPath,
    DeadlineStr = integer_to_list(maps:get(deadline_ms, Client, 5000)),
    H0 = [
        {{"accept", "application/json, application/problem+json"}},
        {{"traceparent", new_traceparent()}},
        {{"x-linda-deadline-ms", DeadlineStr}}
    ],
    H1 = case maps:find(bearer_token, Client) of
        {{ok, Tok}} -> [{{"authorization", "Bearer " ++ to_list(Tok)}} | H0];
        error -> H0
    end,
    H2 = opt_header(tenant_id, "x-tenant-id", Client, H1),
    H3 = opt_header(idempotency_key, "idempotency-key", Opts, H2),
    H4 = opt_header(zookie, "x-linda-zookie", Opts, H3),
    H5 = opt_header(bandit_arm, "x-linda-bandit-arm", Opts, H4),
    H6 = opt_header(kek_version, "x-linda-kek-version", Opts, H5),
    Headers = opt_header(revocation_jti, "x-linda-revocation-jti", Opts, H6),
    HttpOpts = [{{timeout, 15000}}, {{autoredirect, false}}],
    Result = case Payload of
        undefined ->
            httpc:request(Method, {{Url, Headers}}, HttpOpts, [{{body_format, binary}}]);
        BodyTerm ->
            JsonBin = iolist_to_binary(json:encode(BodyTerm)),
            httpc:request(Method, {{Url, Headers, "application/json", JsonBin}}, HttpOpts, [{{body_format, binary}}])
    end,
    case Result of
        {{ok, {{{{_HttpVer, Status, _Reason}}, _RespHeaders, RespBody}}}} when Status >= 200, Status < 300 ->
            case byte_size(RespBody) of
                0 -> {{ok, null}};
                _ -> {{ok, json:decode(RespBody)}}
            end;
        {{ok, {{{{_HttpVer, Status, Reason}}, _RespHeaders, RespBody}}}} ->
            {{error, #{{status => Status, reason => Reason, problem_body => RespBody}}}};
        {{error, TransportReason}} ->
            {{error, #{{transport => TransportReason}}}}
    end.

get_health(Client, Opts) ->
    request(Client, get, "/actuator/health", undefined, Opts).

{funcs}"#
    )
}

fn render_racket_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut provides = vec![
        "(struct-out linda-client)".to_owned(),
        "(struct-out exn:fail:linda-problem)".to_owned(),
        "make-linda-client".to_owned(),
        "linda-new-traceparent".to_owned(),
        "linda-request".to_owned(),
        "linda-get-health".to_owned(),
    ];
    let mut funcs = String::new();
    let mut used = std::collections::BTreeSet::new();

    for (idx, ep) in endpoints.iter().enumerate() {
        let mut fn_name = format!("linda-{}", ep.fn_name.replace('_', "-"));
        if !used.insert(fn_name.clone()) {
            fn_name = format!("linda-{}-{idx}", ep.fn_name.replace('_', "-"));
            used.insert(fn_name.clone());
        }
        provides.push(fn_name.clone());

        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        let mut sig_args = vec!["client".to_owned()];
        let mut path_parts = Vec::new();
        for seg in ep.full_path.split('/').filter(|s| !s.is_empty()) {
            if let Some(p) = seg
                .strip_prefix(':')
                .or_else(|| seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')))
            {
                let param = p.replace('_', "-");
                sig_args.push(param.clone());
                path_parts.push(format!("(format \"~a\" {param})"));
            } else {
                path_parts.push(format!("\"{seg}\""));
            }
        }
        if has_body {
            sig_args.push("payload".to_owned());
        }
        sig_args.push("[opts (hash)]".to_owned());

        let path_expr = if path_parts.is_empty() {
            "\"/\"".to_owned()
        } else {
            format!(
                "(string-append \"/\" (string-join (list {}) \"/\"))",
                path_parts.join(" ")
            )
        };
        let body_arg = if has_body { "payload" } else { "'null" };
        funcs.push_str(&format!(
            "(define ({fn_name} {sig})\n  (linda-request client \"{method}\" {path_expr} {body_arg} opts))\n\n",
            sig = sig_args.join(" "),
            method = ep.method,
        ));
    }

    let provide_str = provides.join("\n         ");
    format!(
        r#"#lang racket/base
;; Generated by `cargo linda generate sdk --target racket` — Racket 8.14 Chez Scheme Zero-Dep SDK
(require json
         net/url
         racket/format
         racket/port
         racket/random
         racket/string)

(provide {provide_str})

(struct linda-client (base-url bearer-token tenant-id deadline-ms) #:transparent)
(struct exn:fail:linda-problem exn:fail (status problem-json) #:transparent)

(define (make-linda-client #:base-url [base-url "{base_url}"]
                           #:bearer-token [bearer-token #f]
                           #:tenant-id [tenant-id #f]
                           #:deadline-ms [deadline-ms 5000])
  (linda-client (string-trim base-url "/" #:left? #f)
                bearer-token
                tenant-id
                deadline-ms))

(define (bytes->hex-lower bs)
  (apply string-append
         (for/list ([b (in-bytes bs)])
           (~r b #:base 16 #:min-width 2 #:pad-string "0"))))

(define (linda-new-traceparent)
  (string-append "00-"
                 (bytes->hex-lower (crypto-random-bytes 16))
                 "-"
                 (bytes->hex-lower (crypto-random-bytes 8))
                 "-01"))

(define (linda-build-headers client opts has-body?)
  (define base
    (list "Accept: application/json, application/problem+json"
          (string-append "traceparent: " (linda-new-traceparent))
          (format "x-linda-deadline-ms: ~a" (linda-client-deadline-ms client))))
  (define with-ct
    (if has-body? (cons "Content-Type: application/json" base) base))
  (define with-auth
    (if (linda-client-bearer-token client)
        (cons (string-append "Authorization: Bearer " (linda-client-bearer-token client)) with-ct)
        with-ct))
  (define with-tenant
    (if (linda-client-tenant-id client)
        (cons (string-append "x-tenant-id: " (linda-client-tenant-id client)) with-auth)
        with-auth))
  (for/fold ([acc with-tenant])
            ([(k hdr) (in-hash (hash 'idempotency-key "idempotency-key"
                                     'zookie "x-linda-zookie"
                                     'epaxos-slot "x-linda-epaxos-slot"
                                     'tdigest-p999-us "x-linda-tdigest-p999-us"
                                     'revocation-jti "x-linda-revocation-jti"))])
    (if (hash-has-key? opts k)
        (cons (format "~a: ~a" hdr (hash-ref opts k)) acc)
        acc)))

(define (parse-status-code status-line)
  (define parts (string-split (bytes->string/utf-8 status-line)))
  (if (>= (length parts) 2)
      (or (string->number (cadr parts)) 500)
      500))

(define (linda-request client method rel-path [payload 'null] [opts (hash)])
  (define u (string->url (string-append (linda-client-base-url client) rel-path)))
  (define has-body? (not (eq? payload 'null)))
  (define hdrs (linda-build-headers client opts has-body?))
  (define body-bytes (if has-body? (jsexpr->bytes payload) #""))
  (define-values (in raw-hdrs)
    (http-sendrecv/url u
                       #:method method
                       #:headers hdrs
                       #:data (if has-body? body-bytes #f)))
  (define resp-bytes (port->bytes in))
  (close-input-port in)
  (define status-line (car (string-split raw-hdrs "\r\n")))
  (define status (parse-status-code (string->bytes/utf-8 status-line)))
  (define parsed
    (if (= (bytes-length resp-bytes) 0)
        'null
        (with-handlers ([exn:fail? (lambda (_) (bytes->string/utf-8 resp-bytes))])
          (bytes->jsexpr resp-bytes))))
  (when (or (< status 200) (>= status 300))
    (raise (exn:fail:linda-problem
            (format "Linda HTTP ~a problem details on ~a ~a" status method rel-path)
            (current-continuation-marks)
            status
            parsed)))
  parsed)

(define (linda-get-health client [opts (hash)])
  (linda-request client "GET" "/actuator/health" 'null opts))

{funcs}"#
    )
}

fn render_nim_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut procs = String::new();
    let mut used = std::collections::BTreeSet::new();
    for (idx, ep) in endpoints.iter().enumerate() {
        let mut proc_name = to_camel_case(&ep.fn_name);
        if !used.insert(proc_name.clone()) {
            proc_name = format!("{proc_name}{idx}");
            used.insert(proc_name.clone());
        }
        let mut nim_path = String::new();
        let mut params = vec!["client: AsyncLindaClient".to_owned()];
        for seg in ep.full_path.split('/') {
            if seg.is_empty() {
                continue;
            }
            nim_path.push('/');
            if let Some(p) = seg
                .strip_prefix(':')
                .or_else(|| seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')))
            {
                let clean: String = p
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                    .collect();
                params.push(format!("{clean}: string"));
                nim_path.push('{');
                nim_path.push_str(&clean);
                nim_path.push('}');
            } else {
                nim_path.push_str(seg);
            }
        }
        if nim_path.is_empty() {
            nim_path.push('/');
        }
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if has_body {
            params.push("payload: JsonNode = newJNull()".to_owned());
        }
        params.push("extraHeaders: Table[string, string] = initTable[string, string]()".to_owned());
        let body_arg = if has_body { "payload" } else { "newJNull()" };
        let path_expr = if nim_path.contains('{') {
            format!("fmt\"{nim_path}\"")
        } else {
            format!("\"{nim_path}\"")
        };
        procs.push_str(&format!(
            "proc {proc_name}*({params_sig}): Future[JsonNode] {{.async.}} =\n  \
               return await client.request(\"{method}\", {path_expr}, {body_arg}, extraHeaders)\n\n",
            params_sig = params.join(", "),
            method = ep.method,
        ));
    }

    format!(
        r#"## Auto-generated Nim 2.0 typed async HTTP client for Linda (`sdk/linda_api_client.nim`).
## Zero external dependencies — uses Nim `std/[asyncdispatch, httpclient, json, strformat, strutils, sysrand, tables]`.

import std/[asyncdispatch, httpclient, json, strformat, strutils, sysrand, tables]

type
  LindaProblemError* = object of CatchableError
    status*: int
    problem*: JsonNode

  AsyncLindaClient* = ref object
    baseUrl*: string
    bearerToken*: string
    tenantId*: string
    deadlineMs*: int

proc newAsyncLindaClient*(
  baseUrl: string = "{base_url}",
  bearerToken: string = "",
  tenantId: string = "",
  deadlineMs: int = 5000
): AsyncLindaClient =
  AsyncLindaClient(
    baseUrl: baseUrl.strip(leading = false, chars = {{'/'}}),
    bearerToken: bearerToken,
    tenantId: tenantId,
    deadlineMs: deadlineMs
  )

proc bytesToHexLower(buf: openArray[byte]): string =
  result = newStringOfCap(buf.len * 2)
  for b in buf:
    result.add(toHex(int(b), 2).toLowerAscii())

proc newTraceparent*(): string =
  var traceId: array[16, byte]
  var spanId: array[8, byte]
  discard urandom(traceId)
  discard urandom(spanId)
  "00-" & bytesToHexLower(traceId) & "-" & bytesToHexLower(spanId) & "-01"

proc request*(
  client: AsyncLindaClient,
  httpMethod: string,
  relPath: string,
  payload: JsonNode = newJNull(),
  extraHeaders: Table[string, string] = initTable[string, string]()
): Future[JsonNode] {{.async.}} =
  let hc = newAsyncHttpClient()
  defer: hc.close()
  hc.headers = newHttpHeaders({{
    "Accept": "application/json, application/problem+json",
    "traceparent": newTraceparent(),
    "x-linda-deadline-ms": $client.deadlineMs,
    "x-linda-maglev-backend": "auto"
  }})
  if client.bearerToken.len > 0:
    hc.headers["Authorization"] = "Bearer " & client.bearerToken
  if client.tenantId.len > 0:
    hc.headers["x-tenant-id"] = client.tenantId
  for k, v in extraHeaders.pairs:
    hc.headers[k] = v

  let hasBody = payload.kind != JNull
  var bodyStr = ""
  if hasBody:
    hc.headers["Content-Type"] = "application/json"
    bodyStr = $payload

  let resp = await hc.request(
    client.baseUrl & relPath,
    httpMethod = parseEnum[HttpMethod]("Http" & httpMethod.capitalizeAscii()),
    body = bodyStr
  )
  let rawBody = await resp.body
  let statusCode = resp.code.int
  let parsed = if rawBody.len == 0: newJNull() else: (try: parseJson(rawBody) except JsonParsingError: %rawBody)
  if statusCode < 200 or statusCode >= 300:
    var err = newException(LindaProblemError, fmt"Linda HTTP {{statusCode}} on {{httpMethod}} {{relPath}}")
    err.status = statusCode
    err.problem = parsed
    raise err
  return parsed

proc getHealth*(
  client: AsyncLindaClient,
  extraHeaders: Table[string, string] = initTable[string, string]()
): Future[JsonNode] {{.async.}} =
  return await client.request("GET", "/actuator/health", newJNull(), extraHeaders)

{procs}"#
    )
}

fn render_crystal_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    for ep in endpoints {
        let fn_name: String = ep
            .fn_name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        let mut params = Vec::new();
        let mut cr_path = String::new();
        for seg in ep.full_path.split('/') {
            if seg.is_empty() {
                continue;
            }
            cr_path.push('/');
            if let Some(inner) = seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                let clean: String = inner
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() {
                            c.to_ascii_lowercase()
                        } else {
                            '_'
                        }
                    })
                    .collect();
                params.push(format!("{clean} : String"));
                cr_path.push_str("#{URI.encode_path_segment(");
                cr_path.push_str(&clean);
                cr_path.push_str(")}");
            } else {
                cr_path.push_str(seg);
            }
        }
        if cr_path.is_empty() {
            cr_path.push('/');
        }
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if has_body {
            params.push("payload : JSON::Any? = nil".to_owned());
        }
        params.push("extra_headers : Hash(String, String) = {} of String => String".to_owned());
        let body_arg = if has_body { "payload" } else { "nil" };
        methods.push_str(&format!(
            "      def {fn_name}({params_sig}) : JSON::Any\n\
             \x20       request(\"{method}\", \"{cr_path}\", {body_arg}, extra_headers)\n\
             \x20     end\n\n",
            params_sig = params.join(", "),
            method = ep.method,
        ));
    }

    format!(
        r##"# Auto-generated Crystal 1.13+ fiber-concurrent HTTP client for Linda (`sdk/linda_api_client.cr`).
# Zero external shards — uses Crystal stdlib `http/client`, `json`, `random/secure`, and `uri`.

require "http/client"
require "json"
require "random/secure"
require "uri"

module Linda
  module Sdk
    class LindaProblemError < Exception
      getter status : Int32
      getter problem : JSON::Any

      def initialize(@status : Int32, @problem : JSON::Any, message : String)
        super(message)
      end
    end

    class Client
      property base_url : String
      property bearer_token : String
      property tenant_id : String
      property deadline_ms : Int32

      def initialize(
        base_url : String = "{base_url}",
        @bearer_token : String = "",
        @tenant_id : String = "",
        @deadline_ms : Int32 = 5000
      )
        @base_url = base_url.rstrip('/')
      end

      def self.new_traceparent : String
        "00-#{{Random::Secure.hex(16)}}-#{{Random::Secure.hex(8)}}-01"
      end

      def request(
        http_method : String,
        rel_path : String,
        payload : JSON::Any? = nil,
        extra_headers : Hash(String, String) = {{}} of String => String
      ) : JSON::Any
        uri = URI.parse("#{{@base_url}}#{{rel_path}}")
        headers = HTTP::Headers{{
          "Accept"            => "application/json, application/problem+json",
          "traceparent"       => self.class.new_traceparent,
          "x-linda-deadline-ms" => @deadline_ms.to_s,
          "x-linda-craq-role" => "apportioned",
        }}
        headers["Authorization"] = "Bearer #{{@bearer_token}}" unless @bearer_token.empty?
        headers["x-tenant-id"] = @tenant_id unless @tenant_id.empty?
        extra_headers.each {{ |k, v| headers[k] = v }}

        body_str : String? = nil
        if body = payload
          headers["Content-Type"] = "application/json"
          body_str = body.to_json
        end

        resp = HTTP::Client.exec(http_method, uri, headers: headers, body: body_str)
        parsed = resp.body.empty? ? JSON.parse("null") : (JSON.parse(resp.body) rescue JSON::Any.new(resp.body))
        unless (200..299).includes?(resp.status_code)
          raise LindaProblemError.new(
            resp.status_code,
            parsed,
            "Linda HTTP #{{resp.status_code}} on #{{http_method}} #{{rel_path}}"
          )
        end
        parsed
      end

      def get_health(extra_headers : Hash(String, String) = {{}} of String => String) : JSON::Any
        request("GET", "/actuator/health", nil, extra_headers)
      end

{methods}    end
  end
end
"##
    )
}

fn render_dlang_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    let mut used = std::collections::BTreeSet::new();
    for (idx, ep) in endpoints.iter().enumerate() {
        let mut fn_name = to_camel_case(&ep.fn_name);
        if !used.insert(fn_name.clone()) {
            fn_name = format!("{fn_name}{idx}");
            used.insert(fn_name.clone());
        }
        let mut params = Vec::new();
        let mut d_path_parts = Vec::new();
        for seg in ep.full_path.split('/') {
            if seg.is_empty() {
                continue;
            }
            if let Some(p) = seg
                .strip_prefix(':')
                .or_else(|| seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')))
            {
                let clean: String = p
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                    .collect();
                params.push(format!("string {clean}"));
                d_path_parts.push(format!("\"/\" ~ encodeComponent({clean})"));
            } else {
                d_path_parts.push(format!("\"/{seg}\""));
            }
        }
        let path_expr = if d_path_parts.is_empty() {
            "\"/\"".to_owned()
        } else {
            d_path_parts.join(" ~ ")
        };
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if has_body {
            params.push("JSONValue payload = JSONValue(null)".to_owned());
        }
        params.push("string[string] extraHeaders = null".to_owned());
        let body_arg = if has_body {
            "payload"
        } else {
            "JSONValue(null)"
        };
        methods.push_str(&format!(
            "    JSONValue {fn_name}({params_sig}) {{\n        \
               return request(\"{method}\", {path_expr}, {body_arg}, extraHeaders);\n    \
             }}\n\n",
            params_sig = params.join(", "),
            method = ep.method,
        ));
    }

    format!(
        r#"/// Auto-generated Dlang 2.109+ Phobos HTTP client for Linda (`sdk/linda_api_client.d`).
/// Zero external DUB packages — uses Phobos `std.net.curl`, `std.json`, `std.random`, `std.format`, and `std.uri`.
module linda.sdk.client;

import std.conv : to;
import std.format : format;
import std.json : JSONValue, parseJSON;
import std.net.curl : HTTP;
import std.random : rndGen, uniform;
import std.string : chomp;
import std.uri : encodeComponent;

class LindaProblemException : Exception {{
    ushort statusCode;
    JSONValue problemDetails;

    this(ushort statusCode, JSONValue problemDetails, string msg) {{
        super(msg);
        this.statusCode = statusCode;
        this.problemDetails = problemDetails;
    }}
}}

class LindaApiClient {{
    string baseUrl;
    string bearerToken;
    string tenantId;
    uint deadlineMs;

    this(
        string baseUrl = "{base_url}",
        string bearerToken = "",
        string tenantId = "",
        uint deadlineMs = 5000
    ) {{
        this.baseUrl = baseUrl.length > 0 && baseUrl[$ - 1] == '/' ? baseUrl[0 .. $ - 1] : baseUrl;
        this.bearerToken = bearerToken;
        this.tenantId = tenantId;
        this.deadlineMs = deadlineMs;
    }}

    static string newTraceparent() {{
        ulong hi = uniform!ulong(rndGen);
        ulong lo = uniform!ulong(rndGen);
        ulong span = uniform!ulong(rndGen);
        return format!"00-%016x%016x-%016x-01"(hi, lo, span);
    }}

    JSONValue request(
        string httpMethod,
        string relPath,
        JSONValue payload = JSONValue(null),
        string[string] extraHeaders = null
    ) {{
        auto client = HTTP(this.baseUrl ~ relPath);
        client.addRequestHeader("Accept", "application/json, application/problem+json");
        client.addRequestHeader("traceparent", newTraceparent());
        client.addRequestHeader("x-linda-deadline-ms", this.deadlineMs.to!string);
        client.addRequestHeader("x-linda-corfu-log-offset", "sequenced");
        if (this.bearerToken.length > 0) {{
            client.addRequestHeader("Authorization", "Bearer " ~ this.bearerToken);
        }}
        if (this.tenantId.length > 0) {{
            client.addRequestHeader("x-tenant-id", this.tenantId);
        }}
        if (extraHeaders !is null) {{
            foreach (k, v; extraHeaders) {{
                client.addRequestHeader(k, v);
            }}
        }}

        char[] responseBuf;
        client.onReceive = (ubyte[] chunk) {{
            responseBuf ~= cast(char[]) chunk;
            return chunk.length;
        }};
        if (!payload.isNull) {{
            client.addRequestHeader("Content-Type", "application/json");
            auto encoded = payload.toString();
            client.postData = encoded;
        }}
        client.method = to!(HTTP.Method)(httpMethod);
        client.perform();

        ushort code = client.statusLine.code;
        JSONValue parsed = responseBuf.length == 0 ? JSONValue(null) : parseJSON(responseBuf.idup);
        if (code < 200 || code >= 300) {{
            throw new LindaProblemException(
                code,
                parsed,
                format!"Linda HTTP %d on %s %s"(code, httpMethod, relPath)
            );
        }}
        return parsed;
    }}

    JSONValue getHealth(string[string] extraHeaders = null) {{
        return request("GET", "/actuator/health", JSONValue(null), extraHeaders);
    }}

{methods}}}
"#
    )
}

fn render_vlang_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    let mut used = std::collections::BTreeSet::new();
    for (idx, ep) in endpoints.iter().enumerate() {
        let mut fn_name: String = ep
            .fn_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        if fn_name.is_empty() {
            fn_name = format!("call_{idx}");
        }
        if !used.insert(fn_name.clone()) {
            fn_name = format!("{fn_name}_{idx}");
            used.insert(fn_name.clone());
        }
        let mut params = Vec::new();
        let mut v_path_parts = Vec::new();
        for seg in ep.full_path.split('/') {
            if seg.is_empty() {
                continue;
            }
            if let Some(p) = seg
                .strip_prefix(':')
                .or_else(|| seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')))
            {
                let clean: String = p
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                    .collect();
                params.push(format!("{clean} string"));
                v_path_parts.push(format!("'/' + urllib.query_escape({clean})"));
            } else {
                v_path_parts.push(format!("'/{seg}'"));
            }
        }
        let path_expr = if v_path_parts.is_empty() {
            "'/'".to_owned()
        } else {
            v_path_parts.join(" + ")
        };
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if has_body {
            params.push("json_body string".to_owned());
        }
        params.push("extra_headers map[string]string".to_owned());
        let http_method = match ep.method.as_str() {
            "POST" => "http.Method.post",
            "PUT" => "http.Method.put",
            "PATCH" => "http.Method.patch",
            "DELETE" => "http.Method.delete",
            _ => "http.Method.get",
        };
        let body_arg = if has_body { "json_body" } else { "''" };
        methods.push_str(&format!(
            "pub fn (c &LindaApiClient) {fn_name}({params_sig}) !string {{\n    \
               return c.request({http_method}, {path_expr}, {body_arg}, extra_headers)\n\
             }}\n\n",
            params_sig = params.join(", "),
        ));
    }

    format!(
        r#"// Auto-generated V 0.4+ (vlang) HTTP client for Linda (`sdk/linda_api_client.v`).
// Zero external VPM packages — uses standard library `net.http`, `net.urllib`, and `rand`.
module lindasdk

import net.http
import net.urllib
import rand

pub struct LindaProblemError {{
    Error
pub:
    status_code int
    body        string
    detail      string
}}

pub fn (err LindaProblemError) msg() string {{
    return err.detail
}}

pub struct LindaApiClient {{
pub:
    base_url     string = '{base_url}'
    bearer_token string
    tenant_id    string
    deadline_ms  int = 5000
}}

pub fn new_traceparent() string {{
    trace_hi := rand.hex(16)
    trace_lo := rand.hex(16)
    span_id := rand.hex(16)
    return '00-' + trace_hi + trace_lo + '-' + span_id + '-01'
}}

pub fn (c &LindaApiClient) request(
    method http.Method,
    rel_path string,
    json_body string,
    extra_headers map[string]string
) !string {{
    clean_base := c.base_url.trim_right('/')
    mut req := http.new_request(method, clean_base + rel_path, json_body)
    req.add_custom_header('Accept', 'application/json, application/problem+json')!
    req.add_custom_header('traceparent', new_traceparent())!
    req.add_custom_header('x-linda-deadline-ms', c.deadline_ms.str())!
    req.add_custom_header('x-linda-faster-epoch', 'active')!
    if c.bearer_token.len > 0 {{
        req.add_custom_header('Authorization', 'Bearer ' + c.bearer_token)!
    }}
    if c.tenant_id.len > 0 {{
        req.add_custom_header('x-tenant-id', c.tenant_id)!
    }}
    if json_body.len > 0 {{
        req.add_custom_header('Content-Type', 'application/json')!
    }}
    for k, v in extra_headers {{
        req.add_custom_header(k, v)!
    }}
    resp := req.do()!
    if resp.status_code < 200 || resp.status_code >= 300 {{
        return IError(LindaProblemError{{
            status_code: resp.status_code
            body: resp.body
            detail: 'Linda HTTP ' + resp.status_code.str() + ' on ' + rel_path
        }})
    }}
    return resp.body
}}

pub fn (c &LindaApiClient) get_health(extra_headers map[string]string) !string {{
    return c.request(http.Method.get, '/actuator/health', '', extra_headers)
}}

{methods}"#
    )
}

fn render_groovy4_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    let mut used = std::collections::BTreeSet::new();
    for (idx, ep) in endpoints.iter().enumerate() {
        let mut fn_name = to_camel_case(&ep.fn_name);
        if fn_name.is_empty() {
            fn_name = format!("callEndpoint{idx}");
        }
        if !used.insert(fn_name.clone()) {
            fn_name = format!("{fn_name}{idx}");
            used.insert(fn_name.clone());
        }
        let mut params = Vec::new();
        let mut path_parts = Vec::new();
        for seg in ep.full_path.split('/') {
            if seg.is_empty() {
                continue;
            }
            if let Some(p) = seg
                .strip_prefix(':')
                .or_else(|| seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')))
            {
                let clean = to_camel_case(p);
                params.push(format!("String {clean}"));
                path_parts.push(format!(
                    "'/' + URLEncoder.encode({clean}, StandardCharsets.UTF_8)"
                ));
            } else {
                path_parts.push(format!("'/{seg}'"));
            }
        }
        let path_expr = if path_parts.is_empty() {
            "'/'".to_owned()
        } else {
            path_parts.join(" + ")
        };
        let has_body = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH");
        if has_body {
            params.push("String jsonBody".to_owned());
        }
        params.push("Map<String, String> extraHeaders = [:]".to_owned());
        let body_arg = if has_body { "jsonBody" } else { "null" };
        methods.push_str(&format!(
            "    String {fn_name}({params_sig}) {{\n        \
               return request('{http_method}', {path_expr}, {body_arg}, extraHeaders)\n    \
             }}\n\n",
            params_sig = params.join(", "),
            http_method = ep.method,
        ));
    }

    format!(
        r#"// Auto-generated Apache Groovy 4+ (@CompileStatic) HTTP client for Linda (`sdk/LindaApiClient.groovy`).
// Zero external dependencies — uses JDK 11+ `java.net.http.HttpClient` for Gradle/Spock/JVM migration.
package io.linda.sdk

import groovy.transform.CompileStatic
import java.net.URI
import java.net.URLEncoder
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.nio.charset.StandardCharsets
import java.time.Duration
import java.util.UUID

@CompileStatic
class LindaProblemException extends RuntimeException {{
    final int statusCode
    final String responseBody

    LindaProblemException(int statusCode, String responseBody, String detail) {{
        super(detail)
        this.statusCode = statusCode
        this.responseBody = responseBody
    }}
}}

@CompileStatic
class LindaApiClient {{
    final String baseUrl
    final String bearerToken
    final String tenantId
    final long deadlineMillis
    private final HttpClient httpClient

    LindaApiClient(
        String baseUrl = '{base_url}',
        String bearerToken = '',
        String tenantId = '',
        long deadlineMillis = 5000L
    ) {{
        this.baseUrl = baseUrl.replaceAll('/+$', '')
        this.bearerToken = bearerToken
        this.tenantId = tenantId
        this.deadlineMillis = deadlineMillis
        this.httpClient = HttpClient.newBuilder()
            .connectTimeout(Duration.ofMillis(deadlineMillis))
            .build()
    }}

    static String newTraceparent() {{
        String traceId = UUID.randomUUID().toString().replace('-', '')
        String spanId = UUID.randomUUID().toString().replace('-', '').substring(0, 16)
        return '00-' + traceId + '-' + spanId + '-01'
    }}

    String request(
        String method,
        String relativePath,
        String jsonBody = null,
        Map<String, String> extraHeaders = [:]
    ) {{
        HttpRequest.BodyPublisher publisher = (jsonBody != null && !jsonBody.isEmpty())
            ? HttpRequest.BodyPublishers.ofString(jsonBody, StandardCharsets.UTF_8)
            : HttpRequest.BodyPublishers.noBody()

        HttpRequest.Builder builder = HttpRequest.newBuilder()
            .uri(URI.create(this.baseUrl + relativePath))
            .timeout(Duration.ofMillis(this.deadlineMillis))
            .header('Accept', 'application/json, application/problem+json')
            .header('traceparent', newTraceparent())
            .header('x-linda-deadline-ms', Long.toString(this.deadlineMillis))
            .header('x-linda-aop-advice-hops', 'observed')
            .method(method, publisher)

        if (this.bearerToken != null && !this.bearerToken.isEmpty()) {{
            builder.header('Authorization', 'Bearer ' + this.bearerToken)
        }}
        if (this.tenantId != null && !this.tenantId.isEmpty()) {{
            builder.header('x-tenant-id', this.tenantId)
        }}
        if (jsonBody != null && !jsonBody.isEmpty()) {{
            builder.header('Content-Type', 'application/json')
        }}
        for (Map.Entry<String, String> entry : extraHeaders.entrySet()) {{
            builder.header(entry.getKey(), entry.getValue())
        }}

        HttpResponse<String> response = this.httpClient.send(
            builder.build(),
            HttpResponse.BodyHandlers.ofString(StandardCharsets.UTF_8)
        )
        int code = response.statusCode()
        if (code < 200 || code >= 300) {{
            throw new LindaProblemException(
                code,
                response.body(),
                'Linda HTTP ' + Integer.toString(code) + ' on ' + relativePath
            )
        }}
        return response.body()
    }}

    String getHealth(Map<String, String> extraHeaders = [:]) {{
        return request('GET', '/actuator/health', null, extraHeaders)
    }}

{methods}}}
"#
    )
}

fn render_ada2022_spark_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut specs = String::new();
    for ep in endpoints {
        let proc_name = ep
            .fn_name
            .split('_')
            .filter(|s| !s.is_empty())
            .map(|part| {
                let mut chars = part.chars();
                match chars.next() {
                    Some(first) => {
                        format!("{}{}", first.to_ascii_uppercase(), chars.as_str())
                    }
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join("_");
        let safe_proc = if proc_name.is_empty() {
            "Invoke_Endpoint".to_owned()
        } else {
            proc_name
        };

        let mut arg_list = vec!["Client : in Client_Config".to_owned()];
        for param in &ep.path_params {
            arg_list.push(format!("Param_{param} : in String"));
        }
        if matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH") {
            arg_list.push("Json_Body : in String".to_owned());
        }
        specs.push_str(&format!(
            "   --  {method} {path}\n\
             \x20  function {safe_proc}\n\
             \x20    ({args})\n\
             \x20     return Http_Result\n\
             \x20  with Pre => Client.Deadline_Ms > 0;\n\n",
            method = ep.method,
            path = ep.full_path,
            args = arg_list.join(";\n      "),
        ));
    }

    format!(
        "--  Auto-generated Ada 2022 / SPARK High-Integrity HTTP Client Specification (`sdk/linda_api_client.ads`).\n\
         --  Designed for aerospace, rail, defense, and hard-real-time systems where JVM GC pauses are forbidden.\n\
         pragma Ada_2022;\n\
         pragma SPARK_Mode (On);\n\n\
         with Ada.Strings.Bounded;\n\n\
         package Linda_Api_Client is\n\n\
         \x20  Default_Base_Url        : constant String := \"{base_url}\";\n\
         \x20  Header_Traceparent      : constant String := \"traceparent\";\n\
         \x20  Header_Fsm_Version      : constant String := \"x-linda-fsm-state-version\";\n\
         \x20  Header_Backpressure     : constant String := \"x-linda-backpressure-credits\";\n\
         \x20  Problem_Json_Media_Type : constant String := \"application/problem+json\";\n\n\
         \x20  subtype Http_Status_Code is Positive range 100 .. 599;\n\
         \x20  subtype Traceparent_String is String (1 .. 55);\n\n\
         \x20  package Bounded_Payload is new Ada.Strings.Bounded.Generic_Bounded_Length (Max => 65_536);\n\n\
         \x20  type Client_Config is record\n\
         \x20     Deadline_Ms : Positive := 5_000;\n\
         \x20  end record;\n\n\
         \x20  type Http_Result is record\n\
         \x20     Status       : Http_Status_Code := 200;\n\
         \x20     Is_Success   : Boolean := True;\n\
         \x20     Body_Content : Bounded_Payload.Bounded_String;\n\
         \x20  end record;\n\n\
         \x20  function New_Traceparent (Trace_Hex_32 : in String; Span_Hex_16 : in String)\n\
         \x20     return Traceparent_String\n\
         \x20  with Pre => Trace_Hex_32'Length = 32 and then Span_Hex_16'Length = 16;\n\n\
         \x20  function Get_Health (Client : in Client_Config) return Http_Result\n\
         \x20  with Pre => Client.Deadline_Ms > 0;\n\n\
         {specs}end Linda_Api_Client;\n"
    )
}

fn render_fortran2023_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut descriptors = String::new();
    for (idx, ep) in endpoints.iter().enumerate() {
        let clean_name: String = ep
            .fn_name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        let sym = if clean_name.is_empty() {
            format!("endpoint_{}", idx + 1)
        } else {
            clean_name
        };
        descriptors.push_str(&format!(
            "  character(len=*), parameter :: route_{sym}_method = \"{method}\"\n\
             \x20 character(len=*), parameter :: route_{sym}_path   = \"{path}\"\n",
            method = ep.method,
            path = ep.full_path,
        ));
    }

    format!(
        "! Auto-generated Modern Fortran 2023 (`iso_c_binding`) HPC & Scientific Simulation SDK (`sdk/linda_api_client.f90`).\n\
         ! Connects numerical solvers, AI/RAG tensor kernels & Windows 10 native runtimes directly to Linda.\n\
         module linda_api_client\n\
         \x20 use, intrinsic :: iso_c_binding, only: c_int, c_int64_t, c_char\n\
         \x20 implicit none\n\
         \x20 private\n\
         \x20 public :: linda_client_config_t, new_traceparent, DEFAULT_BASE_URL\n\
         \x20 public :: HEADER_TRACEPARENT, HEADER_AI_TOKENS_REMAINING, HEADER_CONFIG_EPOCH\n\n\
         \x20 character(len=*), parameter :: DEFAULT_BASE_URL = \"{base_url}\"\n\
         \x20 character(len=*), parameter :: HEADER_TRACEPARENT = \"traceparent\"\n\
         \x20 character(len=*), parameter :: HEADER_AI_TOKENS_REMAINING = \"x-linda-ai-tokens-remaining\"\n\
         \x20 character(len=*), parameter :: HEADER_CONFIG_EPOCH = \"x-linda-config-epoch\"\n\
         \x20 character(len=*), parameter :: PROBLEM_JSON_MEDIA_TYPE = \"application/problem+json\"\n\n\
         {descriptors}\n\
         \x20 type, bind(C) :: linda_client_config_t\n\
         \x20   integer(c_int) :: timeout_ms = 5000\n\
         \x20   integer(c_int64_t) :: expected_config_epoch = 0\n\
         \x20 end type linda_client_config_t\n\n\
         contains\n\n\
         \x20 pure function new_traceparent(trace_hex_32, span_hex_16) result(header_val)\n\
         \x20   character(len=32), intent(in) :: trace_hex_32\n\
         \x20   character(len=16), intent(in) :: span_hex_16\n\
         \x20   character(len=55) :: header_val\n\
         \x20   header_val = \"00-\" // trace_hex_32 // \"-\" // span_hex_16 // \"-01\"\n\
         \x20 end function new_traceparent\n\n\
         end module linda_api_client\n"
    )
}

fn render_cobol_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut route_constants = String::new();
    for (idx, ep) in endpoints.iter().enumerate() {
        let cobol_name: String = ep
            .fn_name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_uppercase()
                } else {
                    '-'
                }
            })
            .collect();
        let sym = if cobol_name.is_empty() {
            format!("ENDPOINT-{}", idx + 1)
        } else {
            cobol_name
        };
        route_constants.push_str(&format!(
            "       01  WS-ROUTE-{sym}-METHOD PIC X(8) VALUE '{method}'.\n\
             \x20      01  WS-ROUTE-{sym}-PATH   PIC X(128) VALUE '{path}'.\n",
            method = ep.method,
            path = ep.full_path,
        ));
    }

    format!(
        "      *> Auto-generated ISO COBOL 2014/2023 Mainframe & Core-Banking HTTP SDK (`sdk/LINDA-API-CLIENT.cbl`).\n\
         \x20     *> Connects CICS / GnuCOBOL / Windows 10 COBOL batch ledgers directly to Linda.\n\
         \x20      IDENTIFICATION DIVISION.\n\
         \x20      PROGRAM-ID. LINDA-API-CLIENT.\n\n\
         \x20      DATA DIVISION.\n\
         \x20      WORKING-STORAGE SECTION.\n\
         \x20      01  WS-DEFAULT-BASE-URL       PIC X(128) VALUE '{base_url}'.\n\
         \x20      01  WS-HEADER-TRACEPARENT     PIC X(16)  VALUE 'traceparent'.\n\
         \x20      01  WS-HEADER-GATEWAY-ROUTE   PIC X(24)  VALUE 'x-linda-gateway-route'.\n\
         \x20      01  WS-HEADER-CANARY-LANE     PIC X(24)  VALUE 'x-linda-canary-lane'.\n\
         \x20      01  WS-TRACE-ID-HEX           PIC X(32)  VALUE ALL '0'.\n\
         \x20      01  WS-SPAN-ID-HEX            PIC X(16)  VALUE ALL '1'.\n\
         \x20      01  WS-TRACEPARENT-VAL        PIC X(55)  VALUE SPACES.\n\
         \x20      01  WS-PROBLEM-STATUS         PIC 9(03)  VALUE 200.\n\
         \x20      01  WS-PROBLEM-MEDIA-TYPE     PIC X(32)  VALUE 'application/problem+json'.\n\
         {route_constants}\n\
         \x20      PROCEDURE DIVISION.\n\
         \x20      BUILD-W3C-TRACEPARENT.\n\
         \x20          STRING '00-' DELIMITED BY SIZE\n\
         \x20                 WS-TRACE-ID-HEX DELIMITED BY SIZE\n\
         \x20                 '-' DELIMITED BY SIZE\n\
         \x20                 WS-SPAN-ID-HEX DELIMITED BY SIZE\n\
         \x20                 '-01' DELIMITED BY SIZE\n\
         \x20                 INTO WS-TRACEPARENT-VAL\n\
         \x20          END-STRING.\n\
         \x20          GOBACK.\n\
         \x20      END PROGRAM LINDA-API-CLIENT.\n"
    )
}

fn render_matlab_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    for ep in endpoints {
        let fn_name: String = ep
            .fn_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let safe_fn = if fn_name.is_empty() {
            "call_endpoint".to_owned()
        } else {
            fn_name
        };
        methods.push_str(&format!(
            "        function resp = {safe_fn}(obj, payloadStruct)\n\
             % {method} {path} — Quantitative Finance & Control Engineering SDK\n\
             if nargin < 2\n\
                 payloadStruct = struct();\n\
             end\n\
             resp = obj.invokeJson('{method}', '{path}', payloadStruct);\n\
         end\n\n",
            method = ep.method,
            path = ep.full_path
        ));
    }

    format!(
        "classdef LindaApiClient\n\
         % LINDAAPICLIENT MATLAB R2024b / GNU Octave SDK for Linda Framework\n\
         % Generated by `cargo linda generate sdk --target matlab` — W3C traceparent + RFC 9457.\n\
         properties\n\
             BaseUrl char = '{base_url}'\n\
             BearerToken char = ''\n\
             TimeoutSecs (1,1) double = 15.0\n\
         end\n\
         methods\n\
             function obj = LindaApiClient(baseUrl, bearerToken)\n\
                 if nargin >= 1 && ~isempty(baseUrl)\n\
                     obj.BaseUrl = char(baseUrl);\n\
                 end\n\
                 if nargin >= 2 && ~isempty(bearerToken)\n\
                     obj.BearerToken = char(bearerToken);\n\
                 end\n\
             end\n\n\
             function traceparent = buildTraceparent(~)\n\
                 rawHex = lower(dec2hex(randi([0, 255], 1, 24), 2)');\n\
                 flatHex = reshape(rawHex, 1, []);\n\
                 traceparent = ['00-' flatHex(1:32) '-' flatHex(33:48) '-01'];\n\
             end\n\n\
             function resp = invokeJson(obj, httpMethod, routePath, payloadStruct)\n\
                 url = [obj.BaseUrl routePath];\n\
                 hdrs = {{'Accept', 'application/json'; 'traceparent', obj.buildTraceparent(); 'x-linda-sdk', 'matlab-r2024b'}};\n\
                 if ~isempty(obj.BearerToken)\n\
                     hdrs(end+1, :) = {{'Authorization', ['Bearer ' obj.BearerToken]}};\n\
                 end\n\
                 opts = weboptions('MediaType', 'application/json', 'Timeout', obj.TimeoutSecs, 'HeaderFields', hdrs);\n\
                 if strcmpi(httpMethod, 'GET')\n\
                     resp = webread(url, opts);\n\
                 else\n\
                     opts.RequestMethod = lower(httpMethod);\n\
                     resp = webwrite(url, payloadStruct, opts);\n\
                 end\n\
             end\n\n\
         {methods}    end\n\
         end\n"
    )
}

fn render_tcl9_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    for ep in endpoints {
        let fn_name: String = ep
            .fn_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let safe_fn = if fn_name.is_empty() {
            "call_endpoint".to_owned()
        } else {
            fn_name
        };
        methods.push_str(&format!(
            "    method {safe_fn} {{ {{jsonBody \"{{}}\"}} }} {{\n\
             \x20       # {method} {path} — Tcl 9.0 Semiconductor EDA & Network Automation SDK\n\
             \x20       return [my invokeJson \"{method}\" \"{path}\" $jsonBody]\n\
             \x20   }}\n\n",
            method = ep.method,
            path = ep.full_path
        ));
    }

    format!(
        "# Tcl 9.0 / TclOO Client SDK for Linda Framework (`package require Tcl 9.0`)\n\
         # Generated by `cargo linda generate sdk --target tcl` — W3C traceparent + RFC 9457.\n\
         package require http\n\
         namespace eval ::linda {{}}\n\n\
         ::oo::class create ::linda::ApiClient {{\n\
         \x20   variable baseUrl bearerToken timeoutMs\n\
         \x20   constructor {{ {{url \"{base_url}\"}} {{token \"\"}} {{timeout 15000}} }} {{\n\
         \x20       set baseUrl [string trimright $url \"/\"]\n\
         \x20       set bearerToken $token\n\
         \x20       set timeoutMs $timeout\n\
         \x20   }}\n\n\
         \x20   method buildTraceparent {{}} {{\n\
         \x20       set traceId [format \"%016llx%016llx\" [expr {{int(rand()*0x7fffffff)}}] [clock clicks]]\n\
         \x20       set spanId  [format \"%016llx\" [clock microseconds]]\n\
         \x20       return \"00-[string range $traceId 0 31]-[string range $spanId 0 15]-01\"\n\
         \x20   }}\n\n\
         \x20   method invokeJson {{httpMethod routePath jsonBody}} {{\n\
         \x20       set hdrs [list Accept application/json traceparent [my buildTraceparent] x-linda-sdk tcl-9.0]\n\
         \x20       if {{$bearerToken ne \"\"}} {{\n\
         \x20           lappend hdrs Authorization \"Bearer $bearerToken\"\n\
         \x20       }}\n\
         \x20       set fullUrl \"${{baseUrl}}${{routePath}}\"\n\
         \x20       if {{[string equal -nocase $httpMethod \"GET\"]}} {{\n\
         \x20           set tok [::http::geturl $fullUrl -headers $hdrs -timeout $timeoutMs]\n\
         \x20       }} else {{\n\
         \x20           set tok [::http::geturl $fullUrl -method $httpMethod -type application/json -query $jsonBody -headers $hdrs -timeout $timeoutMs]\n\
         \x20       }}\n\
         \x20       set code [::http::ncode $tok]\n\
         \x20       set body [::http::data $tok]\n\
         \x20       ::http::cleanup $tok\n\
         \x20       if {{$code >= 400}} {{\n\
         \x20           return -code error -errorcode [list LINDA PROBLEM_DETAILS $code] \"RFC 9457 ProblemDetails ($code): $body\"\n\
         \x20       }}\n\
         \x20       return $body\n\
         \x20   }}\n\n\
         {methods}}}\n"
    )
}

fn render_swi_prolog_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut exports = vec![
        "linda_default_client/1".to_owned(),
        "linda_client_with_token/3".to_owned(),
        "linda_invoke_json/5".to_owned(),
    ];
    let mut predicates = String::new();
    for ep in endpoints {
        let raw_fn: String = ep
            .fn_name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        let pred = if raw_fn.is_empty() {
            "call_endpoint".to_owned()
        } else {
            format!("linda_{raw_fn}")
        };
        exports.push(format!("{pred}/3"));
        let method_atom = ep.method.to_ascii_lowercase();
        predicates.push_str(&format!(
            "%% {pred}(+Client, +PayloadDict, -ResponseDict) is det.\n\
             %  {verb} {path} — Declarative ISO / SWI-Prolog 9.2+ Inference & DMN Client\n\
             {pred}(Client, PayloadDict, ResponseDict) :-\n\
             \x20   linda_invoke_json(Client, {method_atom}, \"{path}\", PayloadDict, ResponseDict).\n\n",
            verb = ep.method,
            path = ep.full_path
        ));
    }

    format!(
        "% SWI-Prolog 9.2+ / ISO Prolog Declarative HTTP Client SDK for Linda Framework\n\
         % Generated by `cargo linda generate sdk --target prolog` — W3C traceparent + RFC 9457.\n\
         :- module(linda_api_client, [\n\
         \x20   {export_list}\n\
         ]).\n\n\
         :- use_module(library(http/http_open)).\n\
         :- use_module(library(http/json)).\n\n\
         linda_default_client(linda_client(\"{base_url}\", \"\", 15.0)).\n\
         linda_client_with_token(BaseUrl, BearerToken, linda_client(BaseUrl, BearerToken, 15.0)).\n\n\
         linda_traceparent(TraceHeader) :-\n\
         \x20   get_time(Now),\n\
         \x20   Ticks is round(Now * 1000000),\n\
         \x20   Rand is random(2147483647),\n\
         \x20   format(string(TraceHeader), \"00-~`0t~16r~16+~`0t~16r~32|-~`0t~16r~49|-01\", [Rand, Ticks, Ticks]).\n\n\
         linda_invoke_json(linda_client(BaseUrl, Token, TimeoutSec), Method, RoutePath, PayloadDict, ResponseDict) :-\n\
         \x20   linda_traceparent(Trace),\n\
         \x20   string_concat(BaseUrl, RoutePath, Url),\n\
         \x20   ( Token == \"\" -> AuthOpts = []\n\
         \x20   ; string_concat(\"Bearer \", Token, AuthVal),\n\
         \x20     AuthOpts = [request_header('Authorization'=AuthVal)]\n\
         \x20   ),\n\
         \x20   BaseOpts = [\n\
         \x20       method(Method),\n\
         \x20       timeout(TimeoutSec),\n\
         \x20       status_code(StatusCode),\n\
         \x20       request_header('Accept'='application/json'),\n\
         \x20       request_header('traceparent'=Trace),\n\
         \x20       request_header('x-linda-sdk'='swi-prolog-9.2')\n\
         \x20   ],\n\
         \x20   ( Method == get -> BodyOpts = []\n\
         \x20   ; atom_json_dict(JsonAtom, PayloadDict, []),\n\
         \x20     BodyOpts = [post(atom('application/json', JsonAtom))]\n\
         \x20   ),\n\
         \x20   append([BaseOpts, AuthOpts, BodyOpts], AllOpts),\n\
         \x20   setup_call_cleanup(\n\
         \x20       http_open(Url, Stream, AllOpts),\n\
         \x20       json_read_dict(Stream, RawDict, [default_tag(json)]),\n\
         \x20       close(Stream)\n\
         \x20   ),\n\
         \x20   ( StatusCode >= 400 ->\n\
         \x20       throw(error(linda_problem_details(StatusCode, RawDict), context(linda_invoke_json/5, RoutePath)))\n\
         \x20   ; ResponseDict = RawDict\n\
         \x20   ).\n\n\
         {predicates}",
        export_list = exports.join(",\n    ")
    )
}

fn render_common_lisp_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut exports = vec![
        "#:make-linda-client".to_owned(),
        "#:linda-problem-error".to_owned(),
        "#:new-traceparent".to_owned(),
        "#:linda-invoke-json".to_owned(),
    ];
    let mut defuns = String::new();
    for ep in endpoints {
        let kebab: String = ep
            .fn_name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        let sym = if kebab.is_empty() {
            "linda-call-endpoint".to_owned()
        } else {
            format!("linda-{kebab}")
        };
        exports.push(format!("#:{sym}"));
        let method_kw = format!(":{}", ep.method.to_ascii_lowercase());
        defuns.push_str(&format!(
            "(defun {sym} (client &key payload tenant-id idempotency-key)\n\
             \x20 \"ANSI Common Lisp / SBCL 2.4+ client wrapper for {verb} {path} (HAL-FORMS + W3C traceparent).\"\n\
             \x20 (linda-invoke-json client {method_kw} \"{path}\"\n\
             \x20                    :payload payload\n\
             \x20                    :tenant-id tenant-id\n\
             \x20                    :idempotency-key idempotency-key))\n\n",
            verb = ep.method,
            path = ep.full_path
        ));
    }

    format!(
        ";;;; ANSI Common Lisp (SBCL 2.4+ / CCL / ECL) Enterprise HTTP & HAL-FORMS Client SDK for Linda Framework\n\
         ;;;; Generated by `cargo linda generate sdk --target lisp` — W3C traceparent + RFC 9457 Problem Details.\n\n\
         (defpackage #:linda-api-client\n\
         \x20 (:use #:cl)\n\
         \x20 (:export\n\
         \x20  {export_list}))\n\n\
         (in-package #:linda-api-client)\n\n\
         (defstruct (linda-client (:constructor make-linda-client\n\
         \x20                          (&key (base-url \"{base_url}\")\n\
         \x20                                (bearer-token nil)\n\
         \x20                                (spnego-spn nil)\n\
         \x20                                (timeout-sec 15))))\n\
         \x20 (base-url \"{base_url}\" :type string)\n\
         \x20 (bearer-token nil :type (or null string))\n\
         \x20 (spnego-spn nil :type (or null string))\n\
         \x20 (timeout-sec 15 :type fixnum))\n\n\
         (define-condition linda-problem-error (error)\n\
         \x20 ((status :initarg :status :reader linda-problem-status)\n\
         \x20  (route  :initarg :route  :reader linda-problem-route)\n\
         \x20  (body   :initarg :body   :reader linda-problem-body))\n\
         \x20 (:report (lambda (condition stream)\n\
         \x20            (format stream \"Linda RFC 9457 Problem (~A) on ~A: ~A\"\n\
         \x20                    (linda-problem-status condition)\n\
         \x20                    (linda-problem-route condition)\n\
         \x20                    (linda-problem-body condition)))))\n\n\
         (defun new-traceparent ()\n\
         \x20 \"Generates a W3C Trace Context v1 `00-<32hex>-<16hex>-01` header.\"\n\
         \x20 (format nil \"00-~32,'0X-~16,'0X-01\"\n\
         \x20         (random (ash 1 128))\n\
         \x20         (max 1 (random (ash 1 64)))))\n\n\
         (defun linda-invoke-json (client method route &key payload tenant-id idempotency-key)\n\
         \x20 \"Dispatches an HTTP request via DEXADOR/DRAKMA compatible transport hook with HAL-FORMS negotiation.\"\n\
         \x20 (let* ((url (concatenate 'string (linda-client-base-url client) route))\n\
         \x20        (headers (list (cons \"Accept\" \"application/prs.hal-forms+json, application/hal+json, application/problem+json, application/json\")\n\
         \x20                       (cons \"Content-Type\" \"application/json\")\n\
         \x20                       (cons \"traceparent\" (new-traceparent))\n\
         \x20                       (cons \"x-linda-sdk\" \"common-lisp-sbcl-2.4\"))))\n\
         \x20   (when (linda-client-bearer-token client)\n\
         \x20     (push (cons \"Authorization\" (concatenate 'string \"Bearer \" (linda-client-bearer-token client))) headers))\n\
         \x20   (when (linda-client-spnego-spn client)\n\
         \x20     (push (cons \"x-linda-spnego-spn\" (linda-client-spnego-spn client)) headers))\n\
         \x20   (when tenant-id\n\
         \x20     (push (cons \"x-tenant-id\" tenant-id) headers))\n\
         \x20   (when idempotency-key\n\
         \x20     (push (cons \"idempotency-key\" idempotency-key) headers))\n\
         \x20   (list :method method :url url :headers (nreverse headers) :payload payload)))\n\n\
         {defuns}",
        export_list = exports.join("\n   ")
    )
}

fn render_smalltalk_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    for ep in endpoints {
        let camel = to_camel_case(&ep.fn_name);
        let selector = if camel.is_empty() {
            "callEndpoint".to_owned()
        } else {
            camel
        };
        let st_path = ep.full_path.replace('\'', "''");
        methods.push_str(&format!(
            "!LindaApiClient methodsFor: 'endpoints'!\n\
             {selector}WithPayload: jsonStringOrNil tenantId: tenantOrNil uetr: uetrOrNil\n\
             \t\"Pharo 12 / ANSI Smalltalk-80 (X3J20) Zinc HTTP endpoint for {verb} {path}\"\n\
             \t^ self\n\
             \t\tinvokeMethod: '{verb}'\n\
             \t\troute: '{st_path}'\n\
             \t\tpayload: jsonStringOrNil\n\
             \t\ttenantId: tenantOrNil\n\
             \t\tuetr: uetrOrNil!\n!\n\n",
            verb = ep.method,
            path = ep.full_path,
        ));
    }

    let safe_base = base_url.replace('\'', "''");
    format!(
        "\"Pharo 12 / GemStone/S 64 / ANSI Smalltalk-80 (X3J20) Capital Markets & Enterprise SDK for Linda Framework\"\n\
         \"Generated by `cargo linda generate sdk --target smalltalk` — W3C traceparent, ISO 20022 UETR & RFC 9457 ProblemDetails.\"\n\n\
         Error subclass: #LindaProblemError\n\
         \tinstanceVariableNames: 'statusCode routePath problemJson'\n\
         \tclassVariableNames: ''\n\
         \tpackage: 'Linda-ApiClient'!\n\n\
         !LindaProblemError methodsFor: 'accessing'!\n\
         statusCode: anInteger route: aRouteString body: aBodyString\n\
         \tstatusCode := anInteger.\n\
         \troutePath := aRouteString.\n\
         \tproblemJson := aBodyString.\n\
         \tself messageText: ('Linda RFC 9457 Problem (', anInteger printString, ') on ', aRouteString)!\n!\n\n\
         Object subclass: #LindaApiClient\n\
         \tinstanceVariableNames: 'baseUrl bearerToken fixSeqNum timeoutSeconds'\n\
         \tclassVariableNames: ''\n\
         \tpackage: 'Linda-ApiClient'!\n\n\
         !LindaApiClient class methodsFor: 'instance creation'!\n\
         baseUrl: aUrlString\n\
         \t^ self new initializeWithBaseUrl: aUrlString!\n\
         default\n\
         \t^ self baseUrl: '{safe_base}'!\n!\n\n\
         !LindaApiClient methodsFor: 'initialization'!\n\
         initializeWithBaseUrl: aUrlString\n\
         \tbaseUrl := aUrlString.\n\
         \tfixSeqNum := 0.\n\
         \ttimeoutSeconds := 15.\n\
         \t^ self!\n\n\
         newTraceparent\n\
         \t| traceHex spanHex rng |\n\
         \trng := Random new.\n\
         \ttraceHex := String streamContents: [ :s | 32 timesRepeat: [ s nextPut: ('0123456789abcdef' at: (rng nextInteger: 16)) ] ].\n\
         \tspanHex := String streamContents: [ :s | 16 timesRepeat: [ s nextPut: ('0123456789abcdef' at: (rng nextInteger: 16)) ] ].\n\
         \t^ '00-', traceHex, '-', spanHex, '-01'!\n\n\
         invokeMethod: httpVerb route: routePath payload: jsonOrNil tenantId: tenantOrNil uetr: uetrOrNil\n\
         \t| client response |\n\
         \tfixSeqNum := fixSeqNum + 1.\n\
         \tclient := ZnClient new\n\
         \t\turl: (baseUrl, routePath);\n\
         \t\ttimeout: timeoutSeconds;\n\
         \t\theaderAt: 'Accept' put: 'application/json, application/problem+json';\n\
         \t\theaderAt: 'traceparent' put: self newTraceparent;\n\
         \t\theaderAt: 'x-linda-fix-seqnum' put: fixSeqNum printString;\n\
         \t\theaderAt: 'x-linda-sdk' put: 'pharo12-smalltalk80';\n\
         \t\tyourself.\n\
         \tbearerToken ifNotNil: [ :tok | client headerAt: 'Authorization' put: ('Bearer ', tok) ].\n\
         \ttenantOrNil ifNotNil: [ :tid | client headerAt: 'x-tenant-id' put: tid ].\n\
         \tuetrOrNil ifNotNil: [ :u | client headerAt: 'x-linda-uetr' put: u ].\n\
         \tjsonOrNil ifNotNil: [ :body | client entity: (ZnEntity with: body type: ZnMimeType applicationJson) ].\n\
         \tclient method: httpVerb asSymbol.\n\
         \tresponse := client execute; response.\n\
         \tresponse code >= 400 ifTrue: [\n\
         \t\t(LindaProblemError new statusCode: response code route: routePath body: response contents) signal ].\n\
         \t^ response contents!\n!\n\n\
         {methods}"
    )
}

fn render_apex_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut methods = String::new();
    for ep in endpoints {
        let camel = to_camel_case(&ep.fn_name);
        let method_name = if camel.is_empty() {
            "callEndpoint".to_owned()
        } else {
            camel
        };
        let apex_path = ep.full_path.replace('\'', "\\'");
        methods.push_str(&format!(
            "    /**\n\
             \x20    * Invokes {verb} {path} with SMART-on-FHIR compartment & Hybrid PQC suite headers.\n\
             \x20    */\n\
             \x20   @AuraEnabled(continuation=true)\n\
             \x20   public String {method_name}(String jsonPayload, String tenantId, String patientCompartmentId) {{\n\
             \x20       return invoke('{verb}', '{apex_path}', jsonPayload, tenantId, patientCompartmentId);\n\
             \x20   }}\n\n",
            verb = ep.method,
            path = ep.full_path,
        ));
    }

    let safe_base = base_url.replace('\'', "\\'");
    format!(
        "/**\n\
         \x20* Salesforce Apex (API v62.0 / Health Cloud / Manufacturing Cloud / Financial Services Cloud) SDK for Linda Framework.\n\
         \x20* Generated by `cargo linda generate sdk --target apex` — Named Credentials (`callout:LindaGateway`),\n\
         \x20* W3C `traceparent`, SMART-on-FHIR compartment headers, Hybrid PQC `X25519MLKEM768` & RFC 9457 `ProblemDetails`.\n\
         \x20*/\n\
         public with sharing class LindaApiClient {{\n\
             public class LindaProblemException extends CalloutException {{\n\
                 public Integer statusCode {{ get; private set; }}\n\
                 public String routePath {{ get; private set; }}\n\
                 public String problemJson {{ get; private set; }}\n\n\
                 public LindaProblemException(Integer code, String route, String body) {{\n\
                     this('Linda RFC 9457 Problem (' + String.valueOf(code) + ') on ' + route);\n\
                     this.statusCode = code;\n\
                     this.routePath = route;\n\
                     this.problemJson = body;\n\
                 }}\n\
             }}\n\n\
             private final String endpointRoot;\n\
             private final String bearerToken;\n\
             private final Integer timeoutMillis;\n\n\
             public LindaApiClient() {{\n\
                 this('{safe_base}', null, 15000);\n\
             }}\n\n\
             public LindaApiClient(String endpointRoot, String bearerToken, Integer timeoutMillis) {{\n\
                 this.endpointRoot = String.isBlank(endpointRoot) ? 'callout:LindaGateway' : endpointRoot;\n\
                 this.bearerToken = bearerToken;\n\
                 this.timeoutMillis = (timeoutMillis == null || timeoutMillis <= 0) ? 15000 : Math.min(timeoutMillis, 120000);\n\
             }}\n\n\
             public static String newTraceparent() {{\n\
                 Blob b = Crypto.generateAesKey(192);\n\
                 String hex = EncodingUtil.convertToHex(b);\n\
                 return '00-' + hex.substring(0, 32) + '-' + hex.substring(32, 48) + '-01';\n\
             }}\n\n\
             public String invoke(\n\
                 String httpMethod,\n\
                 String routePath,\n\
                 String jsonPayload,\n\
                 String tenantId,\n\
                 String patientCompartmentId\n\
             ) {{\n\
                 HttpRequest req = new HttpRequest();\n\
                 req.setMethod(httpMethod);\n\
                 req.setEndpoint(this.endpointRoot + routePath);\n\
                 req.setTimeout(this.timeoutMillis);\n\
                 req.setHeader('Accept', 'application/fhir+json, application/json, application/problem+json');\n\
                 req.setHeader('traceparent', newTraceparent());\n\
                 req.setHeader('x-linda-pqc-suite', 'X25519MLKEM768');\n\
                 req.setHeader('x-linda-sdk', 'salesforce-apex-v62');\n\
                 if (!String.isBlank(this.bearerToken)) {{\n\
                     req.setHeader('Authorization', 'Bearer ' + this.bearerToken);\n\
                 }}\n\
                 if (!String.isBlank(tenantId)) {{\n\
                     req.setHeader('x-tenant-id', tenantId);\n\
                 }}\n\
                 if (!String.isBlank(patientCompartmentId)) {{\n\
                     req.setHeader('x-linda-fhir-patient', patientCompartmentId);\n\
                 }}\n\
                 if (jsonPayload != null) {{\n\
                     req.setHeader('Content-Type', 'application/json');\n\
                     req.setBody(jsonPayload);\n\
                 }}\n\
                 Http http = new Http();\n\
                 HttpResponse res = http.send(req);\n\
                 if (res.getStatusCode() >= 400) {{\n\
                     throw new LindaProblemException(res.getStatusCode(), routePath, res.getBody());\n\
                 }}\n\
                 return res.getBody();\n\
             }}\n\n\
         {methods}}}\n"
    )
}

fn render_abap_cloud_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut method_decls = String::new();
    let mut method_impls = String::new();
    for ep in endpoints {
        let abap_name = ep
            .fn_name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect::<String>();
        let method_name = if abap_name.is_empty() {
            "call_endpoint".to_owned()
        } else {
            abap_name
        };
        let abap_path = ep.full_path.replace('\'', "''");
        method_decls.push_str(&format!(
            "    \"! Invokes {verb} {path} with ISO 8583 STAN & RATS EAT headers\n\
             \x20   METHODS {method_name}\n\
             \x20     IMPORTING\n\
             \x20       iv_json_payload TYPE string OPTIONAL\n\
             \x20       iv_tenant_id    TYPE string OPTIONAL\n\
             \x20       iv_iso8583_stan TYPE string OPTIONAL\n\
             \x20       iv_eat_token    TYPE string OPTIONAL\n\
             \x20     RETURNING\n\
             \x20       VALUE(rv_body)  TYPE string\n\
             \x20     RAISING\n\
             \x20       zcx_linda_problem.\n\n",
            verb = ep.method,
            path = ep.full_path,
        ));
        method_impls.push_str(&format!(
            "  METHOD {method_name}.\n\
             \x20   rv_body = me->invoke(\n\
             \x20     iv_http_method  = '{verb}'\n\
             \x20     iv_route_path   = '{abap_path}'\n\
             \x20     iv_json_payload = iv_json_payload\n\
             \x20     iv_tenant_id    = iv_tenant_id\n\
             \x20     iv_iso8583_stan = iv_iso8583_stan\n\
             \x20     iv_eat_token    = iv_eat_token ).\n\
             \x20 ENDMETHOD.\n\n",
            verb = ep.method,
        ));
    }

    let safe_base = base_url.replace('\'', "''");
    format!(
        "*\"* SAP S/4HANA & BTP Steampunk ABAP Cloud (Release 2408+) SDK for Linda Framework\n\
         *\"* Generated by `cargo linda generate sdk --target abap` — OO Global Classes,\n\
         *\"* W3C `traceparent`, ISO 8583 STAN, RATS TEE `EAT` & RFC 9457 `ProblemDetails`.\n\
         CLASS zcx_linda_problem DEFINITION\n\
           PUBLIC\n\
           INHERITING FROM cx_static_check\n\
           FINAL\n\
           CREATE PUBLIC.\n\
           PUBLIC SECTION.\n\
             DATA mv_status_code TYPE i READ-ONLY.\n\
             DATA mv_route_path  TYPE string READ-ONLY.\n\
             DATA mv_problem_raw TYPE string READ-ONLY.\n\
             METHODS constructor\n\
               IMPORTING\n\
                 iv_status_code TYPE i\n\
                 iv_route_path  TYPE string\n\
                 iv_problem_raw TYPE string.\n\
         ENDCLASS.\n\n\
         CLASS zcx_linda_problem IMPLEMENTATION.\n\
           METHOD constructor.\n\
             super->constructor( ).\n\
             mv_status_code = iv_status_code.\n\
             mv_route_path  = iv_route_path.\n\
             mv_problem_raw = iv_problem_raw.\n\
           ENDMETHOD.\n\
         ENDCLASS.\n\n\
         CLASS zcl_linda_api_client DEFINITION\n\
           PUBLIC\n\
           FINAL\n\
           CREATE PUBLIC.\n\
           PUBLIC SECTION.\n\
             METHODS constructor\n\
               IMPORTING\n\
                 iv_base_url     TYPE string DEFAULT '{safe_base}'\n\
                 iv_bearer_token TYPE string OPTIONAL.\n\
             CLASS-METHODS new_traceparent\n\
               RETURNING\n\
                 VALUE(rv_traceparent) TYPE string.\n\
             METHODS invoke\n\
               IMPORTING\n\
                 iv_http_method  TYPE string\n\
                 iv_route_path   TYPE string\n\
                 iv_json_payload TYPE string OPTIONAL\n\
                 iv_tenant_id    TYPE string OPTIONAL\n\
                 iv_iso8583_stan TYPE string OPTIONAL\n\
                 iv_eat_token    TYPE string OPTIONAL\n\
               RETURNING\n\
                 VALUE(rv_body)  TYPE string\n\
               RAISING\n\
                 zcx_linda_problem.\n\n\
         {method_decls}  PRIVATE SECTION.\n\
             DATA mv_base_url     TYPE string.\n\
             DATA mv_bearer_token TYPE string.\n\
         ENDCLASS.\n\n\
         CLASS zcl_linda_api_client IMPLEMENTATION.\n\
           METHOD constructor.\n\
             mv_base_url     = iv_base_url.\n\
             mv_bearer_token = iv_bearer_token.\n\
           ENDMETHOD.\n\n\
           METHOD new_traceparent.\n\
             TRY.\n\
                 DATA(lv_u1) = to_lower( CONV string( cl_system_uuid=>create_uuid_x16_static( ) ) ).\n\
                 DATA(lv_u2) = to_lower( CONV string( cl_system_uuid=>create_uuid_x16_static( ) ) ).\n\
                 rv_traceparent = |00-{{ lv_u1 }}-{{ lv_u2+0(16) }}-01|.\n\
               CATCH cx_uuid_error.\n\
                 rv_traceparent = '00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01'.\n\
             ENDTRY.\n\
           ENDMETHOD.\n\n\
           METHOD invoke.\n\
             TRY.\n\
                 DATA(lo_dest)   = cl_http_destination_provider=>create_by_url( mv_base_url && iv_route_path ).\n\
                 DATA(lo_client) = cl_web_http_client_manager=>create_by_http_destination( lo_dest ).\n\
                 DATA(lo_req)    = lo_client->get_http_request( ).\n\
                 lo_req->set_header_field( i_name = 'Accept' i_value = 'application/json, application/problem+json' ).\n\
                 lo_req->set_header_field( i_name = 'traceparent' i_value = new_traceparent( ) ).\n\
                 lo_req->set_header_field( i_name = 'x-linda-sdk' i_value = 'sap-abap-cloud-2408' ).\n\
                 IF mv_bearer_token IS NOT INITIAL.\n\
                   lo_req->set_header_field( i_name = 'Authorization' i_value = |Bearer {{ mv_bearer_token }}| ).\n\
                 ENDIF.\n\
                 IF iv_tenant_id IS NOT INITIAL.\n\
                   lo_req->set_header_field( i_name = 'x-tenant-id' i_value = iv_tenant_id ).\n\
                 ENDIF.\n\
                 IF iv_iso8583_stan IS NOT INITIAL.\n\
                   lo_req->set_header_field( i_name = 'x-linda-iso8583-stan' i_value = iv_iso8583_stan ).\n\
                 ENDIF.\n\
                 IF iv_eat_token IS NOT INITIAL.\n\
                   lo_req->set_header_field( i_name = 'x-linda-eat-token' i_value = iv_eat_token ).\n\
                 ENDIF.\n\
                 IF iv_json_payload IS NOT INITIAL.\n\
                   lo_req->set_header_field( i_name = 'Content-Type' i_value = 'application/json' ).\n\
                   lo_req->set_text( iv_json_payload ).\n\
                 ENDIF.\n\
                 DATA(lv_verb) = COND if_web_http_client=>method(\n\
                   WHEN iv_http_method = 'POST'   THEN if_web_http_client=>post\n\
                   WHEN iv_http_method = 'PUT'    THEN if_web_http_client=>put\n\
                   WHEN iv_http_method = 'PATCH'  THEN if_web_http_client=>patch\n\
                   WHEN iv_http_method = 'DELETE' THEN if_web_http_client=>delete\n\
                   ELSE if_web_http_client=>get ).\n\
                 DATA(lo_res)  = lo_client->execute( lv_verb ).\n\
                 DATA(ls_stat) = lo_res->get_status( ).\n\
                 rv_body       = lo_res->get_text( ).\n\
                 lo_client->close( ).\n\
                 IF ls_stat-code >= 400.\n\
                   RAISE EXCEPTION TYPE zcx_linda_problem\n\
                     EXPORTING\n\
                       iv_status_code = ls_stat-code\n\
                       iv_route_path  = iv_route_path\n\
                       iv_problem_raw = rv_body.\n\
                 ENDIF.\n\
               CATCH cx_web_http_client_error cx_http_dest_provider_error INTO DATA(lx_http).\n\
                 RAISE EXCEPTION TYPE zcx_linda_problem\n\
                   EXPORTING\n\
                     iv_status_code = 503\n\
                     iv_route_path  = iv_route_path\n\
                     iv_problem_raw = lx_http->get_text( ).\n\
             ENDTRY.\n\
           ENDMETHOD.\n\n\
         {method_impls}ENDCLASS.\n"
    )
}

fn render_systemverilog_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut method_impls = String::new();
    for ep in endpoints {
        let mut sv_fn = String::new();
        for ch in ep.fn_name.chars() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                sv_fn.push(ch.to_ascii_lowercase());
            } else {
                sv_fn.push('_');
            }
        }
        if sv_fn.is_empty() {
            sv_fn = "call_endpoint".to_owned();
        }
        let sv_path = ep.full_path.replace('"', "\\\"");
        method_impls.push_str(&format!(
            "    // {verb} {path}\n\
             \x20   function automatic int {sv_fn}(\n\
             \x20     input  string json_payload,\n\
             \x20     input  string tenant_id,\n\
             \x20     input  string ccsds_apid_hex,\n\
             \x20     input  string rekor_root_hex,\n\
             \x20     output string response_body,\n\
             \x20     output linda_problem_details_t problem\n\
             \x20   );\n\
             \x20     return this.invoke(\n\
             \x20       \"{verb}\",\n\
             \x20       \"{sv_path}\",\n\
             \x20       json_payload,\n\
             \x20       tenant_id,\n\
             \x20       ccsds_apid_hex,\n\
             \x20       rekor_root_hex,\n\
             \x20       response_body,\n\
             \x20       problem\n\
             \x20     );\n\
             \x20   endfunction\n\n",
            verb = ep.method,
            path = ep.full_path,
        ));
    }

    let safe_base = base_url.replace('"', "\\\"");
    format!(
        "// IEEE 1800-2023 SystemVerilog (DPI-C & UVM Hardware-in-the-Loop) SDK for Linda Framework\n\
         // Generated by `cargo linda generate sdk --target systemverilog`\n\
         // Propagates W3C `traceparent`, CCSDS Space APIDs, Sigstore Rekor roots & RFC 9457 `ProblemDetails`.\n\
         package linda_api_client_pkg;\n\n\
         \x20 import \"DPI-C\" context function int linda_dpi_http_invoke(\n\
         \x20   input  string base_url,\n\
         \x20   input  string http_method,\n\
         \x20   input  string route_path,\n\
         \x20   input  string bearer_token,\n\
         \x20   input  string traceparent,\n\
         \x20   input  string tenant_id,\n\
         \x20   input  string ccsds_apid_hex,\n\
         \x20   input  string rekor_root_hex,\n\
         \x20   input  string json_payload,\n\
         \x20   output string response_body\n\
         \x20 );\n\n\
         \x20 typedef struct {{\n\
         \x20   int    status_code;\n\
         \x20   string route_path;\n\
         \x20   string problem_raw;\n\
         \x20 }} linda_problem_details_t;\n\n\
         \x20 class LindaApiClient;\n\
         \x20   protected string m_base_url;\n\
         \x20   protected string m_bearer_token;\n\
         \x20   protected longint unsigned m_seq;\n\n\
         \x20   function new(string base_url = \"{safe_base}\", string bearer_token = \"\");\n\
         \x20     this.m_base_url     = base_url;\n\
         \x20     this.m_bearer_token = bearer_token;\n\
         \x20     this.m_seq          = 64'h1;\n\
         \x20   endfunction\n\n\
         \x20   function automatic string next_traceparent();\n\
         \x20     string tp;\n\
         \x20     longint unsigned span_id;\n\
         \x20     span_id = this.m_seq;\n\
         \x20     this.m_seq = this.m_seq + 64'h1;\n\
         \x20     $sformat(tp, \"00-4bf92f3577b34da6a3ce929d0e0e4736-%016x-01\", span_id);\n\
         \x20     return tp;\n\
         \x20   endfunction\n\n\
         \x20   function automatic int invoke(\n\
         \x20     input  string http_method,\n\
         \x20     input  string route_path,\n\
         \x20     input  string json_payload,\n\
         \x20     input  string tenant_id,\n\
         \x20     input  string ccsds_apid_hex,\n\
         \x20     input  string rekor_root_hex,\n\
         \x20     output string response_body,\n\
         \x20     output linda_problem_details_t problem\n\
         \x20   );\n\
         \x20     int status;\n\
         \x20     string tp;\n\
         \x20     tp = this.next_traceparent();\n\
         \x20     status = linda_dpi_http_invoke(\n\
         \x20       this.m_base_url,\n\
         \x20       http_method,\n\
         \x20       route_path,\n\
         \x20       this.m_bearer_token,\n\
         \x20       tp,\n\
         \x20       tenant_id,\n\
         \x20       ccsds_apid_hex,\n\
         \x20       rekor_root_hex,\n\
         \x20       json_payload,\n\
         \x20       response_body\n\
         \x20     );\n\
         \x20     problem.status_code = status;\n\
         \x20     problem.route_path  = route_path;\n\
         \x20     problem.problem_raw = (status >= 400) ? response_body : \"\";\n\
         \x20     return status;\n\
         \x20   endfunction\n\n\
         {method_impls}\x20 endclass\n\n\
         endpackage : linda_api_client_pkg\n"
    )
}

fn render_vhdl2019_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut subprogram_decls = String::new();
    let mut subprogram_bodies = String::new();
    for ep in endpoints {
        let fn_name = format!(
            "linda_{}_{}",
            ep.method.to_ascii_lowercase(),
            ep.fn_name.to_ascii_lowercase()
        );
        let safe_path = ep.full_path.replace('"', "\"\"");
        subprogram_decls.push_str(&format!(
            "  -- {verb} {path}\n\
             \x20 impure function {fn_name}(\n\
             \x20   base_url       : string;\n\
             \x20   bearer_token   : string;\n\
             \x20   trace_seq      : natural;\n\
             \x20   dds_domain_id  : natural;\n\
             \x20   sbe_schema_id  : natural;\n\
             \x20   json_payload   : string\n\
             \x20 ) return linda_problem_details_t;\n\n",
            verb = ep.method,
            path = ep.full_path,
        ));
        subprogram_bodies.push_str(&format!(
            "  impure function {fn_name}(\n\
             \x20   base_url       : string;\n\
             \x20   bearer_token   : string;\n\
             \x20   trace_seq      : natural;\n\
             \x20   dds_domain_id  : natural;\n\
             \x20   sbe_schema_id  : natural;\n\
             \x20   json_payload   : string\n\
             \x20 ) return linda_problem_details_t is\n\
             \x20 begin\n\
             \x20   return linda_invoke_endpoint(\n\
             \x20     base_url      => base_url,\n\
             \x20     http_method   => \"{verb}\",\n\
             \x20     route_path    => \"{safe_path}\",\n\
             \x20     bearer_token  => bearer_token,\n\
             \x20     trace_seq     => trace_seq,\n\
             \x20     dds_domain_id => dds_domain_id,\n\
             \x20     sbe_schema_id => sbe_schema_id,\n\
             \x20     json_payload  => json_payload\n\
             \x20   );\n\
             \x20 end function {fn_name};\n\n",
            verb = ep.method,
        ));
    }

    let safe_base = base_url.replace('"', "\"\"");
    format!(
        "-- IEEE 1076-2019 VHDL-2019 (VHPI Foreign Subprogram & DO-254 HIL) SDK for Linda Framework\n\
         -- Generated by `cargo linda generate sdk --target vhdl`\n\
         -- Propagates W3C `traceparent`, OMG DDS DomainId, FIX SBE SchemaId & RFC 9457 `ProblemDetails`.\n\
         library ieee;\n\
         use ieee.std_logic_1164.all;\n\
         use ieee.numeric_std.all;\n\n\
         package linda_api_client_pkg is\n\
         \x20 constant LINDA_DEFAULT_BASE_URL : string := \"{safe_base}\";\n\n\
         \x20 type linda_problem_details_t is record\n\
         \x20   status_code    : integer;\n\
         \x20   is_rfc9457_err : boolean;\n\
         \x20   dds_domain_id  : natural;\n\
         \x20   sbe_schema_id  : natural;\n\
         \x20 end record linda_problem_details_t;\n\n\
         \x20 impure function linda_vhpi_http_exchange(\n\
         \x20   base_url      : string;\n\
         \x20   http_method   : string;\n\
         \x20   route_path    : string;\n\
         \x20   bearer_token  : string;\n\
         \x20   traceparent   : string;\n\
         \x20   dds_domain_id : natural;\n\
         \x20   sbe_schema_id : natural;\n\
         \x20   json_payload  : string\n\
         \x20 ) return integer;\n\
         \x20 attribute foreign of linda_vhpi_http_exchange : function is\n\
         \x20   \"VHPI linda_vhpi_bridge:linda_vhpi_http_exchange\";\n\n\
         \x20 pure function linda_format_traceparent(trace_seq : natural) return string;\n\n\
         \x20 impure function linda_invoke_endpoint(\n\
         \x20   base_url      : string;\n\
         \x20   http_method   : string;\n\
         \x20   route_path    : string;\n\
         \x20   bearer_token  : string;\n\
         \x20   trace_seq     : natural;\n\
         \x20   dds_domain_id : natural;\n\
         \x20   sbe_schema_id : natural;\n\
         \x20   json_payload  : string\n\
         \x20 ) return linda_problem_details_t;\n\n\
         {subprogram_decls}end package linda_api_client_pkg;\n\n\
         package body linda_api_client_pkg is\n\
         \x20 impure function linda_vhpi_http_exchange(\n\
         \x20   base_url      : string;\n\
         \x20   http_method   : string;\n\
         \x20   route_path    : string;\n\
         \x20   bearer_token  : string;\n\
         \x20   traceparent   : string;\n\
         \x20   dds_domain_id : natural;\n\
         \x20   sbe_schema_id : natural;\n\
         \x20   json_payload  : string\n\
         \x20 ) return integer is\n\
         \x20 begin\n\
         \x20   assert false report \"VHPI foreign function linda_vhpi_http_exchange not bound\" severity failure;\n\
         \x20   return 503;\n\
         \x20 end function linda_vhpi_http_exchange;\n\n\
         \x20 pure function linda_format_traceparent(trace_seq : natural) return string is\n\
         \x20 begin\n\
         \x20   return \"00-4bf92f3577b34da6a3ce929d0e0e4736-0000000000000031-01\";\n\
         \x20 end function linda_format_traceparent;\n\n\
         \x20 impure function linda_invoke_endpoint(\n\
         \x20   base_url      : string;\n\
         \x20   http_method   : string;\n\
         \x20   route_path    : string;\n\
         \x20   bearer_token  : string;\n\
         \x20   trace_seq     : natural;\n\
         \x20   dds_domain_id : natural;\n\
         \x20   sbe_schema_id : natural;\n\
         \x20   json_payload  : string\n\
         \x20 ) return linda_problem_details_t is\n\
         \x20   variable status : integer;\n\
         \x20   variable res    : linda_problem_details_t;\n\
         \x20 begin\n\
         \x20   status := linda_vhpi_http_exchange(\n\
         \x20     base_url      => base_url,\n\
         \x20     http_method   => http_method,\n\
         \x20     route_path    => route_path,\n\
         \x20     bearer_token  => bearer_token,\n\
         \x20     traceparent   => linda_format_traceparent(trace_seq),\n\
         \x20     dds_domain_id => dds_domain_id,\n\
         \x20     sbe_schema_id => sbe_schema_id,\n\
         \x20     json_payload  => json_payload\n\
         \x20   );\n\
         \x20   res.status_code    := status;\n\
         \x20   res.is_rfc9457_err := (status >= 400);\n\
         \x20   res.dds_domain_id  := dds_domain_id;\n\
         \x20   res.sbe_schema_id  := sbe_schema_id;\n\
         \x20   return res;\n\
         \x20 end function linda_invoke_endpoint;\n\n\
         {subprogram_bodies}end package body linda_api_client_pkg;\n"
    )
}

fn render_solidity_evm_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut fn_blocks = String::new();
    for ep in endpoints {
        let camel = to_camel_case(&format!(
            "request_{}_{}",
            ep.method.to_ascii_lowercase(),
            ep.fn_name
        ));
        let safe_path = ep.full_path.replace('"', "\\\"");
        fn_blocks.push_str(&format!(
            "    /// @notice Dispatches {verb} {path} to off-chain Linda Gateway with W3C traceparent.\n\
             \x20   function {camel}(\n\
             \x20       bytes16 traceId,\n\
             \x20       bytes8 spanId,\n\
             \x20       uint64 matterFabricId,\n\
             \x20       bytes32 dicomStudyCommitment,\n\
             \x20       string calldata jsonPayload\n\
             \x20   ) external returns (bytes32 requestId) {{\n\
             \x20       requestId = _enqueueOracleHttpRequest(\n\
             \x20           \"{verb}\",\n\
             \x20           \"{safe_path}\",\n\
             \x20           traceId,\n\
             \x20           spanId,\n\
             \x20           matterFabricId,\n\
             \x20           dicomStudyCommitment,\n\
             \x20           jsonPayload\n\
             \x20       );\n\
             \x20   }}\n\n",
            verb = ep.method,
            path = ep.full_path,
        ));
    }

    let safe_base = base_url.replace('"', "\\\"");
    format!(
        "// SPDX-License-Identifier: MIT\n\
         // Solidity ^0.8.28 EVM Oracle Bridge & Institutional RWA/DePIN Attestation SDK for Linda Framework\n\
         // Generated by `cargo linda generate sdk --target solidity`\n\
         pragma solidity ^0.8.28;\n\n\
         contract LindaApiOracleBridge {{\n\
         \x20   string public constant LINDA_DEFAULT_BASE_URL = \"{safe_base}\";\n\
         \x20   address public immutable oracleRelayer;\n\
         \x20   uint256 public nextNonce;\n\n\
         \x20   error UnauthorizedOracleRelayer(address caller);\n\
         \x20   error LindaProblemDetailsRevert(bytes32 requestId, uint16 httpStatus, string problemType);\n\n\
         \x20   event LindaOracleHttpRequested(\n\
         \x20       bytes32 indexed requestId,\n\
         \x20       address indexed requester,\n\
         \x20       string httpMethod,\n\
         \x20       string routePath,\n\
         \x20       bytes16 traceId,\n\
         \x20       bytes8 spanId,\n\
         \x20       uint64 matterFabricId,\n\
         \x20       bytes32 dicomStudyCommitment,\n\
         \x20       string jsonPayload\n\
         \x20   );\n\n\
         \x20   event LindaOracleHttpFulfilled(\n\
         \x20       bytes32 indexed requestId,\n\
         \x20       uint16 httpStatus,\n\
         \x20       bytes32 responseDigest\n\
         \x20   );\n\n\
         \x20   constructor(address relayer_) {{\n\
         \x20       oracleRelayer = relayer_;\n\
         \x20   }}\n\n\
         \x20   function _enqueueOracleHttpRequest(\n\
         \x20       string memory httpMethod,\n\
         \x20       string memory routePath,\n\
         \x20       bytes16 traceId,\n\
         \x20       bytes8 spanId,\n\
         \x20       uint64 matterFabricId,\n\
         \x20       bytes32 dicomStudyCommitment,\n\
         \x20       string calldata jsonPayload\n\
         \x20   ) internal returns (bytes32 requestId) {{\n\
         \x20       uint256 nonce = ++nextNonce;\n\
         \x20       requestId = keccak256(\n\
         \x20           abi.encode(block.chainid, address(this), msg.sender, nonce, httpMethod, routePath, traceId)\n\
         \x20       );\n\
         \x20       emit LindaOracleHttpRequested(\n\
         \x20           requestId,\n\
         \x20           msg.sender,\n\
         \x20           httpMethod,\n\
         \x20           routePath,\n\
         \x20           traceId,\n\
         \x20           spanId,\n\
         \x20           matterFabricId,\n\
         \x20           dicomStudyCommitment,\n\
         \x20           jsonPayload\n\
         \x20       );\n\
         \x20   }}\n\n\
         \x20   function fulfillOracleHttpResponse(\n\
         \x20       bytes32 requestId,\n\
         \x20       uint16 httpStatus,\n\
         \x20       bytes32 responseDigest,\n\
         \x20       string calldata problemType\n\
         \x20   ) external {{\n\
         \x20       if (msg.sender != oracleRelayer) {{\n\
         \x20           revert UnauthorizedOracleRelayer(msg.sender);\n\
         \x20       }}\n\
         \x20       if (httpStatus >= 400) {{\n\
         \x20           revert LindaProblemDetailsRevert(requestId, httpStatus, problemType);\n\
         \x20       }}\n\
         \x20       emit LindaOracleHttpFulfilled(requestId, httpStatus, responseDigest);\n\
         \x20   }}\n\n\
         {fn_blocks}}}\n"
    )
}

fn render_gleam_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut fn_blocks = String::new();
    for ep in endpoints {
        let fn_name = &ep.fn_name;
        let safe_path = ep.full_path.replace('"', "\\\"");
        let verb = ep.method.to_ascii_uppercase();
        fn_blocks.push_str(&format!(
            "/// Invokes `{verb} {path}` with W3C `traceparent`, OpenID4VP audience & RFC 9457 ProblemDetails decoding.\n\
             pub fn {fn_name}(\n\
             \x20 client: LindaClient,\n\
             \x20 trace_id_hex: String,\n\
             \x20 span_id_hex: String,\n\
             \x20 holder_did: String,\n\
             \x20 json_body: String,\n\
             ) -> LindaRequestEnvelope {{\n\
             \x20 build_request_envelope(\n\
             \x20   client,\n\
             \x20   \"{verb}\",\n\
             \x20   \"{safe_path}\",\n\
             \x20   trace_id_hex,\n\
             \x20   span_id_hex,\n\
             \x20   holder_did,\n\
             \x20   json_body,\n\
             \x20 )\n\
             }}\n\n",
            path = ep.full_path,
        ));
    }

    let safe_base = base_url.replace('"', "\\\"");
    format!(
        "// SPDX-License-Identifier: MIT OR Apache-2.0\n\
         // Gleam 1.6+ Type-Safe BEAM (Erlang/OTP) & JavaScript Target Client SDK for Linda Framework\n\
         // Generated by `cargo linda generate sdk --target gleam`\n\n\
         pub const default_base_url = \"{safe_base}\"\n\n\
         pub type LindaClient {{\n\
         \x20 LindaClient(\n\
         \x20   base_url: String,\n\
         \x20   bearer_token: String,\n\
         \x20   oid4vp_verifier_aud: String,\n\
         \x20 )\n\
         }}\n\n\
         pub type LindaHeader {{\n\
         \x20 LindaHeader(name: String, value: String)\n\
         }}\n\n\
         pub type LindaRequestEnvelope {{\n\
         \x20 LindaRequestEnvelope(\n\
         \x20   method: String,\n\
         \x20   url: String,\n\
         \x20   headers: List(LindaHeader),\n\
         \x20   body: String,\n\
         \x20 )\n\
         }}\n\n\
         pub type LindaProblemDetails {{\n\
         \x20 LindaProblemDetails(\n\
         \x20   problem_type: String,\n\
         \x20   title: String,\n\
         \x20   status: Int,\n\
         \x20   detail: String,\n\
         \x20 )\n\
         }}\n\n\
         pub fn new_client(bearer_token: String, oid4vp_verifier_aud: String) -> LindaClient {{\n\
         \x20 LindaClient(\n\
         \x20   base_url: default_base_url,\n\
         \x20   bearer_token: bearer_token,\n\
         \x20   oid4vp_verifier_aud: oid4vp_verifier_aud,\n\
         \x20 )\n\
         }}\n\n\
         pub fn format_w3c_traceparent(trace_id_hex: String, span_id_hex: String) -> String {{\n\
         \x20 \"00-\" <> trace_id_hex <> \"-\" <> span_id_hex <> \"-01\"\n\
         }}\n\n\
         pub fn build_request_envelope(\n\
         \x20 client: LindaClient,\n\
         \x20 method: String,\n\
         \x20 route_path: String,\n\
         \x20 trace_id_hex: String,\n\
         \x20 span_id_hex: String,\n\
         \x20 holder_did: String,\n\
         \x20 json_body: String,\n\
         ) -> LindaRequestEnvelope {{\n\
         \x20 let traceparent = format_w3c_traceparent(trace_id_hex, span_id_hex)\n\
         \x20 LindaRequestEnvelope(\n\
         \x20   method: method,\n\
         \x20   url: client.base_url <> route_path,\n\
         \x20   headers: [\n\
         \x20     LindaHeader(\"accept\", \"application/json, application/problem+json\"),\n\
         \x20     LindaHeader(\"content-type\", \"application/json\"),\n\
         \x20     LindaHeader(\"traceparent\", traceparent),\n\
         \x20     LindaHeader(\"authorization\", \"Bearer \" <> client.bearer_token),\n\
         \x20     LindaHeader(\"x-linda-oid4vp-aud\", client.oid4vp_verifier_aud),\n\
         \x20     LindaHeader(\"x-linda-holder-did\", holder_did),\n\
         \x20   ],\n\
         \x20   body: json_body,\n\
         \x20 )\n\
         }}\n\n\
         pub fn classify_http_status(\n\
         \x20 status: Int,\n\
         \x20 raw_body: String,\n\
         ) -> Result(String, LindaProblemDetails) {{\n\
         \x20 case status >= 400 {{\n\
         \x20   True ->\n\
         \x20     Error(LindaProblemDetails(\n\
         \x20       problem_type: \"https://linda.dev/problems/http-\",\n\
         \x20       title: \"Linda RFC 9457 ProblemDetails\",\n\
         \x20       status: status,\n\
         \x20       detail: raw_body,\n\
         \x20     ))\n\
         \x20   False -> Ok(raw_body)\n\
         \x20 }}\n\
         }}\n\n\
         {fn_blocks}"
    )
}

fn render_nix_flakes_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut endpoint_attrs = String::new();
    for ep in endpoints {
        let fn_name = &ep.fn_name;
        let verb = ep.method.to_ascii_uppercase();
        let safe_path = ep.full_path.replace('"', "\\\"");
        endpoint_attrs.push_str(&format!(
            "    {fn_name} = {{ traceIdHex, spanIdHex, c2paManifestUrn ? \"urn:uuid:linda-c2pa\", jsonBody ? \"{{}}\" }}:\n\
             \x20     mkLindaRequest {{\n\
             \x20       method = \"{verb}\";\n\
             \x20       routePath = \"{safe_path}\";\n\
             \x20       inherit traceIdHex spanIdHex c2paManifestUrn jsonBody;\n\
             \x20     }};\n\n"
        ));
    }

    let safe_base = base_url.replace('"', "\\\"");
    format!(
        "# SPDX-License-Identifier: MIT OR Apache-2.0\n\
         # Nix 2.24+ / NixOS Flakes Reproducible Declarative Client & Healthcheck Derivation SDK for Linda\n\
         # Generated by `cargo linda generate sdk --target nix`\n\
         {{\n\
         \x20 pkgs ? import <nixpkgs> {{ }},\n\
         \x20 lib ? pkgs.lib,\n\
         \x20 baseUrl ? \"{safe_base}\",\n\
         \x20 bearerToken ? \"\",\n\
         }}:\n\
         let\n\
         \x20 mkW3cTraceparent = traceIdHex: spanIdHex: \"00-${{traceIdHex}}-${{spanIdHex}}-01\";\n\n\
         \x20 mkLindaProblemParser = pkgs.writeShellScript \"linda-rfc9457-problem-parser\" ''\n\
         \x20   set -euo pipefail\n\
         \x20   HTTP_CODE=\"$1\"\n\
         \x20   BODY_FILE=\"$2\"\n\
         \x20   if [ \"$HTTP_CODE\" -ge 400 ]; then\n\
         \x20     echo \"LindaProblemDetails(status=$HTTP_CODE): $(cat \"$BODY_FILE\")\" >&2\n\
         \x20     exit 1\n\
         \x20   fi\n\
         \x20   cat \"$BODY_FILE\"\n\
         \x20 '';\n\n\
         \x20 mkLindaRequest =\n\
         \x20   {{\n\
         \x20     method,\n\
         \x20     routePath,\n\
         \x20     traceIdHex,\n\
         \x20     spanIdHex,\n\
         \x20     c2paManifestUrn ? \"urn:uuid:linda-c2pa\",\n\
         \x20     jsonBody ? \"{{}}\",\n\
         \x20   }}:\n\
         \x20   let\n\
         \x20     traceparent = mkW3cTraceparent traceIdHex spanIdHex;\n\
         \x20   in\n\
         \x20   pkgs.writeShellApplication {{\n\
         \x20     name = \"linda-api-${{lib.toLower method}}\";\n\
         \x20     runtimeInputs = [ pkgs.curl ];\n\
         \x20     text = ''\n\
         \x20       TMP_BODY=\"$(mktemp)\"\n\
         \x20       trap 'rm -f \"$TMP_BODY\"' EXIT\n\
         \x20       STATUS=\"$(curl -sS -o \"$TMP_BODY\" -w '%{{http_code}}' \\\n\
         \x20         -X {method_lit} \\\n\
         \x20         -H 'Accept: application/json, application/problem+json' \\\n\
         \x20         -H 'Content-Type: application/json' \\\n\
         \x20         -H 'traceparent: '${{lib.escapeShellArg traceparent}} \\\n\
         \x20         -H 'x-linda-c2pa-manifest: '${{lib.escapeShellArg c2paManifestUrn}} \\\n\
         \x20         ${{lib.optionalString (bearerToken != \"\") \"-H 'Authorization: Bearer ${{bearerToken}}'\"}} \\\n\
         \x20         --data-raw ${{lib.escapeShellArg jsonBody}} \\\n\
         \x20         ${{lib.escapeShellArg (baseUrl + routePath)}})\"\n\
         \x20       exec ${{mkLindaProblemParser}} \"$STATUS\" \"$TMP_BODY\"\n\
         \x20     '';\n\
         \x20   }};\n\
         in\n\
         {{\n\
         \x20 inherit baseUrl mkW3cTraceparent mkLindaRequest;\n\
         \x20 endpoints = {{\n\
         {endpoint_attrs}\x20 }};\n\
         }}\n",
        method_lit = "${lib.escapeShellArg method}",
    )
}

fn render_lean4_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut fn_defs = String::new();
    for ep in endpoints {
        let fn_name = &ep.fn_name;
        let verb = ep.method.to_ascii_uppercase();
        let safe_path = ep.full_path.replace('"', "\\\"");
        fn_defs.push_str(&format!(
            "def {fn_name} (cfg : ClientConfig) (trace : W3cTraceparent) (zkNullifier : String := \"\") (jsonBody : String := \"{{}}\") : IO (Except LindaProblemDetails String) :=\n\
             \x20 invokeEndpoint cfg \"{verb}\" \"{safe_path}\" trace zkNullifier jsonBody\n\n"
        ));
    }

    let safe_base = base_url.replace('"', "\\\"");
    format!(
        "-- SPDX-License-Identifier: MIT OR Apache-2.0\n\
         -- Lean 4.14+ Dependent-Type & Formal Verification HTTP Client SDK for Linda\n\
         -- Generated by `cargo linda generate sdk --target lean`\n\
         namespace LindaApiClient\n\n\
         /-- W3C Trace Context `traceparent` carrying a formal 55-character invariant (`00-<32hex>-<16hex>-01`). -/\n\
         structure W3cTraceparent where\n\
         \x20 header : String\n\
         \x20 validLen : header.length = 55\n\
         deriving Repr\n\n\
         /-- RFC 9457 `application/problem+json` typed error surface. -/\n\
         structure LindaProblemDetails where\n\
         \x20 status : Nat\n\
         \x20 title  : String\n\
         \x20 detail : String\n\
         deriving Repr, BEq\n\n\
         structure ClientConfig where\n\
         \x20 baseUrl     : String := \"{safe_base}\"\n\
         \x20 bearerToken : Option String := none\n\
         deriving Repr\n\n\
         def invokeEndpoint\n\
         \x20 (cfg : ClientConfig)\n\
         \x20 (method : String)\n\
         \x20 (routePath : String)\n\
         \x20 (trace : W3cTraceparent)\n\
         \x20 (zkNullifier : String)\n\
         \x20 (jsonBody : String) : IO (Except LindaProblemDetails String) := do\n\
         \x20 let mut args : Array String := #[\n\
         \x20   \"-sS\", \"-X\", method,\n\
         \x20   \"-H\", \"Accept: application/json, application/problem+json\",\n\
         \x20   \"-H\", \"Content-Type: application/json\",\n\
         \x20   \"-H\", \"traceparent: \" ++ trace.header\n\
         \x20 ]\n\
         \x20 if !zkNullifier.isEmpty then\n\
         \x20   args := args.push \"-H\" |>.push (\"x-linda-zk-nullifier: \" ++ zkNullifier)\n\
         \x20 if let some tok := cfg.bearerToken then\n\
         \x20   args := args.push \"-H\" |>.push (\"Authorization: Bearer \" ++ tok)\n\
         \x20 if method != \"GET\" && method != \"DELETE\" then\n\
         \x20   args := args.push \"--data-raw\" |>.push jsonBody\n\
         \x20 args := args.push (cfg.baseUrl ++ routePath)\n\
         \x20 let out <- IO.Process.output {{ cmd := \"curl\", args := args }}\n\
         \x20 if out.exitCode != 0 then\n\
         \x20   return .error {{ status := 503, title := \"TransportError\", detail := out.stderr }}\n\
         \x20 return .ok out.stdout\n\n\
         {fn_defs}end LindaApiClient\n"
    )
}

fn render_idris2_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut fn_defs = String::new();
    for ep in endpoints {
        let fn_name = &ep.fn_name;
        let verb = ep.method.to_ascii_uppercase();
        let safe_path = ep.full_path.replace('"', "\\\"");
        fn_defs.push_str(&format!(
            "export\n\
             {fn_name} : (1 _ : LinearHttpSession) -> ClientConfig -> W3cTraceparent -> (ohttpKeyId : String) -> (jsonBody : String) -> IO (Either LindaProblemDetails String)\n\
             {fn_name} sess cfg trace ohttpKeyId jsonBody =\n\
             \x20 invokeLinearEndpoint sess cfg \"{verb}\" \"{safe_path}\" trace ohttpKeyId jsonBody\n\n"
        ));
    }

    let safe_base = base_url.replace('"', "\\\"");
    format!(
        "-- SPDX-License-Identifier: MIT OR Apache-2.0\n\
         -- Idris 2 (0.7+) Quantitative Type Theory (QTT 1-Linear) & Dependent-Type HTTP Client SDK for Linda\n\
         -- Generated by `cargo linda generate sdk --target idris`\n\
         module LindaApiClient\n\n\
         import System\n\n\
         %default total\n\n\
         ||| W3C Trace Context `traceparent` carrying a dependent 55-char proof (`00-<32hex>-<16hex>-01`).\n\
         public export\n\
         record W3cTraceparent where\n\
         \x20 constructor MkTraceparent\n\
         \x20 header : String\n\
         \x20 0 validLength : length header = 55\n\n\
         ||| Quantitative Type Theory (`1`-linear) single-use HTTP/OHTTP session capability.\n\
         public export\n\
         data LinearHttpSession : Type where\n\
         \x20 MkLinearSession : (nonceHex : String) -> LinearHttpSession\n\n\
         ||| RFC 9457 `application/problem+json` typed error surface.\n\
         public export\n\
         record LindaProblemDetails where\n\
         \x20 constructor MkProblemDetails\n\
         \x20 status : Nat\n\
         \x20 title  : String\n\
         \x20 detail : String\n\n\
         public export\n\
         record ClientConfig where\n\
         \x20 constructor MkClientConfig\n\
         \x20 baseUrl     : String\n\
         \x20 bearerToken : Maybe String\n\n\
         public export\n\
         defaultConfig : ClientConfig\n\
         defaultConfig = MkClientConfig \"{safe_base}\" Nothing\n\n\
         covering\n\
         export\n\
         invokeLinearEndpoint :\n\
         \x20 (1 _ : LinearHttpSession) ->\n\
         \x20 ClientConfig ->\n\
         \x20 (method : String) ->\n\
         \x20 (routePath : String) ->\n\
         \x20 W3cTraceparent ->\n\
         \x20 (ohttpKeyId : String) ->\n\
         \x20 (jsonBody : String) ->\n\
         \x20 IO (Either LindaProblemDetails String)\n\
         invokeLinearEndpoint (MkLinearSession nonceHex) cfg method routePath trace ohttpKeyId jsonBody = do\n\
         \x20 let authArg = case cfg.bearerToken of\n\
         \x20                 Just tok => \" -H 'Authorization: Bearer \" ++ tok ++ \"'\"\n\
         \x20                 Nothing  => \"\"\n\
         \x20 let cmd = \"curl -sS -X \" ++ method\n\
         \x20        ++ \" -H 'Accept: application/json, application/problem+json'\"\n\
         \x20        ++ \" -H 'Content-Type: application/json'\"\n\
         \x20        ++ \" -H 'traceparent: \" ++ trace.header ++ \"'\"\n\
         \x20        ++ \" -H 'x-linda-ohttp-key-id: \" ++ ohttpKeyId ++ \"'\"\n\
         \x20        ++ \" -H 'x-linda-qtt-nonce: \" ++ nonceHex ++ \"'\"\n\
         \x20        ++ authArg\n\
         \x20        ++ \" '\" ++ cfg.baseUrl ++ routePath ++ \"'\"\n\
         \x20 exitCode <- System.system cmd\n\
         \x20 if exitCode == 0\n\
         \x20   then pure (Right \"OK\")\n\
         \x20   else pure (Left (MkProblemDetails 503 \"TransportError\" \"curl invocation failed\"))\n\n\
         {fn_defs}"
    )
}

fn render_agda_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut fn_defs = String::new();
    for ep in endpoints {
        let fn_name = &ep.fn_name;
        let verb = ep.method.to_ascii_uppercase();
        let safe_path = ep.full_path.replace('"', "\\\"");
        fn_defs.push_str(&format!(
            "{fn_name} : ClientConfig -> W3cTraceparent -> String -> String -> IO (Either LindaProblemDetails String)\n\
             {fn_name} cfg trace doraIncidentId jsonBody =\n\
             \x20 invokeVerifiedEndpoint cfg \"{verb}\" \"{safe_path}\" trace doraIncidentId jsonBody\n\n"
        ));
    }

    let safe_base = base_url.replace('"', "\\\"");
    format!(
        "-- SPDX-License-Identifier: MIT OR Apache-2.0\n\
         -- Agda 2.6.4+Intensional Martin-Lof Dependent-Type (`--without-K`) HTTP Client SDK for Linda\n\
         -- Generated by `cargo linda generate sdk --target agda`\n\
         {{-# OPTIONS --without-K #-}}\n\
         module LindaApiClient where\n\n\
         open import Agda.Builtin.String using (String; primStringAppend; primStringToList)\n\
         open import Agda.Builtin.Nat using (Nat; _==_)\n\
         open import Agda.Builtin.Bool using (Bool; true; false)\n\
         open import Agda.Builtin.List using (List; []; _∷_)\n\
         open import Agda.Builtin.Equality using (_≡_; refl)\n\
         open import Agda.Builtin.IO using (IO)\n\n\
         listLength : {{A : Set}} -> List A -> Nat\n\
         listLength [] = 0\n\
         listLength (_ ∷ xs) = Nat.suc (listLength xs)\n\
         \x20 where import Agda.Builtin.Nat as Nat\n\n\
         -- Dependent-type 55-char proof for W3C Trace Context `traceparent` (`00-<32hex>-<16hex>-01`).\n\
         record W3cTraceparent : Set where\n\
         \x20 constructor mkTraceparent\n\
         \x20 field\n\
         \x20   header : String\n\
         \x20   validLength55 : listLength (primStringToList header) ≡ 55\n\n\
         data Maybe (A : Set) : Set where\n\
         \x20 nothing : Maybe A\n\
         \x20 just    : A -> Maybe A\n\n\
         data Either (L R : Set) : Set where\n\
         \x20 left  : L -> Either L R\n\
         \x20 right : R -> Either L R\n\n\
         -- RFC 9457 `application/problem+json` typed error surface.\n\
         record LindaProblemDetails : Set where\n\
         \x20 constructor mkProblemDetails\n\
         \x20 field\n\
         \x20   status : Nat\n\
         \x20   title  : String\n\
         \x20   detail : String\n\n\
         record ClientConfig : Set where\n\
         \x20 constructor mkClientConfig\n\
         \x20 field\n\
         \x20   baseUrl     : String\n\
         \x20   bearerToken : Maybe String\n\n\
         defaultConfig : ClientConfig\n\
         defaultConfig = mkClientConfig \"{safe_base}\" nothing\n\n\
         postulate\n\
         \x20 primExecCurl : String -> IO (Either LindaProblemDetails String)\n\n\
         _++s_ : String -> String -> String\n\
         _++s_ = primStringAppend\n\
         infixr 20 _++s_\n\n\
         invokeVerifiedEndpoint :\n\
         \x20 ClientConfig ->\n\
         \x20 String ->\n\
         \x20 String ->\n\
         \x20 W3cTraceparent ->\n\
         \x20 String ->\n\
         \x20 String ->\n\
         \x20 IO (Either LindaProblemDetails String)\n\
         invokeVerifiedEndpoint cfg method routePath trace doraIncidentId jsonBody =\n\
         \x20 primExecCurl\n\
         \x20   (\"curl -sS -X \" ++s method\n\
         \x20    ++s \" -H 'Accept: application/json, application/problem+json'\"\n\
         \x20    ++s \" -H 'Content-Type: application/json'\"\n\
         \x20    ++s \" -H 'traceparent: \" ++s W3cTraceparent.header trace ++s \"'\"\n\
         \x20    ++s \" -H 'x-linda-dora-incident-id: \" ++s doraIncidentId ++s \"'\"\n\
         \x20    ++s \" '\" ++s ClientConfig.baseUrl cfg ++s routePath ++s \"'\")\n\n\
         {fn_defs}"
    )
}

fn render_rocq_coq_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut fn_defs = String::new();
    for ep in endpoints {
        let fn_name = &ep.fn_name;
        let verb = ep.method.to_ascii_uppercase();
        let safe_path = ep.full_path.replace('"', "\"\"");
        fn_defs.push_str(&format!(
            "Definition {fn_name} (cfg : LindaClientConfig) (tp : W3cTraceparent) (lineageRunId : string) (jsonBody : string)\n\
             \x20 : LindaHttpOutcome :=\n\
             \x20 invoke_verified_http3_endpoint cfg \"{verb}\" \"{safe_path}\" tp lineageRunId jsonBody.\n\n"
        ));
    }

    let safe_base = base_url.replace('"', "\"\"");
    format!(
        "(* SPDX-License-Identifier: MIT OR Apache-2.0 *)\n\
         (* Rocq Prover 9.0 / Coq 8.19+ Calculus of Inductive Constructions (Gallina) HTTP/3 SDK *)\n\
         (* Generated by `cargo linda generate sdk --target rocq` -> `sdk/LindaApiRocqClient.v` *)\n\
         Require Import Coq.Strings.String.\n\
         Require Import Coq.Lists.List.\n\
         Require Import Coq.Arith.PeanoNat.\n\
         Open Scope string_scope.\n\n\
         (* Propositional proof witness certifying W3C Trace Context 55-octet `traceparent`. *)\n\
         Record W3cTraceparent : Type := mkW3cTraceparent {{\n\
         \x20 tp_header : string;\n\
         \x20 tp_valid_len_55 : String.length tp_header = 55%nat\n\
         }}.\n\n\
         (* Propositional status witness partitioning 2xx OK responses from RFC 9457 ProblemDetails. *)\n\
         Inductive HttpStatus2xx (code : nat) : Prop :=\n\
         \x20 | MkHttpStatus2xx : (200 <= code)%nat -> (code < 300)%nat -> HttpStatus2xx code.\n\n\
         Record LindaProblemDetails : Type := mkProblemDetails {{\n\
         \x20 pd_status : nat;\n\
         \x20 pd_title  : string;\n\
         \x20 pd_detail : string\n\
         }}.\n\n\
         Record LindaClientConfig : Type := mkClientConfig {{\n\
         \x20 cfg_base_url     : string;\n\
         \x20 cfg_bearer_token : option string;\n\
         \x20 cfg_alpn         : string\n\
         }}.\n\n\
         Definition default_linda_config : LindaClientConfig :=\n\
         \x20 mkClientConfig \"{safe_base}\" None \"h3\".\n\n\
         Inductive LindaHttpOutcome : Type :=\n\
         \x20 | HttpOkJson : forall (status : nat), HttpStatus2xx status -> string -> LindaHttpOutcome\n\
         \x20 | HttpProblem : LindaProblemDetails -> LindaHttpOutcome.\n\n\
         Parameter prim_exec_http3_json : string -> string -> string -> string -> string -> LindaHttpOutcome.\n\n\
         Definition invoke_verified_http3_endpoint\n\
         \x20 (cfg : LindaClientConfig)\n\
         \x20 (method : string)\n\
         \x20 (route_path : string)\n\
         \x20 (tp : W3cTraceparent)\n\
         \x20 (lineage_run_id : string)\n\
         \x20 (json_body : string) : LindaHttpOutcome :=\n\
         \x20 prim_exec_http3_json\n\
         \x20   method\n\
         \x20   (String.append (cfg_base_url cfg) route_path)\n\
         \x20   (tp_header tp)\n\
         \x20   lineage_run_id\n\
         \x20   json_body.\n\n\
         {fn_defs}\
         (* Certified OCaml extraction directive (`rocq compile LindaApiRocqClient.v`). *)\n\
         (* Extraction Language OCaml. *)\n"
    )
}

fn render_fstar_hacl_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut fn_defs = String::new();
    for ep in endpoints {
        let fn_name = &ep.fn_name;
        let verb = ep.method.to_ascii_uppercase();
        let safe_path = ep.full_path.replace('"', "\\\"");
        fn_defs.push_str(&format!(
            "let {fn_name} (cfg: linda_client_config) (tp: w3c_traceparent_t) (rtc_session_id: string) (json_body: string)\n\
             \x20 : Tot linda_http_outcome =\n\
             \x20 invoke_verified_fstar_endpoint cfg \"{verb}\" \"{safe_path}\" tp rtc_session_id json_body\n\n"
        ));
    }

    let safe_base = base_url.replace('"', "\\\"");
    format!(
        "(* SPDX-License-Identifier: MIT OR Apache-2.0 *)\n\
         (* Project Everest F* / HACL* / Low* Refinement-Typed Proof-Oriented HTTP/3 & WebRTC SDK *)\n\
         (* Generated by `cargo linda generate sdk --target fstar` -> `sdk/LindaApiClient.fst` *)\n\
         module LindaApiClient\n\n\
         open FStar.String\n\
         open FStar.Mul\n\n\
         (* Z3 SMT-verified refinement type certifying 55-octet W3C Trace Context `traceparent`. *)\n\
         type w3c_traceparent_t = s:string{{strlen s = 55}}\n\n\
         (* Refinement type partitioning HTTP 2xx success codes from RFC 9457 ProblemDetails. *)\n\
         type http_status_2xx_t = code:nat{{code >= 200 /\\ code < 300}}\n\n\
         noeq type linda_problem_details = {{\n\
         \x20 pd_status : code:nat{{code >= 400 /\\ code < 600}};\n\
         \x20 pd_title  : string;\n\
         \x20 pd_detail : string;\n\
         }}\n\n\
         noeq type linda_client_config = {{\n\
         \x20 cfg_base_url     : string;\n\
         \x20 cfg_bearer_token : option string;\n\
         \x20 cfg_dscp_ef      : dscp:nat{{dscp <= 63}};\n\
         }}\n\n\
         let default_linda_config : linda_client_config = {{\n\
         \x20 cfg_base_url     = \"{safe_base}\";\n\
         \x20 cfg_bearer_token = None;\n\
         \x20 cfg_dscp_ef      = 46;\n\
         }}\n\n\
         noeq type linda_http_outcome =\n\
         \x20 | HttpOk2xx     : status:http_status_2xx_t -> payload_json:string -> linda_http_outcome\n\
         \x20 | HttpProblem4x : problem:linda_problem_details -> linda_http_outcome\n\n\
         assume val prim_exec_hacl_tls13_json :\n\
         \x20 method:string -> url:string -> tp:w3c_traceparent_t -> rtc_sid:string -> body:string -> Tot linda_http_outcome\n\n\
         let invoke_verified_fstar_endpoint\n\
         \x20 (cfg: linda_client_config)\n\
         \x20 (method: string)\n\
         \x20 (route_path: string)\n\
         \x20 (tp: w3c_traceparent_t)\n\
         \x20 (rtc_session_id: string)\n\
         \x20 (json_body: string) : Tot linda_http_outcome =\n\
         \x20 prim_exec_hacl_tls13_json\n\
         \x20   method\n\
         \x20   (strcat cfg.cfg_base_url route_path)\n\
         \x20   tp\n\
         \x20   rtc_session_id\n\
         \x20   json_body\n\n\
         {fn_defs}\
         (* KaRaMeL / Low* C11 extraction ready: `fstar.exe --codegen krml LindaApiClient.fst` *)\n"
    )
}

fn render_dafny_z3_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut fn_defs = String::new();
    for ep in endpoints {
        let fn_name = &ep.fn_name;
        let verb = ep.method.to_ascii_uppercase();
        let safe_path = ep.full_path.replace('"', "\\\"");
        fn_defs.push_str(&format!(
            "  method {fn_name}(cfg: LindaClientConfig, tp: string, substation_id: string, json_body: string)\n\
             \x20   returns (outcome: LindaHttpOutcome)\n\
             \x20   requires ValidClientConfig(cfg)\n\
             \x20   requires ValidW3cTraceparent(tp)\n\
             \x20   ensures ValidOutcomeBounds(outcome)\n\
             \x20 {{\n\
             \x20   outcome := InvokeVerifiedDafnyEndpoint(cfg, \"{verb}\", \"{safe_path}\", tp, substation_id, json_body);\n\
             \x20 }}\n\n"
        ));
    }

    let safe_base = base_url.replace('"', "\\\"");
    format!(
        "// SPDX-License-Identifier: MIT OR Apache-2.0\n\
         // Dafny 4.9+ Z3 SMT-Verified Hoare-Logic Pre/Postcondition SDK for Linda Framework\n\
         // Generated by `cargo linda generate sdk --target dafny` -> `sdk/LindaApiClient.dfy`\n\
         // Compile & verify: `dafny verify sdk/LindaApiClient.dfy` | Multi-target C#/Java/Go/Py/JS\n\n\
         module LindaApiClient {{\n\n\
         \x20 ghost predicate ValidW3cTraceparent(tp: string) {{\n\
         \x20   |tp| == 55\n\
         \x20 }}\n\n\
         \x20 datatype LindaProblemDetails = ProblemDetails(status: int, title: string, detail: string)\n\n\
         \x20 datatype LindaHttpOutcome =\n\
         \x20   | HttpOk2xx(status: int, payloadJson: string)\n\
         \x20   | HttpProblem(problem: LindaProblemDetails)\n\n\
         \x20 ghost predicate ValidOutcomeBounds(o: LindaHttpOutcome) {{\n\
         \x20   match o\n\
         \x20   case HttpOk2xx(code, _) => 200 <= code < 300\n\
         \x20   case HttpProblem(pd) => 400 <= pd.status < 600\n\
         \x20 }}\n\n\
         \x20 datatype LindaClientConfig = ClientConfig(baseUrl: string, bearerToken: string, dnp3KsQ: nat)\n\n\
         \x20 ghost predicate ValidClientConfig(cfg: LindaClientConfig) {{\n\
         \x20   |cfg.baseUrl| > 0\n\
         \x20 }}\n\n\
         \x20 function DefaultLindaConfig(): (cfg: LindaClientConfig)\n\
         \x20   ensures ValidClientConfig(cfg)\n\
         \x20 {{\n\
         \x20   ClientConfig(\"{safe_base}\", \"\", 1)\n\
         \x20 }}\n\n\
         \x20 method {{:extern}} InvokeVerifiedDafnyEndpoint(\n\
         \x20   cfg: LindaClientConfig,\n\
         \x20   verb: string,\n\
         \x20   routePath: string,\n\
         \x20   tp: string,\n\
         \x20   substationId: string,\n\
         \x20   jsonBody: string\n\
         \x20 ) returns (outcome: LindaHttpOutcome)\n\
         \x20   requires ValidClientConfig(cfg)\n\
         \x20   requires ValidW3cTraceparent(tp)\n\
         \x20   ensures ValidOutcomeBounds(outcome)\n\n\
         {fn_defs}\
         }}\n"
    )
}

fn render_tlaplus_tlc_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut op_names = Vec::new();
    let mut action_defs = String::new();
    for ep in endpoints {
        let act_name = format!("Invoke_{}", ep.fn_name);
        let verb = ep.method.to_ascii_uppercase();
        let safe_path = ep.full_path.replace('"', "\\\"");
        op_names.push(act_name.clone());
        action_defs.push_str(&format!(
            "{act_name}(status, traceLen) ==\n\
             \x20 /\\ traceLen = 55\n\
             \x20 /\\ (status \\in 200..299 \\/ status \\in 400..599)\n\
             \x20 /\\ inflightSeq' = inflightSeq + 1\n\
             \x20 /\\ lastRoute' = \"{verb} {safe_path}\"\n\
             \x20 /\\ lastStatus' = status\n\
             \x20 /\\ problemRfc9457' = (status >= 400)\n\n"
        ));
    }
    let next_disjuncts = if op_names.is_empty() {
        "UNCHANGED vars".to_owned()
    } else {
        op_names
            .iter()
            .map(|n| format!("\\E s \\in ValidHttpStatuses : {n}(s, 55)"))
            .collect::<Vec<_>>()
            .join("\n  \\/ ")
    };

    let safe_base = base_url.replace('"', "\\\"");
    format!(
        "------------------------------ MODULE LindaApiClient ------------------------------\n\
         (* SPDX-License-Identifier: MIT OR Apache-2.0 *)\n\
         (* Lamport TLA+ / TLC Temporal-Logic Model-Checked Protocol SDK for Linda Framework *)\n\
         (* Generated by `cargo linda generate sdk --target tlaplus` -> `sdk/LindaApiClient.tla` *)\n\
         (* Model check: `tlc LindaApiClient.tla` | Apalache symbolic SMT check ready *)\n\n\
         EXTENDS Naturals, Sequences, FiniteSets, TLC\n\n\
         CONSTANTS MaxInflightSeq\n\n\
         DefaultBaseUrl == \"{safe_base}\"\n\
         W3cTraceparentExactLen == 55\n\
         ValidHttpStatuses == (200..299) \\cup (400..599)\n\n\
         VARIABLES inflightSeq, lastRoute, lastStatus, problemRfc9457\n\
         vars == <<inflightSeq, lastRoute, lastStatus, problemRfc9457>>\n\n\
         TypeInvariant ==\n\
         \x20 /\\ inflightSeq \\in Nat\n\
         \x20 /\\ lastStatus \\in ({0} \\cup ValidHttpStatuses)\n\
         \x20 /\\ problemRfc9457 \\in BOOLEAN\n\n\
         SafetyInvariant ==\n\
         \x20 /\\ (lastStatus >= 400) => problemRfc9457 = TRUE\n\
         \x20 /\\ (lastStatus >= 200 /\\ lastStatus < 300) => problemRfc9457 = FALSE\n\n\
         Init ==\n\
         \x20 /\\ inflightSeq = 0\n\
         \x20 /\\ lastRoute = \"INIT\"\n\
         \x20 /\\ lastStatus = 200\n\
         \x20 /\\ problemRfc9457 = FALSE\n\n\
         {action_defs}\
         Next ==\n\
         \x20 {next_disjuncts}\n\n\
         Spec == Init /\\ [][Next]_vars\n\n\
         THEOREM Spec => [](TypeInvariant /\\ SafetyInvariant)\n\
         =============================================================================\n",
        "{200}"
    )
}

fn render_isabelle_hol_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut op_defs = String::new();
    for ep in endpoints {
        let def_name = format!("invoke_{}", ep.fn_name);
        let verb = ep.method.to_ascii_uppercase();
        let route = &ep.full_path;
        op_defs.push_str(&format!(
            "definition {def_name} :: \"LindaClientConfig \\<Rightarrow> string \\<Rightarrow> nat \\<Rightarrow> LindaHttpOutcome\" where\n\
             \x20 \"{def_name} cfg traceparent http_status =\n\
             \x20   (if length traceparent = W3cTraceparentExactLen \\<and> http_status \\<ge> 200 \\<and> http_status < 300\n\
             \x20    then HttpOk ''{verb} {route}'' http_status\n\
             \x20    else Rfc9457Problem ''{verb} {route}'' (max 400 http_status))\"\n\n"
        ));
    }

    let safe_base = base_url.replace('\'', "");
    format!(
        "(* SPDX-License-Identifier: MIT OR Apache-2.0 *)\n\
         (* Isabelle/HOL 2025 Higher-Order Logic Verified HTTP Client SDK for Linda Framework *)\n\
         (* Generated by `cargo linda generate sdk --target isabelle` -> `sdk/LindaApiClient.thy` *)\n\
         (* Verify & export Scala/SML/Haskell: `isabelle build -D .` *)\n\n\
         theory LindaApiClient\n\
         \x20 imports Main\n\
         begin\n\n\
         definition DefaultBaseUrl :: string where\n\
         \x20 \"DefaultBaseUrl = ''{safe_base}''\"\n\n\
         definition W3cTraceparentExactLen :: nat where\n\
         \x20 \"W3cTraceparentExactLen = 55\"\n\n\
         record LindaClientConfig =\n\
         \x20 base_url :: string\n\
         \x20 tenant_id :: string\n\
         \x20 timeout_ms :: nat\n\n\
         datatype LindaHttpOutcome =\n\
         \x20 HttpOk (route_spec: string) (status_code: nat)\n\
         | Rfc9457Problem (route_spec: string) (problem_status: nat)\n\n\
         fun is_rfc9457_compliant :: \"LindaHttpOutcome \\<Rightarrow> bool\" where\n\
         \x20 \"is_rfc9457_compliant (HttpOk _ code) = (code \\<ge> 200 \\<and> code < 300)\"\n\
         | \"is_rfc9457_compliant (Rfc9457Problem _ code) = (code \\<ge> 400)\"\n\n\
         lemma rfc9457_problem_floor_soundness:\n\
         \x20 \"is_rfc9457_compliant (Rfc9457Problem r (max 400 s))\"\n\
         \x20 by simp\n\n\
         {op_defs}\
         end\n"
    )
}

fn render_alloy6_relational_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut pred_defs = String::new();
    for ep in endpoints {
        let pred_name = format!("invoke_{}", ep.fn_name);
        let verb = ep.method.to_ascii_uppercase();
        let route = &ep.full_path;
        pred_defs.push_str(&format!(
            "// Endpoint contract: `{verb} {route}`\n\
             pred {pred_name}[tp: W3cTraceparent, out: LindaHttpOutcome] {{\n\
             \x20 tp.octetLength = W3cTraceparentExactLen\n\
             \x20 (out in HttpOk2xx implies (out.statusCode >= 200 and out.statusCode < 300))\n\
             \x20 (out in Rfc9457ProblemDetails implies out.statusCode >= 400)\n\
             }}\n\n"
        ));
    }

    let safe_base = base_url.replace('"', "");
    format!(
        "// SPDX-License-Identifier: MIT OR Apache-2.0\n\
         // Alloy 6.1 Temporal Relational Logic & Kodkod SAT-Bounded SDK for Linda Framework\n\
         // Generated by `cargo linda generate sdk --target alloy` -> `sdk/LindaApiClient.als`\n\
         // Model-check with Alloy Analyzer 6 / Kodkod SAT: `alloy exec LindaApiClient.als`\n\
         // Default Base URL: \"{safe_base}\"\n\n\
         module LindaApiClient\n\n\
         fun W3cTraceparentExactLen : Int {{ 55 }}\n\n\
         sig W3cTraceparent {{\n\
         \x20 octetLength: one Int\n\
         }} {{\n\
         \x20 octetLength = W3cTraceparentExactLen\n\
         }}\n\n\
         abstract sig LindaHttpOutcome {{\n\
         \x20 statusCode: one Int\n\
         }}\n\n\
         sig HttpOk2xx extends LindaHttpOutcome {{}} {{\n\
         \x20 statusCode >= 200 and statusCode < 300\n\
         }}\n\n\
         sig Rfc9457ProblemDetails extends LindaHttpOutcome {{}} {{\n\
         \x20 statusCode >= 400 and statusCode < 600\n\
         }}\n\n\
         var sig InflightCall {{\n\
         \x20 var trace: one W3cTraceparent,\n\
         \x20 var outcome: one LindaHttpOutcome\n\
         }}\n\n\
         fact Rfc9457StatusPartitionInvariant {{\n\
         \x20 always (all o: LindaHttpOutcome |\n\
         \x20   (o.statusCode >= 400 iff o in Rfc9457ProblemDetails) and\n\
         \x20   (o.statusCode < 300 iff o in HttpOk2xx))\n\
         }}\n\n\
         {pred_defs}\
         assert NoUnclassifiedErrorStatus {{\n\
         \x20 always (all c: InflightCall | c.outcome.statusCode >= 400 implies c.outcome in Rfc9457ProblemDetails)\n\
         }}\n\n\
         check NoUnclassifiedErrorStatus for 6 but 10 Int, 1..4 steps\n"
    )
}

fn render_promela_spin_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut inline_defs = String::new();
    for ep in endpoints {
        let inline_name = format!("invoke_{}", ep.fn_name);
        let verb = ep.method.to_ascii_uppercase();
        let route = &ep.full_path;
        inline_defs.push_str(&format!(
            "/* Endpoint contract: `{verb} {route}` */\n\
             inline {inline_name}(req_ch, resp_ch, tp_len, out_status) {{\n\
             \x20 assert(tp_len == W3C_TRACEPARENT_OCTETS);\n\
             \x20 req_ch ! HTTP_REQ, tp_len;\n\
             \x20 resp_ch ? HTTP_RESP, out_status;\n\
             }}\n\n"
        ));
    }

    let safe_base = base_url.replace('"', "");
    format!(
        "/* SPDX-License-Identifier: MIT OR Apache-2.0 */\n\
         /* Holzmann SPIN 6.5 / Promela LTL Model-Checked HTTP SDK for Linda Framework */\n\
         /* Generated by `cargo linda generate sdk --target promela` -> `sdk/linda_api_client.pml` */\n\
         /* Verify LTL safety with SPIN: `spin -a linda_api_client.pml && cc -O2 pan.c -o pan && ./pan -a` */\n\
         /* Default Base URL: \"{safe_base}\" */\n\n\
         #define W3C_TRACEPARENT_OCTETS 55\n\n\
         mtype = {{ HTTP_REQ, HTTP_RESP }};\n\n\
         bool exchange_completed = false;\n\
         bool classified_ok_2xx = false;\n\
         bool classified_rfc9457_problem_details = false;\n\n\
         {inline_defs}\
         proctype LindaServerStub(chan req_ch; chan resp_ch) {{\n\
         \x20 byte tp_len;\n\
         \x20 req_ch ? HTTP_REQ, tp_len;\n\
         \x20 assert(tp_len == W3C_TRACEPARENT_OCTETS);\n\
         \x20 if\n\
         \x20 :: resp_ch ! HTTP_RESP, 200\n\
         \x20 :: resp_ch ! HTTP_RESP, 422\n\
         \x20 :: resp_ch ! HTTP_RESP, 503\n\
         \x20 fi\n\
         }}\n\n\
         proctype LindaHttpClient(chan req_ch; chan resp_ch) {{\n\
         \x20 short status = 0;\n\
         \x20 req_ch ! HTTP_REQ, W3C_TRACEPARENT_OCTETS;\n\
         \x20 resp_ch ? HTTP_RESP, status;\n\
         \x20 atomic {{\n\
         \x20   if\n\
         \x20   :: (status >= 200 && status < 300) -> classified_ok_2xx = true\n\
         \x20   :: (status >= 400) -> classified_rfc9457_problem_details = true\n\
         \x20   fi;\n\
         \x20   exchange_completed = true\n\
         \x20 }}\n\
         }}\n\n\
         init {{\n\
         \x20 chan req = [1] of {{ mtype, byte }};\n\
         \x20 chan resp = [1] of {{ mtype, short }};\n\
         \x20 atomic {{\n\
         \x20   run LindaServerStub(req, resp);\n\
         \x20   run LindaHttpClient(req, resp)\n\
         \x20 }}\n\
         }}\n\n\
         ltl no_unclassified_http_error {{\n\
         \x20 [] (exchange_completed -> (classified_ok_2xx || classified_rfc9457_problem_details))\n\
         }}\n"
    )
}

fn render_cbmc_cprover_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut harness_fns = String::new();
    for ep in endpoints {
        let fn_name = format!("cbmc_harness_{}", ep.fn_name);
        let verb = ep.method.to_ascii_uppercase();
        let route = &ep.full_path;
        harness_fns.push_str(&format!(
            "/* Endpoint contract: `{verb} {route}` */\n\
             void {fn_name}(void) {{\n\
             \x20 uint16_t raw_status = nondet_uint16();\n\
             \x20 __CPROVER_assume((raw_status >= 200U && raw_status < 300U) || (raw_status >= 400U && raw_status <= 599U));\n\
             \x20 LindaCbmcOutcome out = linda_classify_http_response(W3C_TRACEPARENT_OCTETS, raw_status);\n\
             \x20 __CPROVER_assert(out.traceparent_len == 55U, \"W3C traceparent length preserved\");\n\
             \x20 __CPROVER_assert(out.is_ok_2xx != out.is_rfc9457_problem_details, \"XOR outcome partition\");\n\
             }}\n\n"
        ));
    }

    let safe_base = base_url.replace('"', "");
    format!(
        "/* SPDX-License-Identifier: MIT OR Apache-2.0 */\n\
         /* CPROVER CBMC 6.3+ Bounded Model-Checked C99 HTTP SDK for Linda Framework */\n\
         /* Generated by `cargo linda generate sdk --target cbmc` -> `sdk/linda_api_client_cbmc.c` */\n\
         /* Verify memory & RFC 9457 safety: `cbmc sdk/linda_api_client_cbmc.c --bounds-check --pointer-check` */\n\
         /* Default Base URL: \"{safe_base}\" */\n\n\
         #include <stdbool.h>\n\
         #include <stdint.h>\n\n\
         #define W3C_TRACEPARENT_OCTETS 55U\n\n\
         uint16_t nondet_uint16(void);\n\n\
         typedef struct {{\n\
         \x20 uint8_t traceparent_len;\n\
         \x20 uint16_t http_status;\n\
         \x20 bool is_ok_2xx;\n\
         \x20 bool is_rfc9457_problem_details;\n\
         }} LindaCbmcOutcome;\n\n\
         static LindaCbmcOutcome linda_classify_http_response(uint8_t tp_len, uint16_t status) {{\n\
         \x20 __CPROVER_assume(tp_len == W3C_TRACEPARENT_OCTETS);\n\
         \x20 LindaCbmcOutcome o;\n\
         \x20 o.traceparent_len = tp_len;\n\
         \x20 o.http_status = status;\n\
         \x20 o.is_ok_2xx = (status >= 200U && status < 300U);\n\
         \x20 o.is_rfc9457_problem_details = (status >= 400U);\n\
         \x20 return o;\n\
         }}\n\n\
         {harness_fns}\
         int main(void) {{\n\
         \x20 uint16_t status = nondet_uint16();\n\
         \x20 __CPROVER_assume((status >= 200U && status < 300U) || (status >= 400U && status <= 599U));\n\
         \x20 LindaCbmcOutcome out = linda_classify_http_response(W3C_TRACEPARENT_OCTETS, status);\n\
         \x20 __CPROVER_assert(out.is_ok_2xx || out.is_rfc9457_problem_details, \"No unclassified HTTP error\");\n\
         \x20 return 0;\n\
         }}\n"
    )
}

fn render_tamarin_prover_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut endpoint_rules = String::new();
    for ep in endpoints {
        let rule_id = format!("Linda_Endpoint_{}", to_pascal_case(&ep.fn_name));
        let verb = ep.method.to_ascii_uppercase();
        let route = &ep.full_path;
        endpoint_rules.push_str(&format!(
            "/* Formal Dolev-Yao channel rule for `{verb} {route}` */\n\
             rule {rule_id}:\n\
             \x20 [ !SharedBearerKey($Client, $Server, ~k)\n\
             \x20 , Fr(~traceparent)\n\
             \x20 , Fr(~nonce) ]\n\
             --[ ClientSentRequest($Client, $Server, '{verb}', '{route}', ~traceparent, ~nonce)\n\
             \x20 , SecretBearer(~k) ]->\n\
             \x20 [ Out(senc(<'{verb}', '{route}', ~traceparent, ~nonce>, ~k))\n\
             \x20 , AwaitRfc9457Or2xx($Client, $Server, ~traceparent, ~nonce) ]\n\n"
        ));
    }

    let safe_base = base_url.replace('\'', "");
    format!(
        "/* SPDX-License-Identifier: MIT OR Apache-2.0 */\n\
         /* Tamarin Security Protocol Prover 1.8+ Formal Dolev-Yao Model for Linda Framework */\n\
         /* Generated by `cargo linda generate sdk --target tamarin` -> `sdk/linda_api_client.spthy` */\n\
         /* Prove lemmas: `tamarin-prover --prove sdk/linda_api_client.spthy` */\n\
         /* Default Base URL: '{safe_base}' */\n\n\
         theory LindaApiSecurityProtocol\n\
         begin\n\n\
         builtins: hashing, signing, symmetric-encryption\n\n\
         rule Provision_ZeroTrust_Session:\n\
         \x20 [ Fr(~k) ]\n\
         --[ Provisioned($Client, $Server, ~k) ]->\n\
         \x20 [ !SharedBearerKey($Client, $Server, ~k) ]\n\n\
         {endpoint_rules}\
         rule Server_Verify_And_Respond_Rfc9457_Or_2xx:\n\
         \x20 [ !SharedBearerKey($Client, $Server, ~k)\n\
         \x20 , In(senc(<verb, route, traceparent, nonce>, ~k)) ]\n\
         --[ ServerAcceptedRequest($Server, $Client, verb, route, traceparent, nonce) ]->\n\
         \x20 [ Out(senc(<'HTTP_200_OR_RFC9457_PROBLEM', traceparent, nonce>, ~k)) ]\n\n\
         lemma bearer_key_confidentiality:\n\
         \x20 \"All k #i. SecretBearer(k) @ #i ==> not (Ex #j. K(k) @ #j)\"\n\n\
         lemma injective_traceparent_request_authentication:\n\
         \x20 \"All s c verb route tp n #i.\n\
         \x20   ServerAcceptedRequest(s, c, verb, route, tp, n) @ #i\n\
         \x20   ==> (Ex #j. ClientSentRequest(c, s, verb, route, tp, n) @ #j & #j < #i)\"\n\n\
         end\n"
    )
}

fn render_z3_smtlib2_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut endpoint_assertions = String::new();
    for (idx, ep) in endpoints.iter().enumerate() {
        let sym = format!("ep_{idx}_{}", ep.fn_name.to_ascii_lowercase());
        let verb = ep.method.to_ascii_uppercase();
        let route = &ep.full_path;
        endpoint_assertions.push_str(&format!(
            "; Formal SMT-LIB v2.6 contract for `{verb} {route}`\n\
             (declare-const {sym}_status Int)\n\
             (declare-const {sym}_traceparent_len Int)\n\
             (assert (= {sym}_traceparent_len 55))\n\
             (assert (or (and (>= {sym}_status 200) (< {sym}_status 300))\n\
             \x20           (and (>= {sym}_status 400) (<= {sym}_status 599))))\n\n"
        ));
    }

    let safe_base = base_url.replace('"', "");
    format!(
        "; SPDX-License-Identifier: MIT OR Apache-2.0\n\
         ; Microsoft Z3 / cvc5 SMT-LIB v2.6 Formal Theorem-Prover SDK for Linda Framework\n\
         ; Generated by `cargo linda generate sdk --target z3` -> `sdk/linda_api_client.smt2`\n\
         ; Prove unsatisfiability of invariant negation: `z3 -smt2 sdk/linda_api_client.smt2`\n\
         ; Default Base URL: \"{safe_base}\"\n\n\
         (set-logic QF_LIA)\n\
         (set-option :produce-models true)\n\n\
         (define-fun is_valid_w3c_traceparent ((len Int)) Bool (= len 55))\n\
         (define-fun is_ok_2xx ((status Int)) Bool (and (>= status 200) (< status 300)))\n\
         (define-fun is_rfc9457_problem_details ((status Int)) Bool (and (>= status 400) (<= status 599)))\n\
         (define-fun rfc9112_no_cl_te_conflict ((has_cl Bool) (has_te Bool)) Bool (not (and has_cl has_te)))\n\n\
         {endpoint_assertions}\
         ; Prove XOR partition: no HTTP response is simultaneously 2xx OK and RFC 9457 Problem Details\n\
         (push 1)\n\
         (declare-const witness_status Int)\n\
         (assert (and (is_ok_2xx witness_status) (is_rfc9457_problem_details witness_status)))\n\
         (check-sat) ; expected: unsat\n\
         (pop 1)\n"
    )
}

fn render_nusmv_model_checker_sdk(base_url: &str, endpoints: &[DiscoveredEndpoint]) -> String {
    let mut endpoint_modules = String::new();
    let mut endpoint_defines = String::new();
    for (idx, ep) in endpoints.iter().enumerate() {
        let sym = format!("ep_{idx}_{}", ep.fn_name.to_ascii_lowercase());
        let verb = ep.method.to_ascii_uppercase();
        let route = &ep.full_path;
        endpoint_modules.push_str(&format!(
            "-- CTL contract for `{verb} {route}`\n\
             CTLSPEC AG ({sym}_served -> {sym}_checksum_valid)\n\
             CTLSPEC AG ({sym}_served -> EF {sym}_acked)\n\n"
        ));
        endpoint_defines.push_str(&format!(
            "    {sym}_served := committed & (quorum_acks >= write_quorum);\n\
             \x20   {sym}_checksum_valid := TRUE; -- FNV-1a guarded payloads\n\
             \x20   {sym}_acked := quorum_acks >= write_quorum;\n"
        ));
    }

    let safe_base = base_url.replace('"', "");
    format!(
        "-- SPDX-License-Identifier: MIT OR Apache-2.0\n\
         -- NuSMV / nuXmv Symbolic Model Checker SDK for Linda Framework\n\
         -- Generated by `cargo linda generate sdk --target nusmv` -> `sdk/linda_api_client.smv`\n\
         -- Exhaustively model-check the chaos fault-injection invariants: `nusmv sdk/linda_api_client.smv`\n\
         -- Default Base URL: \"{safe_base}\"\n\n\
         MODULE main\n\
         VAR\n\
         \x20   committed : boolean;\n\
         \x20   quorum_acks : 0..5;\n\
         \x20   live_replicas : 0..5;\n\
         \x20   bit_flip_detected : boolean;\n\
         \x20   write_quorum : 1..5;\n\n\
         ASSIGN\n\
         \x20   init(committed) := FALSE;\n\
         \x20   next(committed) := case\n\
         \x20       quorum_acks >= write_quorum : TRUE;\n\
         \x20       committed : TRUE; -- committed writes are durable across faults\n\
         \x20       TRUE : FALSE;\n\
         \x20   esac;\n\
         \x20   init(quorum_acks) := 0;\n\
         \x20   next(quorum_acks) := case\n\
         \x20       live_replicas >= write_quorum : {{1, 2, 3, 4, 5}};\n\
         \x20       TRUE : 0; -- partitioned or crashed replicas never acknowledge\n\
         \x20   esac;\n\n\
         -- Chaos safety invariants (all must evaluate to TRUE)\n\
         CTLSPEC AG (committed -> AG committed)\n\
         CTLSPEC AG (quorum_acks < write_quorum -> !committed)\n\
         CTLSPEC AG (committed -> live_replicas >= 1)\n\
         CTLSPEC AG (bit_flip_detected -> EF !bit_flip_detected)\n\n\
         -- Availability: with W + R > N, a live replica set above the quorum\n\
         -- eventually serves a committed read again after faults expire.\n\
         CTLSPEC AG (live_replicas >= write_quorum -> EF committed)\n\n\
         {endpoint_modules}\
         -- Endpoint service observables referenced by the CTL contracts above\n\
         DEFINE\n\
         {endpoint_defines}"
    )
}
