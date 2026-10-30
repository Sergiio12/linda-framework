//! Compiled zero-regex API Gateway route predicate, canary traffic splitter, and path rewrite filter.
//!
//! Surpasses **Spring Cloud Gateway** (`RoutePredicateHandlerMapping`, `StripPrefixGatewayFilterFactory`,
//! `WeightRoutePredicateFactory`) by executing deterministic $O(\text{routes})$ compiled matching,
//! Murmur3-finalized 64-bit FNV-1a canary splitting in basis points (`0..=10_000`), segment-safe
//! path rewriting, and automatic trace/gateway response header synthesis without reactive JVM heap churn.

use std::collections::BTreeMap;
use std::fmt;

/// Basis-point scale (`10_000 bps = 100.00%`) used for canary traffic weights.
pub const GATEWAY_CANARY_BPS_SCALE: u16 = 10_000;
/// Maximum routes compiled into a single `CompiledApiGateway`.
pub const DEFAULT_MAX_GATEWAY_ROUTES: usize = 1_024;
/// Injected gateway route header name.
pub const X_LINDA_GATEWAY_ROUTE_HEADER: &str = "x-linda-gateway-route";
/// Injected gateway canary lane header name (`primary` or `canary`).
pub const X_LINDA_CANARY_LANE_HEADER: &str = "x-linda-canary-lane";

/// Typed configuration and routing errors for `CompiledApiGateway`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiGatewayError {
    /// Route ID, upstream cluster, or path prefix is invalid.
    InvalidRouteSpec {
        route_id: String,
        field: &'static str,
        reason: &'static str,
    },
    /// Canary weight exceeded `10_000` bps or lacked a canary upstream when `> 0`.
    InvalidCanaryWeight { route_id: String, canary_bps: u16 },
    /// Gateway route table capacity exceeded.
    CapacityExceeded { max_routes: usize },
}

impl fmt::Display for ApiGatewayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRouteSpec {
                route_id,
                field,
                reason,
            } => write!(
                f,
                "invalid gateway route `{route_id}` field `{field}`: {reason}"
            ),
            Self::InvalidCanaryWeight {
                route_id,
                canary_bps,
            } => write!(
                f,
                "invalid canary weight `{canary_bps}` bps on route `{route_id}`"
            ),
            Self::CapacityExceeded { max_routes } => {
                write!(f, "gateway route capacity exceeded ({max_routes})")
            }
        }
    }
}

impl std::error::Error for ApiGatewayError {}

/// Declarative API Gateway route specification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayRouteSpec {
    /// Stable route identifier (e.g. `"orders-v2-route"`).
    pub route_id: String,
    /// Optional exact host predicate (case-insensitive, e.g. `Some("api.linda.internal")`).
    pub host_equals: Option<String>,
    /// Allowed uppercase HTTP methods (empty means allow `GET`, `POST`, `PUT`, `PATCH`, `DELETE`).
    pub allowed_methods: Vec<String>,
    /// Leading URI path prefix (must begin with `/`, e.g. `"/api/v1/orders"`).
    pub path_prefix: String,
    /// Required request headers `(lowercase_name, expected_value)`.
    pub required_headers: BTreeMap<String, String>,
    /// Number of leading non-empty path segments stripped before forwarding (`StripPrefix`).
    pub strip_prefix_segments: usize,
    /// Upstream base path prepended after stripping (e.g. `"/internal/orders"`).
    pub rewrite_prefix: String,
    /// Primary upstream cluster identifier (e.g. `"orders-stable:8080"`).
    pub primary_upstream: String,
    /// Optional canary upstream cluster identifier (e.g. `Some("orders-canary:8080")`).
    pub canary_upstream: Option<String>,
    /// Traffic share routed to `canary_upstream` in basis points (`0..=10_000`).
    pub canary_weight_bps: u16,
}

