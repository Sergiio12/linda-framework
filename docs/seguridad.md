# Seguridad

El starter `linda-starter-security` contiene primitives reutilizables, no una plataforma completa de identidad. Deben instalarse explícitamente en el router y complementarse con almacenamiento de usuarios, sesiones y políticas de operación propias.

## JWT HS256

`TokenService::new(secret)` requiere al menos 32 bytes, firma/verifica HS256 y exige `exp`; por defecto no concede margen de reloj. `new_with_leeway(secret, duration)` configura ese margen explícitamente. `issue(subject, roles, lifetime)` emite claims `sub`, `exp` y `roles`; la duración debe tener al menos un segundo completo.

`jwt_auth` exige exactamente un header `Authorization` con forma `Bearer <token>`, valida el JWT y coloca `Claims` en request extensions. El esquema `Bearer` no distingue mayúsculas; un token ausente, inválido o headers duplicados producen `401 Unauthorized`.

```rust
let tokens = Arc::new(TokenService::new(secret)?);
let router = Router::new()
    .route("/api/private", get(private_handler))
    .route_layer(axum::middleware::from_fn_with_state(
        Arc::clone(&tokens),
        jwt_auth,
    ));
```

El middleware no crea un endpoint de login ni obtiene la identidad de un usuario: la aplicación debe decidir quién puede recibir un token, con qué roles y durante cuánto tiempo. Mantén el secreto fuera del repositorio y define rotación/almacenamiento seguro según el despliegue.

## RBAC

`Rbac::require_any([...])` concede acceso si el usuario tiene **al menos uno** de los roles requeridos. Una política vacía deniega. `jwt_rbac_auth` combina verificación JWT y autorización por roles:

```rust
let policy = JwtRbacPolicy::new(
    Arc::clone(&tokens),
    Rbac::require_any(["admin", "editor"]),
);
let router = Router::new()
    .route("/admin", get(admin_handler))
    .route_layer(axum::middleware::from_fn_with_state(policy, jwt_rbac_auth));
```

Si se usa `jwt_auth` sin política RBAC, cualquier token válido pasa esa capa; la autorización por operación es responsabilidad adicional de la aplicación.

`#[pre_authorize("admin,editor")]` en un método de un `#[rest_controller] impl` genera una comprobación OR por roles. El wrapper recibe opcionalmente `Extension<Claims>`: sin claims devuelve 401; sin rol coincidente devuelve 403. **No verifica la firma del JWT**: instala `jwt_auth` o `jwt_rbac_auth` para producir claims verificadas. El mecanismo OpenAPI `.bearer_auth()` solo documenta el contrato y tampoco instala middleware.

## Hashing de contraseñas

`PasswordService::hash` usa Argon2 con parámetros por defecto y salt aleatorio por contraseña; devuelve un hash en formato PHC. `verify` compara el texto con ese hash: contraseña incorrecta da `Ok(false)`, hash malformado o algoritmo no soportado da error. La aplicación debe imponer requisitos de contraseña, controlar intentos, proteger cambios/reset y almacenar el hash en una base de datos.

## OAuth2 Authorization Code + PKCE

`OAuth2Flow` prepara Authorization Code con PKCE S256, solicita tokens de forma asíncrona y usa 10 segundos de timeout por defecto. Acepta URLs HTTPS; HTTP solo en hosts loopback durante desarrollo. `new_public` sirve para clientes públicos sin secret.

Flujo recomendado:

1. `begin(scopes)` genera URL, `state` aleatorio y PKCE verifier.
2. Vincula state/verifier a la sesión servidor del usuario y redirige al navegador.
3. En el callback, recupera los valores de esa misma sesión y llama `exchange_code(expected_state, returned_state, code, verifier)`.
4. El método rechaza state vacío o distinto en tiempo constante antes de enviar la solicitud; al finalizar, descarta valores de sesión.

`OAuth2Tokens` devuelve access token, refresh token opcional, expiración opcional y tipo. El helper no implementa sesión HTTP, almacenamiento de refresh tokens, revocación, userinfo ni gestión de cuentas; la app debe integrarlos.

## CORS

