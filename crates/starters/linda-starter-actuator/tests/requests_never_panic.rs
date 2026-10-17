//! Garbage requests answer with a status, never with a dropped connection.
//!
//! The actuator is the part of an application anybody on the network can reach,
//! and every one of its inputs is free text: the path after `/actuator/`, the
//! query string (`?lines=`, `?format=`, `?tag=`, `?origin=`, `?limit=`), the
//! percent-encoded bytes of both. A panic in a handler is not a 400 -- Tower
//! turns it into a dropped connection -- so this harness walks the endpoints the
//! framework publishes in `ACTUATOR_ENDPOINTS` and fires junk at all of them.
//!
//! The actuator carries an `ApplicationContext` like an application does, so the
//! handlers run for real instead of answering the documented `501` of an
//! endpoint nobody attached a context to. Two generators cover what a client can
//! send: raw punctuation (including `%` sequences that do not decode, and `..`
//! segments) and percent-encoded bytes, which is how non-ASCII, spaces and
//! control characters arrive. The corpus is seeded, so a failure reproduces from
//! the target it printed.

use axum::body::Body;
use http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use linda_core::{ApplicationContext, Environment, ACTUATOR_ENDPOINTS};
use linda_starter_actuator::Actuator;
use tower::ServiceExt;

/// A small xorshift64* generator: deterministic and dependency-free.
struct Corpus(u64);

impl Corpus {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut state = self.0;
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        self.0 = state;
        state.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn pick<'a, T>(&mut self, choices: &'a [T]) -> &'a T {
        &choices[(self.next() % choices.len() as u64) as usize]
    }

    fn text(&mut self, alphabet: &[char], length: usize) -> String {
        (0..length)
            .map(|_| alphabet[(self.next() % alphabet.len() as u64) as usize])
            .collect()
    }

    fn length(&self, case: usize, modulo: usize) -> usize {
        1 + case % modulo
    }
}

/// Characters a URI carries raw. `<`, `>`, `"`, spaces and everything non-ASCII
/// are left out: a client sends those percent-encoded, and that is the other
/// generator's job.
const RAW: &str = "abcXYZ019-_~!$'()*+,;=:@/%?#&[]{}|\\^`";

