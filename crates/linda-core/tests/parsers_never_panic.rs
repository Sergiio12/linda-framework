//! The parsers that read user input answer with a value or an error, never with
//! a panic.
//!
//! Every string that reaches `linda-core` comes from somewhere a user controls:
//! a cron expression in `application.toml`, a duration in an environment
//! variable, the URL the QR endpoint encodes, a base path, a header name. A
//! panic there is a dropped connection or a 500 instead of a 400, and the shapes
//! that trigger one -- a byte index landing inside a UTF-8 character, an
//! arithmetic overflow, a slice past the end -- are exactly the ones a handful of
//! hand-written cases miss.
//!
//! The corpus is deterministic (a seeded generator, no dependency), so a failure
//! reproduces from the message alone: the input that panicked is printed with the
//! parser that choked on it.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Duration;

use linda_core::{
    dotenv, duration_iso8601, format_duration, is_sensitive_header, masked_header_value,
    normalize_base_path, parse_boolean, parse_duration, qr, CronExpression, CronZone,
};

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

    /// A string of `length` characters from an alphabet that mixes the syntax
    /// each parser expects with the bytes that break naive slicing.
    fn string(&mut self, alphabet: &[char], length: usize) -> String {
        (0..length)
            .map(|_| alphabet[(self.next() % alphabet.len() as u64) as usize])
            .collect()
    }
}

/// Everything a cron field, a duration, a URL or a header name can be made of:
/// syntax, quotes, separators, whitespace, control characters and characters
/// whose UTF-8 encoding is longer than one byte.
const ALPHABET: &str =
    "abcXYZ019*/,-+#?% \t\n\r\"'\\:;=[](){}<>@|~^&$!áéíóúñç中日本語😀🎉\u{0}\u{7f}\u{feff}\u{200d}";

fn alphabet() -> Vec<char> {
    ALPHABET.chars().collect()
}

/// Runs `parse` over the corpus and reports the first input that panics.
fn survives(name: &str, lengths: &[usize], cases: usize, seed: u64, mut parse: impl FnMut(&str)) {
    let alphabet = alphabet();
    let mut corpus = Corpus::new(seed);
    let mut generated = 0usize;
    for index in 0..cases {
        let length = lengths[index % lengths.len()];
        let input = corpus.string(&alphabet, length);
        generated += 1;
        let outcome = catch_unwind(AssertUnwindSafe(|| parse(&input)));
        assert!(
            outcome.is_ok(),
            "{name} panicked on {input:?} (length {length}, seed {seed})"
        );
    }
    assert!(generated > 0, "{name} ran no cases");
}

/// The common sizes: empty, one character, the boundaries around a byte,
/// something that fits and something much too long.
const LENGTHS: &[usize] = &[0, 1, 2, 3, 7, 8, 9, 31, 32, 33, 127, 512, 2048];

#[test]
fn cron_expressions_never_panic() {
    survives(
        "CronExpression::parse",
        LENGTHS,
        4000,
        0x51ED_2701,
        |input| {
            let _ = CronExpression::parse(input);
            // The zone parser takes user text too, and is a separate grammar.
            let _ = CronZone::parse(input);
        },
    );
}

#[test]
fn cron_expressions_with_field_shapes_never_panic() {
    // The random alphabet rarely spells five fields, so the generator is helped:
    // a valid-looking expression with one field replaced by the random text.
    let alphabet = alphabet();
    let mut corpus = Corpus::new(0x0C0F_FEE1);
    for index in 0..4000 {
        let noise = corpus.string(&alphabet, 1 + index % 24);
        let expression = match index % 6 {
            0 => format!("{noise} * * * *"),
            1 => format!("0 {noise} * * *"),
            2 => format!("*/{noise} * * * *"),
            3 => format!("0 0 1-{noise} * *"),
            4 => format!("@every {noise}"),
            _ => format!("{noise} {noise} {noise} {noise} {noise}"),
        };
        let outcome = catch_unwind(AssertUnwindSafe(|| CronExpression::parse(&expression)));
        assert!(
            outcome.is_ok(),
            "CronExpression::parse panicked on {expression:?}"
        );
    }
}