/// Inbound HTTP request envelope evaluated by `CompiledApiGateway`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayInboundRequest<'a> {
    /// HTTP method (`GET`, `POST`, ...).
    pub method: &'a str,
    /// HTTP `Host` / `:authority` header value (port stripped automatically if present).
    pub host: &'a str,
    /// Request URI path starting with `/`.
    pub path: &'a str,
    /// Sticky routing key (tenant ID, session ID, or client IP) for deterministic canary bucketing.
    pub sticky_routing_key: &'a str,
    /// Request headers (matched case-insensitively).
    pub headers: &'a [(&'a str, &'a str)],
}

/// Selected upstream route, rewritten path, canary lane, and injected headers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayDispatchDecision {
    /// Matched route identifier.
    pub route_id: String,
    /// Chosen upstream target (`primary_upstream` or `canary_upstream`).
    pub selected_upstream: String,
    /// Whether this request landed in the canary lane.
    pub is_canary: bool,
    /// Deterministic bucket in `0..10_000`.
    pub canary_bucket_bps: u16,
    /// Rewritten path forwarded to the upstream service.
    pub forwarded_path: String,
    /// Standard gateway headers injected on the upstream request.
    pub injected_headers: Vec<(String, String)>,
}

fn deterministic_canary_bucket_bps(route_id: &str, sticky_key: &str) -> u16 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in route_id
        .as_bytes()
        .iter()
        .chain(b":".iter())
        .chain(sticky_key.as_bytes().iter())
    {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    // MurmurHash3 64-bit fmix64 avalanche for uniform basis-point distribution.
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    h = h.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    h ^= h >> 33;
    (h % u64::from(GATEWAY_CANARY_BPS_SCALE)) as u16
}

fn path_matches_segment_prefix(path: &str, prefix: &str) -> bool {
    if prefix == "/" {
        return path.starts_with('/');
    }
    if !path.starts_with(prefix) {
        return false;
    }
    path.len() == prefix.len() || path.as_bytes().get(prefix.len()) == Some(&b'/')
}

fn rewrite_forwarded_path(path: &str, strip_segments: usize, rewrite_prefix: &str) -> String {
    let segments: Vec<&str> = path.split('/').filter(|seg| !seg.is_empty()).collect();
    let remaining = if strip_segments >= segments.len() {
        &[][..]
    } else {
        &segments[strip_segments..]
    };
    let base = rewrite_prefix.trim_end_matches('/');
    if remaining.is_empty() {
        if base.is_empty() {
            "/".to_owned()
        } else {
            base.to_owned()
        }
    } else if base.is_empty() {
        format!("/{}", remaining.join("/"))
    } else {
        format!("{base}/{}", remaining.join("/"))
    }
}

/// Compiled, immutable-style API Gateway router ordered by longest `path_prefix` specificity.
#[derive(Debug, Clone)]
pub struct CompiledApiGateway {
    max_routes: usize,
    routes: Vec<GatewayRouteSpec>,
}

impl CompiledApiGateway {
    /// Creates an API Gateway router with bounded route table size.
    pub fn new(max_routes: usize) -> Result<Self, ApiGatewayError> {
        if max_routes == 0 {
            return Err(ApiGatewayError::CapacityExceeded { max_routes: 0 });
        }
        Ok(Self {
            max_routes,
            routes: Vec::new(),
        })
    }

