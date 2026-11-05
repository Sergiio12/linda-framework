//! Zero-dependency OpenAPI 3.1.0 specification generator and self-contained
//! interactive API Explorer HTML (`/docs`).
//!
//! Converts Axum/Linda route registrations (`:id`, `{id}`, `*tail`) into canonical
//! OpenAPI 3.1 paths (`/api/v1/pets/{id}`), pre-registers the standard **RFC 9457
//! `ProblemDetails`** error schema and HTTP Bearer JWT security scheme, and emits
//! a zero-CDN interactive Explorer HTML page with live `fetch`, JWT authorization,
//! `curl` snippets, and native **Windows 10 PowerShell (`Invoke-RestMethod`)**
//! snippets.

use std::collections::BTreeMap;

/// Canonical JSON Schema 2020-12 dialect URI for OpenAPI 3.1.0.
pub const OPENAPI_31_DIALECT: &str = "https://spec.openapis.org/oas/3.1/dialect/base";

/// Parameter location in an OpenAPI 3.1 operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterLocation {
    Path,
    Query,
    Header,
}

impl ParameterLocation {
    /// OpenAPI `in` field value.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Query => "query",
            Self::Header => "header",
        }
    }
}

/// One typed parameter on an OpenAPI 3.1 operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenApiParamSpec {
    pub name: String,
    pub location: ParameterLocation,
    pub required: bool,
    pub schema_type: String,
    pub description: Option<String>,
}

impl OpenApiParamSpec {
    /// Creates a required path parameter.
    pub fn path(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            location: ParameterLocation::Path,
            required: true,
            schema_type: "string".to_string(),
            description: None,
        }
    }

    /// Creates a query parameter.
    pub fn query(name: impl Into<String>, schema_type: impl Into<String>, required: bool) -> Self {
        Self {
            name: name.into(),
            location: ParameterLocation::Query,
            required,
            schema_type: schema_type.into(),
            description: None,
        }
    }
}

/// Metadata describing one endpoint in [`OpenApi31Spec`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenApiEndpointSpec {
    pub path: String,
    pub method: String,
    pub summary: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub query_and_header_params: Vec<OpenApiParamSpec>,
    pub has_json_body: bool,
    pub bearer_auth: bool,
}

impl OpenApiEndpointSpec {
    /// Creates an endpoint descriptor for `path` and HTTP `method`.
    pub fn new(path: impl Into<String>, method: impl Into<String>) -> Self {
        let method_lc = method.into().trim().to_ascii_lowercase();
        let has_body = matches!(method_lc.as_str(), "post" | "put" | "patch");
        Self {
            path: path.into(),
            method: method_lc,
            summary: None,
            description: None,
            tags: Vec::new(),
            query_and_header_params: Vec::new(),
            has_json_body: has_body,
            bearer_auth: false,
        }
    }

    /// Sets the operation summary.
    pub fn with_summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = Some(summary.into());
        self
    }

    /// Adds a tag to group the operation in the Explorer UI.
    pub fn with_tag(mut self, tag: impl Into<String>) -> Self {
        let t = tag.into();
        if !self.tags.contains(&t) {
            self.tags.push(t);
        }
        self
    }

    /// Marks the operation as requiring an `Authorization: Bearer <jwt>` header.
    pub fn with_bearer_auth(mut self, enabled: bool) -> Self {
        self.bearer_auth = enabled;
        self
    }

    /// Adds a query or header parameter.
    pub fn with_parameter(mut self, param: OpenApiParamSpec) -> Self {
        self.query_and_header_params.push(param);
        self
    }
}

/// Pure-Rust OpenAPI 3.1.0 specification builder.
#[derive(Debug, Clone)]
pub struct OpenApi31Spec {
    pub title: String,
    pub version: String,
    pub description: Option<String>,
    pub servers: Vec<String>,
    pub endpoints: Vec<OpenApiEndpointSpec>,
}