`CorsPolicy::new()` deniega por defecto porque comienza sin origins permitidos. Acepta únicamente origins HTTP/HTTPS exactos; rechaza comodines, path, query, fragmento y userinfo. Normaliza una barra final. Métodos por defecto: GET, POST, PUT, PATCH, DELETE y OPTIONS. Headers por defecto: `Authorization` y `Content-Type`. Credenciales de navegador se desactivan por defecto.

```rust
let cors = CorsPolicy::new()
    .allow_origin("http://localhost:4200")?
    .layer();
let app = WebApplication::new()
    .get("/api/health", || async { "ok" })
    .with_openapi()
    .map_router(|router| router.layer(cors));
```

En producción añade solo el origen HTTPS del frontend. CORS no bloquea clientes no navegador ni sustituye auth. Usa `allow_credentials(true)` solo si de verdad envías cookies/credenciales de navegador; con bearer token en `Authorization` normalmente no hace falta. Consulta [Integración Angular](angular-integration.md).

## Cabeceras OWASP, API Keys en Tiempo Constante, Rate Limiting HTTP y RFC 6750/9457

Además de JWT, RBAC, Argon2id y OAuth2 PKCE, `linda-starter-security` y `linda_core::security_policy` proporcionan defensas de perímetro listas para producción:

- **`SecurityHeadersPolicy` y `with_security_headers`**: perfiles `strict_api()` e `interactive_docs()` que inyectan `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, `Cross-Origin-Opener-Policy`, `Cross-Origin-Resource-Policy`, `Permissions-Policy`, `Content-Security-Policy` y `Strict-Transport-Security`.
- **`ApiKeyRing` y `api_key_auth`**: anillo de API keys (`x-api-key` o cabecera personalizada) con comparación en **tiempo constante** (`constant_time_eq`) y soporte nativo de rotación sin caída (`Active` + `Retiring`).
- **`HttpRateLimitPolicy` y `http_rate_limit`**: limitador HTTP por ruta o IP de cliente verificada, respaldado por `KeyedRateLimiter`, que responde `429 Too Many Requests` con cabeceras `Retry-After`, `X-RateLimit-Remaining` y cuerpo **RFC 9457 `application/problem+json`**.
- **`jwt_problem_auth` y `jwt_rbac_problem_auth`**: variantes de autenticación Bearer que emiten desafíos estándar **RFC 6750 (`WWW-Authenticate: Bearer ...`)** junto con cuerpo **RFC 9457 `ProblemDetails`** en `401` y `403`.
- **Webhooks firmados `HMAC-SHA256` con protección anti-replay (`linda_core::webhook` y `linda_starter_web::verify_webhook_headers`)**:
  - Implementación cero-dependencias de **FIPS 180-4 SHA-256** y **RFC 2104 HMAC-SHA256** (`WebhookSigner` y `WebhookVerifier`) compatible con **Standard Webhooks** (`webhook-id`, `webhook-timestamp`, `webhook-signature: v1,<hex>`).
  - Verifica ventana temporal anti-replay (`tolerance_secs`, `300s` por defecto) y soporta rotación sin caída con secreto activo + secreto en retirada (`WebhookKeyMatch::{Active, Retiring}`) evaluados en tiempo constante, además de `WebhookAutoConfiguration` (`SecretPresentCondition` redacta `[REDACTED]` en `/actuator/conditions`).
- **Codec JWT compacto RFC 7519 `HS256` sin dependencias externas e idempotencia HTTP (`linda_core::jwt_compact` y `linda_starter_web::middleware_ext`)**:
  - `Hs256JwtCodec` y `CompactJwtClaims`: emiten y verifican tokens Bearer `HS256` con clave mínima de 32 bytes (RFC 7518 §3.2), rotación por cabecera `kid`, bloqueo explícito de ataques `alg: "none"` y conversión directa a `ExecutionContext` (`authenticate_bearer_jwt`).
  - `extract_idempotency_key`: valida cabeceras `Idempotency-Key` (`1..=128` ASCII imprimible) calculando la huella SHA-256 del cuerpo HTTP para deduplicación segura de mutaciones.
- **Auditoría inmutable con cadena criptográfica SHA-256 (`linda_core::audit_chain` y `linda_starter_data::audit_sql`)**:
  - `compute_audit_entry_hash` codifica cada campo con prefijo de longitud para impedir colisiones de delimitadores y encadena `prev_hash_hex -> entry_hash_hex`; `verify_audit_chain` comprueba en tiempo constante integridad y continuidad monotónica desde `GENESIS_AUDIT_HASH`.
- **Enmascaramiento PII (GDPR / PCI-DSS) e índices ciegos deterministas HMAC-SHA256 (`linda_core::pii_redaction`)**:
  - `BlindIndexHasher`: calcula tokens `bidx_<kid>_<32hex>` separados por dominio de columna con rotación de claves (`candidate_blind_indexes`) para indexar columnas cifradas (`email`, `nif`, `iban`, `phone`) en los 6 motores SQL sin almacenar texto plano buscable.
  - `mask_email`, `mask_payment_card`, `mask_iban`, `mask_phone` y `redact_sensitive_json_fields`: enmascaran datos sensibles preservando la estructura JSON válida.
- **Protección anti-CSWSH en WebSockets RFC 6455 (`linda_core::websocket_frame::validate_websocket_origin` y `linda_starter_web::verify_websocket_upgrade_headers`)**:
  - Verifica cabeceras `Upgrade: websocket`, `Sec-WebSocket-Version: 13`, lista blanca estricta de cabeceras `Origin` (evitando *Cross-Site WebSocket Hijacking*) y enmascaramiento obligatorio de tramas de cliente (`WsFrame::decode_client_frame`).
- **Autenticación *Step-Up* MFA RFC 6238 TOTP y Control de Acceso Basado en Atributos ABAC (`linda_core::{totp_mfa, abac_policy}`, `linda_starter_web::{verify_totp_header, enforce_abac_policy}` y `linda_starter_data::mfa_sql`)**:
  - `TotpAuthenticator` valida códigos de 6 u 8 dígitos en tiempo constante (`x-linda-totp`), genera URIs `otpauth://totp/...` (RFC 4648 Base32) e impide reutilización del mismo código dentro de la ventana de 30 s tanto en memoria (`InMemoryMfaReplayGuard`) como en clúster SQL (`MfaEnrollmentSqlCatalog::claim_totp_step_sql`).
  - `AbacPolicyEngine` evalúa reglas con algoritmo **Deny-Overrides** (`SubjectHasRole`, `TenantMatchesResource`, `ResourceOwnerMatchesSubject`, `MinimumSensitivity`, `MfaMissing`, `ClientInIpv4Cidr`, `WithinUtcHours`), convirtiendo cualquier denegación en respuestas RFC 9457 `403 Forbidden`.