#[test]
fn cron_matching_never_panics_on_extreme_timestamps() {
    // Timestamps arrive from the clock, from tests and from `/actuator/jobs`;
    // the extreme values are where an overflow would hide.
    let expression =
        CronExpression::parse("*/7 3-9 * * MON-FRI").expect("parse a weekday schedule");
    let extremes = [
        i64::MIN,
        i64::MIN + 1,
        -2_208_988_800_000,
        -1,
        0,
        1,
        i64::MAX - 1,
        i64::MAX,
    ];
    for moment in extremes {
        let outcome = catch_unwind(AssertUnwindSafe(|| expression.matches_millis(moment)));
        assert!(outcome.is_ok(), "matches_millis panicked on {moment}");
        let _ = expression.matches_millis(moment.wrapping_add(86_400_000));
    }
}

#[test]
fn durations_never_panic() {
    survives("parse_duration", LENGTHS, 4000, 0xD0A7_1000, |input| {
        let _ = parse_duration(input);
        let _ = format_duration(Duration::from_secs(input.len() as u64));
    });
}

#[test]
fn booleans_never_panic() {
    survives("parse_boolean", LENGTHS, 2000, 0xB001, |input| {
        let _ = parse_boolean("feature.flag", input);
    });
}

#[test]
fn base_paths_never_panic() {
    survives("normalize_base_path", LENGTHS, 4000, 0xBA5E, |input| {
        let _ = normalize_base_path(input);
    });
}

#[test]
fn qr_encoding_never_panics() {
    survives("qr::encode", LENGTHS, 1500, 0x0F12_3456, |input| {
        if let Ok(code) = qr::encode(input) {
            // Rendering walks the same modules the encoder wrote; a wrong
            // version or mask shows up here rather than in the endpoint.
            let svg = code.to_svg(4, false);
            assert!(
                svg.starts_with("<svg"),
                "the SVG document has to start with its root"
            );
            let _ = code.to_svg_with_title(1, true, input);
            let png = code.to_png(2, false);
            assert!(
                png.starts_with(b"\x89PNG\r\n\x1a\n"),
                "the PNG has to carry its signature"
            );
        }
        let options = qr::QrOptions {
            version: Some(1 + (input.len() % 40) as u8),
            ..Default::default()
        };
        let _ = qr::encode_with_options(input, options);
    });
}

#[test]
fn dotenv_files_never_panic() {
    // The parser walks quotes and backslash escapes, so the corpus is fed whole
    // files: newlines, `key=`, quotes and escapes matter together.
    let alphabet = alphabet();
    let mut corpus = Corpus::new(0x00D0_7E11);
    for index in 0..3000 {
        let length = LENGTHS[index % LENGTHS.len()];
        let mut content = corpus.string(&alphabet, length);
        if index.is_multiple_of(3) {
            content = format!("# comentario\nKEY={content}\nOTRA=valor\n");
        }
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            let _ = dotenv::parse(&content);
        }));
        assert!(outcome.is_ok(), "dotenv::parse panicked on {content:?}");
        // `quote` is the other direction: it has to produce a readable value
        // whatever came in, including the control characters above.
        let quoted = dotenv::quote(&content);
        let written = format!("KEY={quoted}\n");
        assert!(
            dotenv::parse(&written).is_ok(),
            "quote produced a line its own parser rejects: {written:?}"
        );
    }
}

#[test]
fn header_helpers_never_panic() {
    survives("is_sensitive_header", LENGTHS, 2000, 0x4EAD_5000, |input| {
        let _ = is_sensitive_header(input);
        let masked = masked_header_value(input, input);
        assert!(
            !masked.contains('\n') || input.contains('\n'),
            "masking invented a line break"
        );
    });
    let mut corpus = Corpus::new(0x1E55_EED0);
    for _ in 0..2000 {
        let micros = corpus.next();
        let text = duration_iso8601(micros);
        assert!(text.starts_with('P'), "{micros} formatted as {text}");
        let _ = duration_iso8601(micros / 1_000);
    }
}