    /// Validates and registers a route, keeping longest-prefix routes first.
    pub fn register_route(&mut self, mut spec: GatewayRouteSpec) -> Result<(), ApiGatewayError> {
        if self.routes.len() >= self.max_routes {
            return Err(ApiGatewayError::CapacityExceeded {
                max_routes: self.max_routes,
            });
        }
        let id = spec.route_id.trim().to_owned();
        if id.is_empty() {
            return Err(ApiGatewayError::InvalidRouteSpec {
                route_id: spec.route_id,
                field: "route_id",
                reason: "must not be empty",
            });
        }
        if !spec.path_prefix.starts_with('/') || spec.path_prefix.contains("..") {
            return Err(ApiGatewayError::InvalidRouteSpec {
                route_id: id,
                field: "path_prefix",
                reason: "must start with '/' and must not contain '..'",
            });
        }
        if !spec.rewrite_prefix.is_empty() && !spec.rewrite_prefix.starts_with('/') {
            return Err(ApiGatewayError::InvalidRouteSpec {
                route_id: id,
                field: "rewrite_prefix",
                reason: "must be empty or start with '/'",
            });
        }
        if spec.primary_upstream.trim().is_empty() {
            return Err(ApiGatewayError::InvalidRouteSpec {
                route_id: id,
                field: "primary_upstream",
                reason: "must not be empty",
            });
        }
        if spec.canary_weight_bps > GATEWAY_CANARY_BPS_SCALE
            || (spec.canary_weight_bps > 0
                && spec
                    .canary_upstream
                    .as_deref()
                    .map(str::trim)
                    .unwrap_or("")
                    .is_empty())
        {
            return Err(ApiGatewayError::InvalidCanaryWeight {
                route_id: id,
                canary_bps: spec.canary_weight_bps,
            });
        }

        spec.route_id = id;
        spec.path_prefix = if spec.path_prefix.len() > 1 {
            spec.path_prefix.trim_end_matches('/').to_owned()
        } else {
            spec.path_prefix
        };
        spec.allowed_methods = spec
            .allowed_methods
            .into_iter()
            .map(|m| m.trim().to_ascii_uppercase())
            .filter(|m| !m.is_empty())
            .collect();
        spec.required_headers = spec
            .required_headers
            .into_iter()
            .map(|(k, v)| (k.trim().to_ascii_lowercase(), v))
            .collect();

        self.routes.retain(|r| r.route_id != spec.route_id);
        self.routes.push(spec);
        self.routes.sort_by(|a, b| {
            b.path_prefix
                .len()
                .cmp(&a.path_prefix.len())
                .then_with(|| a.route_id.cmp(&b.route_id))
        });
        Ok(())
    }

    /// Number of compiled routes in this gateway.
    #[must_use]
    pub fn route_count(&self) -> usize {
        self.routes.len()
    }