- **OAuth 2.1 PKCE RFC 7636 (`S256`), Tokens Vinculados al Emisor RFC 9449 `DPoP` y Gobernanza de Scopes RFC 6749 (`linda_core::{oauth_pkce, token_dpop}` y `linda_starter_web::{enforce_oauth_scopes, verify_dpop_proof_claims}`)**:
  - `PkceCodeVerifier` oculta secretos en trazas `Debug`, calcula `BASE64URL(SHA256(verifier))` y bloquea explícitamente `code_challenge_method=plain`.
  - `DpopVerifier` y `verify_dpop_proof_claims` verifican pruebas de posesión **RFC 9449 (`DPoP`)** normalizando `htu` sin `?query`/`#fragment` (§4.2), validando en tiempo constante `ath` (`BASE64URL(SHA-256(access_token))`) y la huella `cnf.jkt` RFC 7638, y bloqueando reutilizaciones de `jti` dentro de la ventana `iat` (`409 Conflict` RFC 9457).
  - `InMemoryOAuthPendingStore` consume tokens `state` una única vez en tiempo constante comprobando expiración, `client_id` y coincidencia exacta de `redirect_uri`, mientras `OAuthScopeSet` y `enforce_oauth_scopes` aplican control estricto de alcances OAuth2.
- **Firmas Criptográficas de Mensajes HTTP RFC 9421 + `Content-Digest` RFC 9530 y Gobernanza GDPR Art. 6/7/17 (`linda_core::{http_signature, gdpr_privacy}` y `linda_starter_web::{verify_rfc9421_request_signature, enforce_privacy_purpose}`)**:
  - `HttpMessageSigner` construye la base canónica RFC 9421 sobre `@method`, `@path`, `content-digest` y cabeceras cubiertas adicionales, verificando `HMAC-SHA256` en tiempo constante con soporte de rotación de claves por `keyid` y tolerancia máxima de desfase de reloj.
  - `InMemoryPrivacyRegistry` exige base legal vigente por `(tenant_id, subject_id, purpose)` y bloquea automáticamente sujetos con solicitud de borrado Art. 17 activa (`403 Forbidden` RFC 9457).
