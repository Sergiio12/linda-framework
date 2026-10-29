//! Polyglot typed HTTP client SDK generator (`cargo linda generate sdk`).
//!
//! Scans `#[rest_controller("...")]` and route attributes (`#[get]`, `#[post]`,
//! `#[put]`, `#[patch]`, `#[delete]`) across `src/` and emits zero-dependency
//! client SDKs in TypeScript (`linda-client.ts`), C# / .NET for Windows 10
//! (`LindaApiClient.cs`), and Python 3 (`linda_client.py`) with W3C `traceparent`
//! propagation and RFC 9457 `ProblemDetails` error handling.

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

/// Target language(s) for SDK generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SdkTarget {
    TypeScript,
    CSharp,
    Python,
    All,
}

impl SdkTarget {
    fn parse(raw: &str) -> Result<Self, Box<dyn Error>> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ts" | "typescript" | "angular" => Ok(Self::TypeScript),
            "cs" | "csharp" | "dotnet" | "net" => Ok(Self::CSharp),
            "py" | "python" => Ok(Self::Python),
            "all" => Ok(Self::All),
            other => Err(input_error(format!(
                "unknown SDK target `{other}` (expected `typescript`, `csharp`, `python`, or `all`)"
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
                    "Usage: cargo linda generate sdk [--target typescript|csharp|python|all] [--base-url <url>] [--out <dir>] [--path <dir>] [--force]"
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
    if matches!(target, SdkTarget::CSharp | SdkTarget::All) {
        let p = sdk_dir.join("LindaApiClient.cs");
        write_sdk_file(&p, &render_csharp_sdk(&base_url, &endpoints), force)?;
        written.push(p);
    }
    if matches!(target, SdkTarget::Python | SdkTarget::All) {
        let p = sdk_dir.join("linda_client.py");
        write_sdk_file(&p, &render_python_sdk(&base_url, &endpoints), force)?;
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