impl OpenApi31Spec {
    /// Creates a new OpenAPI 3.1.0 document builder.
    pub fn new(title: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            version: version.into(),
            description: None,
            servers: Vec::new(),
            endpoints: Vec::new(),
        }
    }

    /// Sets the API description.
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Adds a server base URL (e.g. `http://localhost:8080`).
    pub fn add_server(mut self, url: impl Into<String>) -> Self {
        self.servers.push(url.into());
        self
    }

    /// Registers one [`OpenApiEndpointSpec`].
    pub fn add_endpoint(mut self, endpoint: OpenApiEndpointSpec) -> Self {
        self.endpoints.push(endpoint);
        self
    }

    /// Imports routes directly from `(path, method)` pairs (such as controller `ROUTES`).
    pub fn with_routes<'a>(mut self, routes: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        for (path, method) in routes {
            self.endpoints.push(OpenApiEndpointSpec::new(path, method));
        }
        self
    }

    /// Normalizes an Axum path (`/pets/:id` or `/files/*rest`) into OpenAPI `{param}`
    /// syntax and returns `(normalized_path, path_parameter_names)`.
    pub fn normalize_axum_path(raw_path: &str) -> (String, Vec<String>) {
        let mut params = Vec::new();
        let mut segments = Vec::new();
        for seg in raw_path.split('/') {
            if seg.is_empty() {
                continue;
            }
            if let Some(rest) = seg.strip_prefix(':').or_else(|| seg.strip_prefix('*')) {
                if !rest.is_empty() {
                    params.push(rest.to_string());
                    segments.push(format!("{{{rest}}}"));
                    continue;
                }
            }
            if let Some(inner) = seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                let clean = inner.strip_prefix('*').unwrap_or(inner);
                if !clean.is_empty() {
                    params.push(clean.to_string());
                    segments.push(format!("{{{clean}}}"));
                    continue;
                }
            }
            segments.push(seg.to_string());
        }
        let normalized = if segments.is_empty() {
            "/".to_string()
        } else {
            format!("/{}", segments.join("/"))
        };
        (normalized, params)
    }

    /// Renders the complete **OpenAPI 3.1.0** specification as deterministic JSON.
    pub fn render_json(&self) -> String {
        let mut grouped: BTreeMap<String, BTreeMap<String, (&OpenApiEndpointSpec, Vec<String>)>> =
            BTreeMap::new();
        let mut any_bearer = false;

        for ep in &self.endpoints {
            if ep.bearer_auth {
                any_bearer = true;
            }
            let (norm_path, path_params) = Self::normalize_axum_path(&ep.path);
            grouped
                .entry(norm_path)
                .or_default()
                .insert(ep.method.clone(), (ep, path_params));
        }

        let mut out = String::from("{\"openapi\":\"3.1.0\",\"jsonSchemaDialect\":");
        push_json_str(&mut out, OPENAPI_31_DIALECT);
        out.push_str(",\"info\":{\"title\":");
        push_json_str(&mut out, &self.title);
        out.push_str(",\"version\":");
        push_json_str(&mut out, &self.version);
        if let Some(desc) = &self.description {
            out.push_str(",\"description\":");
            push_json_str(&mut out, desc);
        }
        out.push('}');

        if !self.servers.is_empty() {
            out.push_str(",\"servers\":[");
            for (idx, srv) in self.servers.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                out.push_str("{\"url\":");
                push_json_str(&mut out, srv);
                out.push('}');
            }
            out.push(']');
        }

        out.push_str(",\"paths\":{");
        for (p_idx, (path, methods)) in grouped.iter().enumerate() {
            if p_idx > 0 {
                out.push(',');
            }
            push_json_str(&mut out, path);
            out.push_str(":{");
            for (m_idx, (method, (ep, path_params))) in methods.iter().enumerate() {
                if m_idx > 0 {
                    out.push(',');
                }
                push_json_str(&mut out, method);
                out.push_str(":{");
                let op_id = format!(
                    "{}_{}",
                    method,
                    path.trim_matches('/')
                        .replace(['/', '{', '}', '-'], "_")
                        .trim_matches('_')
                );
                out.push_str("\"operationId\":");
                push_json_str(&mut out, &op_id);

                if let Some(sum) = &ep.summary {
                    out.push_str(",\"summary\":");
                    push_json_str(&mut out, sum);
                }
                if let Some(desc) = &ep.description {
                    out.push_str(",\"description\":");
                    push_json_str(&mut out, desc);
                }
                if !ep.tags.is_empty() {
                    out.push_str(",\"tags\":[");
                    for (t_i, tag) in ep.tags.iter().enumerate() {
                        if t_i > 0 {
                            out.push(',');
                        }
                        push_json_str(&mut out, tag);
                    }
                    out.push(']');
                }

                let total_params = path_params.len() + ep.query_and_header_params.len();
                if total_params > 0 {
                    out.push_str(",\"parameters\":[");
                    let mut emitted = 0usize;
                    for pp in path_params {
                        if emitted > 0 {
                            out.push(',');
                        }
                        emitted += 1;
                        out.push_str("{\"name\":");
                        push_json_str(&mut out, pp);
                        out.push_str(
                            ",\"in\":\"path\",\"required\":true,\"schema\":{\"type\":\"string\"}}",
                        );
                    }
                    for qp in &ep.query_and_header_params {
                        if emitted > 0 {
                            out.push(',');
                        }
                        emitted += 1;
                        out.push_str("{\"name\":");
                        push_json_str(&mut out, &qp.name);
                        out.push_str(",\"in\":");
                        push_json_str(&mut out, qp.location.as_str());
                        out.push_str(&format!(
                            ",\"required\":{},\"schema\":{{\"type\":",
                            qp.required
                        ));
                        push_json_str(&mut out, &qp.schema_type);
                        out.push_str("}}");
                    }
                    out.push(']');
                }

                if ep.has_json_body {
                    out.push_str(
                        ",\"requestBody\":{\"required\":true,\"content\":{\"application/json\":{\"schema\":{\"type\":\"object\"}}}}",
                    );
                }
                if ep.bearer_auth {
                    out.push_str(",\"security\":[{\"bearerAuth\":[]}]");
                }

                let ok_code = if method == "post" { "201" } else { "200" };
                out.push_str(",\"responses\":{\"");
                out.push_str(ok_code);
                out.push_str("\":{\"description\":\"Successful response\"},\"default\":{\"description\":\"RFC 9457 Problem Details\",\"content\":{\"application/problem+json\":{\"schema\":{\"$ref\":\"#/components/schemas/ProblemDetails\"}}}}}");

                out.push('}');
            }
            out.push('}');
        }
        out.push('}');

        // Components: always publish RFC 9457 ProblemDetails + optional bearerAuth
        out.push_str(",\"components\":{\"schemas\":{\"ProblemDetails\":{\"type\":\"object\",\"required\":[\"type\",\"title\",\"status\"],\"properties\":{\"type\":{\"type\":\"string\",\"format\":\"uri-reference\"},\"title\":{\"type\":\"string\"},\"status\":{\"type\":\"integer\"},\"detail\":{\"type\":[\"string\",\"null\"]},\"instance\":{\"type\":[\"string\",\"null\"]}}}}");
        if any_bearer {
            out.push_str(",\"securitySchemes\":{\"bearerAuth\":{\"type\":\"http\",\"scheme\":\"bearer\",\"bearerFormat\":\"JWT\"}}");
        }
        out.push_str("}}");
        out
    }
}