- **Identidad Mutua TLS SPIFFE SVID (`spiffe://`) y Tokens Vinculados a Certificado RFC 8705 (`linda_core::mtls_spiffe` y `linda_starter_web::verify_mtls_spiffe_headers`)**:
  - `SpiffeId` bloquea *path traversal* (`..`), dominios con mayúsculas o inyección de *query/fragment*, mientras `MtlsTrustVerifier` comprueba el dominio de confianza, prefijos de *workloads* autorizados y la huella SHA-256 Base64URL (`x5t#S256`) en tiempo constante.
- **Aprovisionamiento Empresarial de Identidades SCIM 2.0 RFC 7643 / RFC 7644 (`linda_core::scim_provisioning` y `linda_starter_web::scim_json_response`)**:
  - `ScimUserResource`, `ScimFilterExpr` e `InMemoryScimDirectory`: modelan recursos `urn:ietf:params:scim:schemas:core:2.0:User`, concurrencia optimista mediante etiquetas débiles `ETag: W/"v<versión>"` (`If-Match`), parser determinista de filtros SCIM (`eq`, `co`, `sw`, `pr` combinados con `and`) y respuestas `Content-Type: application/scim+json` para sincronización corporativa con Microsoft Entra ID, Okta y Keycloak.
- **Autenticación Passwordless W3C WebAuthn Level 3 / FIDO2 Passkeys y Guardias RFC 6902 JSON Patch (`linda_core::{webauthn_passkey, rfc6902_json_patch}` y `linda_starter_web::{verify_webauthn_assertion_request, validate_rfc6902_patch_request}`)**:
  - `WebAuthnRpPolicy` e `InMemoryPasskeyRegistry` exigen orígenes `https://` (o `http://localhost` en desarrollo), comprueban `SHA-256(rpId)` y el desafío Base64URL de un solo uso en tiempo constante, validan los *flags* FIDO2 (`UP`, `UV`, `BE`, `BS`, `AT`) y bloquean autenticadores clonados ante contadores `signCount` no monotónicos; `JsonPatchDocument` aplica parches `Test`/`Add`/`Remove`/`Replace`/`Move`/`Copy` de forma atómica protegiendo punteros inmutables (`/id`, `/tenant_id`, `/version`, `/created_at`).
- **Protección contra Sobrecarga Adaptativa (AIMD / Gradient2 Load Shedding), Presupuesto de Fecha Límite Distribuido (`x-linda-deadline-ms`), Raíz Anti-Entropía Merkle RFC 6962 (`x-linda-merkle-root`) y Consistencia Causal HLC (`linda_core::{adaptive_concurrency, consistent_sharding, deadline_budget, hlc_snowflake, merkle_antientropy}` y `linda_starter_web::{enforce_adaptive_load_shedding, enforce_request_deadline_budget, propagate_hlc_header, verify_replica_merkle_root_header}`)**:
  - `AdaptiveConcurrencyLimiter` ajusta dinámicamente la concurrencia máxima según la Ley de Little ($L = \lambda W$) y descarta primero tráfico `BackgroundBatch` y `Normal` (`x-linda-priority`) reservando margen garantizado para peticiones `Critical`; `DeadlineBudgetPolicy` y `enforce_request_deadline_budget` abortan de inmediato trabajos condenados con presupuestos agotados (`429`/`504` RFC 9457) y propagan el presupuesto restante descontado; `ReplicaMerkleEngine` y `verify_replica_merkle_root_header` detectan divergencia de estado entre réplicas en $O(1)$ con hashes SHA-256 separados por dominio RFC 6962 (`0x00` hojas / `0x01` nodos internos); y `HybridLogicalClock` valida la cabecera `x-linda-hlc` bloqueando relojes remotos desviados más allá de `max_drift_ms`, mientras que `ConsistentHashRing` distribuye llaves multi-inquilino con límite de carga $(1 + \epsilon)$ y anti-afinidad multi-AZ.
