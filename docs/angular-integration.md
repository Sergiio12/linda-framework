# Using Linda with Angular

Linda is an HTTP API backend, not an Angular renderer or Angular project generator. Angular and Linda run as separate applications and communicate through JSON over HTTP. Angular owns the browser UI; Linda owns API validation, authorization, business logic, persistence, and operational endpoints.

## Local development

Create the Angular application with the Angular CLI and keep the Linda API running on port `8080`. Add a development proxy such as `proxy.conf.json` to the Angular project:

```json
{
  "/api": {
    "target": "http://127.0.0.1:8080",
    "secure": false
  }
}
```

Run Angular with the proxy enabled:

```sh
ng serve --proxy-config proxy.conf.json
```

Angular code can use a relative API path, so the browser sends the request to the Angular development server and the proxy forwards it to Linda:

```ts
this.http.get<Pet[]>('/api/v1/pets');
```

This local proxy avoids cross-origin requests during development. Linda's `cargo linda run` watches and restarts the Rust backend; Angular's `ng serve` separately rebuilds the frontend.

## CORS for direct cross-origin requests

If the browser calls Linda directly from a different origin, enable Linda's `web` and `security` features and allow the exact Angular origin. `CorsPolicy` denies origins by default, rejects wildcard origins, and allows `Authorization` and `Content-Type` headers by default.

```rust
use linda::security::CorsPolicy;
use linda::web::WebApplication;

fn application() -> Result<WebApplication, linda::security::SecurityError> {
    let cors = CorsPolicy::new()
        .allow_origin("http://localhost:4200")?
        .layer();

    Ok(WebApplication::new()
        .get("/api/v1/health", || async { "up" })
        .with_openapi()
        // Apply the layer after registering routes so it also covers OpenAPI.
        .map_router(|router| router.layer(cors)))
}
```

Use the deployed frontend's exact HTTPS origin in production, for example `https://app.example.com`. CORS is a browser policy, not authentication or authorization. For deployments where Angular and Linda share an origin through a reverse proxy, CORS is normally unnecessary.

## Authentication

Protect API routes on the server with Linda's JWT middleware and, where appropriate, `jwt_rbac_auth`. An Angular route guard is useful for user experience but is not a security boundary: Linda must authorize every protected operation. Linda's JWT middleware expects a bearer token in the `Authorization` header; Angular can attach it with an HTTP interceptor. Avoid exposing long-lived credentials to browser JavaScript, and choose token storage and refresh/session design as part of the application's threat model. The current security starter provides JWT verification, role checks, password hashing, and an OAuth2 PKCE helper, but it does not supply a complete user-account, session, or refresh-token service.

## API contracts and deployment

`WebApplication::with_openapi()` serves `/openapi.json`. Route descriptions and `OpenApiOperation` can document request and response schemas explicitly. Mark protected operations with `.bearer_auth()` to emit an OpenAPI HTTP Bearer JWT scheme and an operation-level security requirement; this documents the contract but does not install middleware. Linda does not infer all handler schemas or generate an Angular client automatically; keep the OpenAPI document accurate before using an external TypeScript client generator, then configure the generated client or an Angular interceptor to supply the bearer token.

For production, build Angular separately and serve its static output from a CDN or web server. A reverse proxy can serve the frontend and forward `/api/*` to Linda, keeping browser requests same-origin. Alternatively, deploy them on separate origins and configure Linda's exact CORS allow-list. The generated Linda project and its restart-on-change runner manage the Rust backend only.

## Current backend scope

The existing SQLx repositories target SQLite. They are useful for prototypes and applications whose persistence needs fit SQLite, but this integration guide does not add PostgreSQL or MySQL support. Evaluate database concurrency, deployment, migrations, backups, authentication/session requirements, and API compatibility against the needs of the application before treating Linda `0.1.x` as a stable production platform.