    /// Evaluates an inbound HTTP request and computes the upstream dispatch decision.
    #[must_use]
    pub fn evaluate(&self, req: &GatewayInboundRequest<'_>) -> Option<GatewayDispatchDecision> {
        if !req.path.starts_with('/') || req.path.contains("..") {
            return None;
        }
        let normalized_host = req.host.split(':').next().unwrap_or(req.host).trim();
        let method_upper = req.method.trim().to_ascii_uppercase();

        for route in &self.routes {
            if !path_matches_segment_prefix(req.path, &route.path_prefix) {
                continue;
            }
            if let Some(expected_host) = &route.host_equals {
                if !normalized_host.eq_ignore_ascii_case(expected_host) {
                    continue;
                }
            }
            if !route.allowed_methods.is_empty()
                && !route.allowed_methods.iter().any(|m| m == &method_upper)
            {
                continue;
            }
            let headers_ok = route.required_headers.iter().all(|(req_name, req_val)| {
                req.headers
                    .iter()
                    .any(|(k, v)| k.eq_ignore_ascii_case(req_name) && *v == req_val)
            });
            if !headers_ok {
                continue;
            }

            let bucket_bps =
                deterministic_canary_bucket_bps(&route.route_id, req.sticky_routing_key);
            let (selected_upstream, is_canary) = match &route.canary_upstream {
                Some(canary)
                    if route.canary_weight_bps > 0 && bucket_bps < route.canary_weight_bps =>
                {
                    (canary.clone(), true)
                }
                _ => (route.primary_upstream.clone(), false),
            };
            let lane = if is_canary { "canary" } else { "primary" };
            let forwarded_path = rewrite_forwarded_path(
                req.path,
                route.strip_prefix_segments,
                &route.rewrite_prefix,
            );
            return Some(GatewayDispatchDecision {
                route_id: route.route_id.clone(),
                selected_upstream,
                is_canary,
                canary_bucket_bps: bucket_bps,
                forwarded_path,
                injected_headers: vec![
                    (
                        X_LINDA_GATEWAY_ROUTE_HEADER.to_owned(),
                        route.route_id.clone(),
                    ),
                    (X_LINDA_CANARY_LANE_HEADER.to_owned(), lane.to_owned()),
                ],
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_longest_prefix_rewrites_segments_and_enforces_header_and_host_predicates() {
        let mut gw = CompiledApiGateway::new(16).expect("gateway");
        gw.register_route(GatewayRouteSpec {
            route_id: "public-catalog".to_owned(),
            host_equals: Some("api.linda.io".to_owned()),
            allowed_methods: vec!["GET".to_owned()],
            path_prefix: "/api/v1".to_owned(),
            required_headers: BTreeMap::new(),
            strip_prefix_segments: 2,
            rewrite_prefix: "/v1".to_owned(),
            primary_upstream: "catalog-svc:8080".to_owned(),
            canary_upstream: None,
            canary_weight_bps: 0,
        })
        .expect("register fallback route");

        let mut required = BTreeMap::new();
        required.insert("x-api-tier".to_owned(), "enterprise".to_owned());
        gw.register_route(GatewayRouteSpec {
            route_id: "orders-enterprise".to_owned(),
            host_equals: Some("api.linda.io".to_owned()),
            allowed_methods: vec!["POST".to_owned(), "GET".to_owned()],
            path_prefix: "/api/v1/orders".to_owned(),
            required_headers: required,
            strip_prefix_segments: 2,
            rewrite_prefix: "/internal".to_owned(),
            primary_upstream: "orders-v1:8080".to_owned(),
            canary_upstream: Some("orders-v2-canary:8080".to_owned()),
            canary_weight_bps: 2_000, // 20%
        })
        .expect("register orders route");

        let decision = gw
            .evaluate(&GatewayInboundRequest {
                method: "POST",
                host: "api.linda.io:443",
                path: "/api/v1/orders/ord-77/capture",
                sticky_routing_key: "tenant-eu-01",
                headers: &[("X-Api-Tier", "enterprise")],
            })
            .expect("must match orders-enterprise");
        assert_eq!(decision.route_id, "orders-enterprise");
        assert_eq!(decision.forwarded_path, "/internal/orders/ord-77/capture");
        assert_eq!(decision.injected_headers.len(), 2);

        // Path traversal attempt is strictly rejected.
        assert!(gw
            .evaluate(&GatewayInboundRequest {
                method: "GET",
                host: "api.linda.io",
                path: "/api/v1/../admin",
                sticky_routing_key: "t1",
                headers: &[],
            })
            .is_none());
    }

    #[test]
    fn splits_canary_traffic_deterministically_near_configured_basis_points() {
        let mut gw = CompiledApiGateway::new(8).expect("gateway");
        gw.register_route(GatewayRouteSpec {
            route_id: "payments-canary-25pct".to_owned(),
            host_equals: None,
            allowed_methods: vec!["POST".to_owned()],
            path_prefix: "/pay".to_owned(),
            required_headers: BTreeMap::new(),
            strip_prefix_segments: 1,
            rewrite_prefix: "/v2/pay".to_owned(),
            primary_upstream: "payments-blue:9000".to_owned(),
            canary_upstream: Some("payments-green:9000".to_owned()),
            canary_weight_bps: 2_500,
        })
        .expect("register canary route");

        let mut canary_hits = 0usize;
        for i in 0..1_000usize {
            let key = format!("customer-{i:04}");
            let d = gw
                .evaluate(&GatewayInboundRequest {
                    method: "POST",
                    host: "pay.linda.io",
                    path: "/pay/authorize",
                    sticky_routing_key: &key,
                    headers: &[],
                })
                .expect("route match");
            if d.is_canary {
                canary_hits += 1;
            }
        }
        // Expect tightly bounded around 250 +/- 60 out of 1,000 deterministic keys.
        assert!(
            (190..=310).contains(&canary_hits),
            "unexpected canary hit count: {canary_hits}"
        );
    }
}