- **Autorización Fina Basada en Relaciones estilo Google Zanzibar ReBAC y Consistencia Causal Zookie (`linda_core::cedar_rebac`, `linda_starter_web::enforce_zanzibar_rebac_permission` y `linda_starter_data::rebac_zanzibar_sql`)**:
  - `ZanzibarRebacEngine` modela tuplas `namespace:object#relation@subject` con reescrituras `ComputedUserset` y `TupleToUserset`, recorrido acotado inmune a ciclos y barrera monotónica `x-linda-zookie` (`zookie:<u64>`) que impide el problema *New-Enemy* rechazando lecturas sobre réplicas atrasadas (`409 Conflict` RFC 9457).
- **Cifrado Autenticado por Sobres RFC 8439 `ChaCha20-Poly1305` AEAD y Rotación `KEK` sin Tiempo de Inactividad (`linda_core::aead_envelope_kms`, `linda_starter_web::seal_tenant_payload_envelope` y `linda_starter_data::kms_envelope_sql`)**:
  - `ChaCha20Poly1305Cipher` implementa la primitiva AEAD de IETF RFC 8439 (`key` de 256 bits, `nonce` de 96 bits y etiqueta `Poly1305` de 128 bits verificada en tiempo constante), mientras `EnvelopeKmsVault` sella cada recurso con una clave efímera `DEK` vinculada criptográficamente al contexto `AAD` del inquilino (`X-Tenant-Id`) y permite re-envolver `DEK`s en $O(1)$ al rotar la `KEK` maestra (`x-linda-kek-version`).
- **Custodia de Umbral $(t, n)$ Shamir Secret Sharing en $\text{GF}(2^8)$ y Revocación de Tokens $O(1)$ con `CuckooFilter` (`linda_core::{shamir_secret_sharing, cuckoo_filter}`, `linda_starter_web::enforce_cuckoo_token_not_revoked` y `linda_starter_data::threshold_quorum_sql`)**:
  - `ShamirThresholdVault` divide claves maestras `KEK` o semillas HSM en $n$ participaciones custodiadas mediante polinomios en $\text{GF}(2^8)$ (`0x11B`) con interpolación de Lagrange evaluada en $x = 0$ y compromisos verificables `SHA-256` en tiempo constante (cero información filtrada con $< t$ custodios), mientras `CuckooFilter` (CoNEXT 2014, cubetas 4-way de 16 bits con huella alternativa $i_2 = i_1 \oplus \text{hash}(\text{fp})$) permite revocar y expiradores dinámicos de identificadores JWT `jti` (`x-linda-revocation-jti`) en dos lecturas de línea de caché.
- **Identidad Automática de Carga de Trabajo Zero-Trust CNCF SPIFFE / SPIRE (`X.509-SVID` / `JWT-SVID`) y Consenso Sin Líder `EPaxos` (`cargo linda generate zero-trust-id`, `linda_core::epaxos_leaderless` y `linda_starter_data::epaxos_journal_sql`)**:
  - `generate zero-trust-id` aprovisiona manifiestos `ClusterSPIFFEID`, el driver CSI `csi.spiffe.io` y el instalador nativo de **Windows 10** sobre Named Pipe `\\.\pipe\spire-agent\public\api` para rotación continua de identidades criptográficas `spiffe://<trust-domain>/...` sin secretos estáticos, complementando la replicación igualitaria 1-RTT de `EpaxosReplicaEngine` (`x-linda-epaxos-slot`).

## Límites y checklist

El starter no incluye usuarios, login/registro, recuperación de cuentas, sesiones, refresh-token rotation, cierre/revocación de JWT ni un store externo de secretos. Tampoco impone autorización global ni protege automáticamente todos los endpoints. Antes de producción:

- verifica los permisos en cada handler/servicio del lado servidor;
- no confíes en guards Angular como frontera de seguridad;
- limita y protege health/metrics en redes públicas;
- almacena secretos fuera del código y define rotación;
- valida inputs, errores, políticas de contraseñas y rate limiting;
- define estrategia ante robo/expiración/revocación de token y protección CSRF si usas cookies.
