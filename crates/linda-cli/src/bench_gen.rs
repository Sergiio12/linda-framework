//! Grafana k6 + Windows 10 PowerShell 5.1 RunspacePool load-test & SLO benchmark
//! generator (`cargo linda generate loadtest`).
//!
//! Discovers read-safe HTTP routes (`GET` without path parameters, falling back to
//! `/actuator/health`) and emits:
//! - `loadtest/k6_smoke_and_slo.js` (Grafana k6 ES6 script with SRE SLO thresholds)
//! - `loadtest/Invoke-LindaLoadTest.ps1` (100% ASCII Windows 10 PowerShell 5.1
//!   RunspacePool concurrent load & p50/p95/p99 latency benchmark requiring zero
//!   external binaries on Windows 10)

use super::error::input_error;
use super::sdk_gen::{discover_endpoints, DiscoveredEndpoint};
use std::error::Error;
use std::fs;
use std::path::PathBuf;

pub(super) fn generate_loadtest(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut base_url = "http://127.0.0.1:8080".to_owned();
    let mut vus: u32 = 20;
    let mut duration = "30s".to_owned();
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--url" | "--base-url" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--url`"))?;
                base_url = raw.trim_end_matches('/').to_owned();
            }
            "--vus" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--vus`"))?;
                vus = raw
                    .parse::<u32>()
                    .ok()
                    .filter(|&n| (1..=1_000).contains(&n))
                    .ok_or_else(|| input_error("`--vus` must be an integer in 1..=1000"))?;
            }
            "--duration" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--duration`"))?;
                if raw.trim().is_empty() || !raw.bytes().all(|b| b.is_ascii_alphanumeric()) {
                    return Err(input_error(
                        "`--duration` must be an ASCII duration such as `30s` or `2m`",
                    ));
                }
                duration = raw.trim().to_owned();
            }
            "--out" | "-o" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--out`"))?;
                out_dir = Some(PathBuf::from(raw));
            }
            "--path" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--path`"))?;
                root = PathBuf::from(raw);
            }
            "--force" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate loadtest [--url <base_url>] [--vus 20] [--duration 30s] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate loadtest` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let src_dir = root.join("src");
    let endpoints = if src_dir.is_dir() {
        discover_endpoints(&src_dir)?
    } else {
        Vec::new()
    };
    let get_paths = select_safe_get_paths(&endpoints);

    let target_dir = out_dir.unwrap_or_else(|| root.join("loadtest"));
    fs::create_dir_all(&target_dir)?;

    let files = [
        (
            target_dir.join("k6_smoke_and_slo.js"),
            render_k6_script(&base_url, vus, &duration, &get_paths),
        ),
        (
            target_dir.join("Invoke-LindaLoadTest.ps1"),
            render_windows10_ps1_loadtest(&base_url, vus, &get_paths),
        ),
    ];

    for (path, content) in &files {
        if path.exists() && !force {
            return Err(input_error(format!(
                "`{}` already exists (pass `--force` to overwrite)",
                path.display()
            )));
        }
        fs::write(path, content)?;
    }

    println!(
        "Generated {} load-test & SLO benchmark file(s) in {}",
        files.len(),
        target_dir.display()
    );
    Ok(())
}

fn select_safe_get_paths(endpoints: &[DiscoveredEndpoint]) -> Vec<String> {
    let mut paths: Vec<String> = endpoints
        .iter()
        .filter(|ep| ep.method == "GET" && ep.path_params.is_empty())
        .map(|ep| ep.full_path.clone())
        .collect();
    if !paths.iter().any(|p| p == "/actuator/health") {
        paths.insert(0, "/actuator/health".to_owned());
    }
    paths
}

fn render_k6_script(base_url: &str, vus: u32, duration: &str, get_paths: &[String]) -> String {
    let routes_js = get_paths
        .iter()
        .map(|p| format!("  '{p}',"))
        .collect::<Vec<_>>()
        .join("\n");

    format!(
        r##"// Auto-generated by `cargo linda generate loadtest` — Grafana k6 SLO suite
import http from 'k6/http';
import {{ check, sleep }} from 'k6';

export const options = {{
  vus: {vus},
  duration: '{duration}',
  thresholds: {{
    http_req_failed: ['rate<0.001'],
    http_req_duration: ['p(95)<200', 'p(99)<500'],
  }},
}};

const BASE_URL = __ENV.LINDA_BASE_URL || '{base_url}';
const ROUTES = [
{routes_js}
];

function randomHex(len) {{
  let out = '';
  const hex = '0123456789abcdef';
  for (let i = 0; i < len; i++) {{
    out += hex[Math.floor(Math.random() * 16)];
  }}
  return out;
}}

export default function () {{
  const headers = {{
    Accept: 'application/json',
    traceparent: `00-${{randomHex(32)}}-${{randomHex(16)}}-01`,
  }};
  for (const route of ROUTES) {{
    const res = http.get(`${{BASE_URL}}${{route}}`, {{ headers }});
    check(res, {{
      'status is 2xx': (r) => r.status >= 200 && r.status < 300,
    }});
  }}
  sleep(0.05);
}}
"##
    )
}

fn render_windows10_ps1_loadtest(base_url: &str, vus: u32, get_paths: &[String]) -> String {
    let primary_path = get_paths
        .first()
        .map(String::as_str)
        .unwrap_or("/actuator/health");
    let total_requests = vus.saturating_mul(25).max(50);

    format!(
        r##"# Auto-generated by `cargo linda generate loadtest` (Windows 10 PowerShell 5.1 ASCII-safe)
param(
    [string]$BaseUrl = '{base_url}',
    [string]$Path = '{primary_path}',
    [int]$Concurrency = {vus},
    [int]$TotalRequests = {total_requests}
)

$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$targetUri = $BaseUrl.TrimEnd('/') + $Path

$pool = [RunspaceFactory]::CreateRunspacePool(1, [Math]::Max(1, $Concurrency))
$pool.Open()
$jobs = New-Object System.Collections.Generic.List[object]

$worker = {{
    param([string]$Uri)
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    try {{
        $req = [System.Net.HttpWebRequest]::Create($Uri)
        $req.Method = 'GET'
        $req.Timeout = 10000
        $resp = [System.Net.HttpWebResponse]$req.GetResponse()
        $code = [int]$resp.StatusCode
        $resp.Close()
        $sw.Stop()
        return [PSCustomObject]@{{ Ok = ($code -ge 200 -and $code -lt 300); ElapsedMs = $sw.Elapsed.TotalMilliseconds }}
    }} catch {{
        $sw.Stop()
        return [PSCustomObject]@{{ Ok = $false; ElapsedMs = $sw.Elapsed.TotalMilliseconds }}
    }}
}}

for ($i = 0; $i -lt $TotalRequests; $i++) {{
    $ps = [PowerShell]::Create().AddScript($worker).AddArgument($targetUri)
    $ps.RunspacePool = $pool
    $jobs.Add([PSCustomObject]@{{ Pipe = $ps; Handle = $ps.BeginInvoke() }})
}}

$latencies = New-Object System.Collections.Generic.List[double]
$failures = 0
foreach ($job in $jobs) {{
    $res = $job.Pipe.EndInvoke($job.Handle)
    $job.Pipe.Dispose()
    foreach ($item in $res) {{
        $latencies.Add([double]$item.ElapsedMs)
        if (-not $item.Ok) {{ $failures++ }}
    }}
}}
$pool.Close()
$pool.Dispose()

$latencies.Sort()
$count = [Math]::Max(1, $latencies.Count)
$p50 = $latencies[[Math]::Min($count - 1, [int][Math]::Floor($count * 0.50))]
$p95 = $latencies[[Math]::Min($count - 1, [int][Math]::Floor($count * 0.95))]
$p99 = $latencies[[Math]::Min($count - 1, [int][Math]::Floor($count * 0.99))]

[PSCustomObject]@{{
    TargetUri      = $targetUri
    TotalRequests  = $latencies.Count
    FailedRequests = $failures
    P50Ms          = [Math]::Round($p50, 2)
    P95Ms          = [Math]::Round($p95, 2)
    P99Ms          = [Math]::Round($p99, 2)
}}
"##
    )
}