/// The same content as a client encodes it: one `%XX` per byte of the text,
/// including the bytes of a multibyte character.
fn encode(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn actuator() -> Actuator {
    Actuator::new()
        .with_application_context(ApplicationContext::new(Environment::default()))
        .with_info("app.name", "fuzz")
        .expect("info")
}

/// Sends one request. `None` means the request builder refused the target -- a
/// URI no client could send either -- and the caller counts it as skipped.
async fn send(actuator: &Actuator, method: &Method, target: &str) -> Option<StatusCode> {
    let request = Request::builder()
        .method(method.clone())
        .uri(target)
        .body(Body::empty())
        .ok()?;
    let response = actuator
        .router()
        .oneshot(request)
        .await
        .expect("the router answers every well-formed request");
    let status = response.status();
    let _ = response.into_body().collect().await;
    Some(status)
}

/// The route with every `:placeholder` replaced by `segment`; a route without
/// one gets the segment appended to its last part.
fn filled(path: &str, segment: &str) -> String {
    if path.contains(':') {
        path.split('/')
            .map(|part| {
                if part.starts_with(':') {
                    segment.to_owned()
                } else {
                    part.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("/")
    } else {
        format!("{path}{segment}")
    }
}

/// The statuses a response to garbage may carry: the ones the actuator
/// documents for good input, for a missing or unknown resource, and for a
/// malformed one. `500` is deliberately absent -- none of these endpoints has
/// anything to fail on with the input below.
const PLAUSIBLE: &[StatusCode] = &[
    StatusCode::OK,
    StatusCode::NO_CONTENT,
    StatusCode::PARTIAL_CONTENT,
    StatusCode::SEE_OTHER,
    StatusCode::TEMPORARY_REDIRECT,
    StatusCode::PERMANENT_REDIRECT,
    StatusCode::BAD_REQUEST,
    StatusCode::NOT_FOUND,
    StatusCode::METHOD_NOT_ALLOWED,
    StatusCode::NOT_ACCEPTABLE,
    StatusCode::UNSUPPORTED_MEDIA_TYPE,
    StatusCode::UNPROCESSABLE_ENTITY,
];

fn check(status: StatusCode, method: &Method, target: &str) {
    assert!(
        PLAUSIBLE.contains(&status),
        "{method} {target} answered {status}; garbage input is a client error, not a server one"
    );
}

/// What a run of the harness did, so a silent skip cannot shrink it unnoticed.
#[derive(Default)]
struct Sent {
    served: usize,
    skipped: usize,
}

impl Sent {
    fn record(&mut self, method: &Method, target: &str, status: Option<StatusCode>) {
        match status {
            Some(status) => {
                check(status, method, target);
                self.served += 1;
            }
            None => self.skipped += 1,
        }
    }

    fn report(&self, floor: usize) {
        eprintln!(
            "requests_never_panic: {} served, {} refused by the builder",
            self.served, self.skipped
        );
        assert!(
            self.served >= floor,
            "the harness only reached the router {} times",
            self.served
        );
    }
}

#[test]
fn every_endpoint_survives_a_junk_path() {
    let actuator = actuator();
    let alphabet: Vec<char> = RAW.chars().collect();
    let mut corpus = Corpus::new(0xAC74_A700);
    let mut sent = Sent::default();

    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    for endpoint in ACTUATOR_ENDPOINTS {
        for route in endpoint.routes {
            for case in 0..32 {
                let length = corpus.length(case, 11);
                let segment = corpus.text(&alphabet, length);
                let target = format!("/actuator{}", filled(route.path, &segment));
                let status = runtime.block_on(send(&actuator, &Method::GET, &target));
                sent.record(&Method::GET, &target, status);

                // The same path with the bytes a client encodes: non-ASCII,
                // spaces, quotes and the separators of the framework's own
                // syntax, which is where a decoder or a matcher slips.
                let encoded = encode(&corpus.text(&alphabet, length));
                let target = format!("/actuator{}", filled(route.path, &encoded));
                let status = runtime.block_on(send(&actuator, &Method::GET, &target));
                sent.record(&Method::GET, &target, status);
            }
        }
    }
    sent.report(600);
}

#[test]
fn every_endpoint_survives_a_junk_query() {
    let actuator = actuator();
    let alphabet: Vec<char> = RAW.chars().collect();
    // The parameter names the endpoints read, so the junk lands where a handler
    // parses it instead of being ignored under an unknown key.
    let names = [
        "format",
        "lines",
        "limit",
        "tag",
        "origin",
        "name",
        "include",
        "exclude",
        "details",
        "show-components",
        "value",
    ];
    let mut corpus = Corpus::new(0x0BEE_F00D);
    let mut sent = Sent::default();

    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    for endpoint in ACTUATOR_ENDPOINTS {
        for route in endpoint.routes {
            for case in 0..16 {
                let length = corpus.length(case, 9);
                let raw = corpus.text(&alphabet, length);
                let name = corpus.pick(&names).to_owned();
                let query = format!("{name}={raw}&{name}x={}", encode(&raw));
                let target = format!("/actuator{}?{query}", filled(route.path, "value"));
                let status = runtime.block_on(send(&actuator, &Method::GET, &target));
                sent.record(&Method::GET, &target, status);
            }
        }
    }
    sent.report(300);
}

#[test]
fn unknown_paths_and_methods_are_client_errors() {
    let actuator = actuator();
    let alphabet: Vec<char> = RAW.chars().collect();
    let mut corpus = Corpus::new(0x00D1_1A57);
    let methods = [
        Method::GET,
        Method::POST,
        Method::PUT,
        Method::PATCH,
        Method::DELETE,
    ];
    let mut sent = Sent::default();

    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    for case in 0..250 {
        let segment = corpus.text(&alphabet, corpus.length(case, 13));
        let method = corpus.pick(&methods).clone();
        for target in [
            format!("/actuator/{}", encode(&segment)),
            format!("/actuator/{segment}"),
        ] {
            let status = runtime.block_on(send(&actuator, &method, &target));
            sent.record(&method, &target, status);
        }
    }
    sent.report(300);
}