/// Renders a self-contained, zero-CDN interactive **OpenAPI Explorer HTML** page
/// that loads `spec_url` (e.g. `/openapi.json`), supports live `fetch` requests,
/// JWT Bearer token authorization, `curl` copyable snippets, and **Windows 10
/// PowerShell (`Invoke-RestMethod`)** snippets.
pub fn render_openapi_explorer_html(title: &str, spec_url: &str) -> String {
    let escaped_title = escape_html(title);
    let mut escaped_url = String::new();
    push_json_str(&mut escaped_url, spec_url);

    format!(
        r#"<!DOCTYPE html>
<html lang="es">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{escaped_title} — Linda OpenAPI Explorer</title>
<style>
:root {{ --bg:#0f172a; --card:#1e293b; --muted:#94a3b8; --fg:#f8fafc; --accent:#38bdf8; --ok:#22c55e; --warn:#f59e0b; --err:#ef4444; --border:#334155; }}
* {{ box-sizing:border-box; }}
body {{ margin:0; font-family:system-ui,-apple-system,Segoe UI,Roboto,sans-serif; background:var(--bg); color:var(--fg); line-height:1.5; }}
header {{ padding:1.25rem 2rem; border-bottom:1px solid var(--border); display:flex; flex-wrap:wrap; gap:1rem; justify-content:space-between; align-items:center; background:#0b1120; }}
.badge {{ background:#0284c7; color:#fff; padding:0.15rem 0.55rem; border-radius:999px; font-size:0.75rem; font-weight:700; margin-left:0.5rem; }}
main {{ max-width:1100px; margin:1.5rem auto; padding:0 1.25rem 3rem; }}
.auth-bar {{ background:var(--card); border:1px solid var(--border); border-radius:0.5rem; padding:0.85rem 1rem; margin-bottom:1.25rem; display:flex; gap:0.75rem; align-items:center; }}
.auth-bar input {{ flex:1; background:#0f172a; border:1px solid var(--border); color:var(--fg); padding:0.45rem 0.65rem; border-radius:0.375rem; }}
.op {{ background:var(--card); border:1px solid var(--border); border-radius:0.5rem; margin-bottom:0.85rem; overflow:hidden; }}
.op-head {{ padding:0.75rem 1rem; display:flex; gap:0.75rem; align-items:center; cursor:pointer; user-select:none; }}
.method {{ font-weight:700; font-size:0.78rem; text-transform:uppercase; padding:0.2rem 0.55rem; border-radius:0.3rem; min-width:4.4rem; text-align:center; background:#334155; }}
.m-get {{ background:#0369a1; }} .m-post {{ background:#15803d; }} .m-put,.m-patch {{ background:#b45309; }} .m-delete {{ background:#b91c1c; }}
.path {{ font-family:ui-monospace,Consolas,monospace; font-size:0.92rem; }}
.summary {{ color:var(--muted); font-size:0.85rem; margin-left:auto; }}
.op-body {{ display:none; padding:1rem; border-top:1px solid var(--border); background:#131c2e; }}
.op.open .op-body {{ display:block; }}
textarea,input.param {{ width:100%; background:#0f172a; color:var(--fg); border:1px solid var(--border); border-radius:0.375rem; padding:0.5rem; font-family:ui-monospace,Consolas,monospace; font-size:0.85rem; margin-top:0.35rem; }}
button {{ background:var(--accent); color:#082f49; border:none; border-radius:0.375rem; padding:0.45rem 0.9rem; font-weight:700; cursor:pointer; margin-top:0.65rem; margin-right:0.5rem; }}
pre {{ background:#090d16; border:1px solid var(--border); border-radius:0.375rem; padding:0.75rem; overflow-x:auto; font-size:0.82rem; }}
</style>
</head>
<body>
<header>
  <div><strong id="api-title">{escaped_title}</strong><span class="badge" id="oas-ver">OpenAPI</span></div>
  <a href={escaped_url} style="color:var(--accent);text-decoration:none;font-size:0.88rem">Descargar JSON ({spec_url})</a>
</header>
<main>
  <div class="auth-bar">
    <label for="jwt"><strong>Bearer JWT:</strong></label>
    <input id="jwt" type="password" placeholder="Pega un token JWT opcional para cabeceras Authorization: Bearer ...">
  </div>
  <div id="ops">Cargando especificación OpenAPI...</div>
</main>
<script>
const SPEC_URL = {escaped_url};
function esc(s) {{ return String(s ?? '').replace(/[&<>"']/g, c => ({{'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}}[c])); }}
async function boot() {{
  const res = await fetch(SPEC_URL);
  const spec = await res.json();
  document.getElementById('api-title').textContent = (spec.info?.title || 'Linda API') + ' v' + (spec.info?.version || '0.1.0');
  document.getElementById('oas-ver').textContent = 'OpenAPI ' + (spec.openapi || '3.1');
  const root = document.getElementById('ops');
  root.innerHTML = '';
  const paths = spec.paths || {{}};
  for (const [path, methods] of Object.entries(paths)) {{
    for (const [method, meta] of Object.entries(methods)) {{
      const card = document.createElement('div');
      card.className = 'op';
      const params = (meta.parameters || []).filter(p => p.in === 'path');
      const hasBody = !!meta.requestBody || ['post','put','patch'].includes(method.toLowerCase());
      card.innerHTML = `
        <div class="op-head">
          <span class="method m-${{esc(method.toLowerCase())}}">${{esc(method)}}</span>
          <span class="path">${{esc(path)}}</span>
          <span class="summary">${{esc(meta.summary || meta.operationId || '')}}</span>
        </div>
        <div class="op-body">
          ${{params.map(p => `<label>${{esc(p.name)}} (path): <input class="param" data-param="${{esc(p.name)}}" value="1"></label>`).join('<br>')}}
          ${{hasBody ? '<label>JSON Body:<textarea rows="4">{{}}</textarea></label>' : ''}}
          <div>
            <button type="button" class="run-btn">Ejecutar petición</button>
          </div>
          <pre class="snippet"></pre>
          <pre class="out">Pulsa "Ejecutar petición" para inspeccionar estado HTTP y cuerpo JSON / RFC 9457.</pre>
        </div>`;
      card.querySelector('.op-head').onclick = () => card.classList.toggle('open');
      card.querySelector('.run-btn').onclick = async () => {{
        let resolved = path;
        card.querySelectorAll('input.param').forEach(inp => {{
          resolved = resolved.replace('{{' + inp.dataset.param + '}}', encodeURIComponent(inp.value));
        }});
        const jwt = document.getElementById('jwt').value.trim();
        const headers = {{}};
        if (jwt) headers['Authorization'] = 'Bearer ' + jwt;
        const bodyEl = card.querySelector('textarea');
        const opts = {{ method: method.toUpperCase(), headers }};
        if (bodyEl && bodyEl.value.trim()) {{
          headers['Content-Type'] = 'application/json';
          opts.body = bodyEl.value;
        }}
        const url = window.location.origin + resolved;
        const psAuth = jwt ? ` -Headers @{{ Authorization = 'Bearer ${{jwt}}' }}` : '';
        card.querySelector('.snippet').textContent =
          `# Windows 10 PowerShell:\nInvoke-RestMethod -Method ${{opts.method}} -Uri '${{url}}'${{psAuth}}\n# POSIX curl:\ncurl -i -X ${{opts.method}} '${{url}}'`;
        const resp = await fetch(resolved, opts);
        const text = await resp.text();
        card.querySelector('.out').textContent = `HTTP ${{resp.status}} ${{resp.statusText}}\n\n${{text}}`;
      }};
      root.appendChild(card);
    }}
  }}
}}
boot();
</script>
</body>
</html>
"#
    )
}

fn escape_html(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

fn push_json_str(out: &mut String, value: &str) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_openapi_31_document_with_path_params_problem_details_and_bearer() {
        let spec = OpenApi31Spec::new("Petclinic Clean API", "0.1.0")
            .with_description("Clean Architecture REST API")
            .add_server("http://localhost:8080")
            .add_endpoint(
                OpenApiEndpointSpec::new("/api/v1/pets/:id", "GET")
                    .with_summary("Fetch pet by identifier")
                    .with_tag("pets")
                    .with_bearer_auth(true),
            )
            .add_endpoint(
                OpenApiEndpointSpec::new("/api/v1/pets", "POST")
                    .with_summary("Register pet")
                    .with_tag("pets"),
            );

        let json = spec.render_json();
        assert!(json.contains("\"openapi\":\"3.1.0\""));
        assert!(json.contains(OPENAPI_31_DIALECT));
        assert!(json.contains("\"/api/v1/pets/{id}\""));
        assert!(json.contains("\"ProblemDetails\""));
        assert!(json.contains("\"bearerAuth\""));
        assert!(json.contains("\"201\":{\"description\":\"Successful response\"}"));
    }

    #[test]
    fn explorer_html_embeds_powershell_and_curl_helpers_without_external_cdns() {
        let html = render_openapi_explorer_html("Ventas <API>", "/openapi.json");
        assert!(html.contains("Ventas &lt;API&gt;"));
        assert!(html.contains("Invoke-RestMethod"));
        assert!(!html.contains("https://unpkg.com"));
        assert!(!html.contains("https://cdn.jsdelivr.net"));
    }
}
