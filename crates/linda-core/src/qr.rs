//! QR codes for development URLs, without external crates.
//!
//! `cargo linda run --qr` and `cargo linda ui --qr` print a scannable code so the
//! application can be opened on a phone: the terminal is the one place where the
//! address is already on screen, and typing an IP on a phone keyboard is the
//! tedious part of testing from another device. The same symbol is what
//! `/actuator/qr` serves as an SVG document, so a dashboard can show the panel
//! the terminal already printed.
//!
//! This is a self-contained QR Code (model 2) encoder: byte mode, versions 1–10,
//! all four error-correction levels, the eight masks with penalty scoring, a
//! half-block renderer for terminals, and an SVG renderer for the web. It exists
//! because Linda ships without third-party dependencies, and it is verified
//! module by module against an independent encoder (see the tests at the bottom
//! of this file).
//!
//! ```no_run
//! use linda_core::qr::{QrCode, QrOptions};
//!
//! let code = QrCode::encode("http://192.168.1.20:8080", QrOptions::default())?;
//! println!("{}", code.render(false));
//! let svg = code.to_svg(8, false);
//! # Ok::<(), linda_core::qr::QrError>(())
//! ```
//!

use std::net::{Ipv4Addr, UdpSocket};

/// Error-correction level, matching the four levels of the QR specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCorrection {
    /// Recovers about 7% of the data.
    Low,
    /// Recovers about 15% of the data; the default for URLs.
    Medium,
    /// Recovers about 25% of the data.
    Quartile,
    /// Recovers about 30% of the data.
    High,
}

impl ErrorCorrection {
    /// Name used by the `--ec` flag and in diagnostics.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "L",
            Self::Medium => "M",
            Self::Quartile => "Q",
            Self::High => "H",
        }
    }

    /// Parses the short spelling, case-insensitively.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_uppercase().as_str() {
            "L" | "LOW" => Some(Self::Low),
            "M" | "MEDIUM" => Some(Self::Medium),
            "Q" | "QUARTILE" => Some(Self::Quartile),
            "H" | "HIGH" => Some(Self::High),
            _ => None,
        }
    }

    /// [`ErrorCorrection::parse`] with the message the commands report.
    pub fn parse_level(text: &str) -> Result<Self, String> {
        Self::parse(text)
            .ok_or_else(|| format!("unknown error-correction level `{text}`; use L, M, Q, or H"))
    }

    /// Index into the version tables: `L`, `M`, `Q`, `H`.
    fn index(self) -> usize {
        match self {
            Self::Low => 0,
            Self::Medium => 1,
            Self::Quartile => 2,
            Self::High => 3,
        }
    }

    /// Two-bit level indicator stored in the format information.
    fn format_bits(self) -> u32 {
        match self {
            Self::Low => 0b01,
            Self::Medium => 0b00,
            Self::Quartile => 0b11,
            Self::High => 0b10,
        }
    }
}

/// Failures reported by [`encode_with_options`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QrError {
    /// The text does not fit in the largest supported version.
    DataTooLong { bytes: usize, capacity: usize },
    /// The requested version is outside the supported range.
    UnsupportedVersion { version: u8 },
    /// The requested mask is not one of the eight defined patterns.
    UnsupportedMask { mask: u8 },
    /// A version was given that cannot hold the text.
    VersionTooSmall { version: u8, needs: u8 },
}

impl std::fmt::Display for QrError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DataTooLong { bytes, capacity } => write!(
                formatter,
                "the text needs {bytes} bytes but the largest supported QR code holds {capacity}"
            ),
            Self::UnsupportedVersion { version } => write!(
                formatter,
                "QR version {version} is not supported; use {MIN_VERSION} to {MAX_VERSION}"
            ),
            Self::UnsupportedMask { mask } => {
                write!(formatter, "mask {mask} does not exist; use 0 to 7")
            }
            Self::VersionTooSmall { version, needs } => write!(
                formatter,
                "QR version {version} is too small for the text; it needs at least version {needs}"
            ),
        }
    }
}

impl std::error::Error for QrError {}

/// Smallest supported version.
pub const MIN_VERSION: u8 = 1;
/// Largest supported version.
pub const MAX_VERSION: u8 = 10;
/// Blank modules drawn around the code, required by scanners.
///
/// ISO/IEC 18004 asks for four modules of quiet zone on every side of the
/// symbol, and the margin is what a detector uses to find it: with two, a
/// version-10 code at four modules failed OpenCV's detector here while zxing
/// still read it, which is the kind of difference a phone camera turns into an
/// extra attempt. Every rendering below -- terminal, SVG, PNG -- takes the
/// margin from this constant.
pub const QUIET_ZONE: usize = 4;

/// Encoding options; [`QrOptions::default`] picks the version and the mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QrOptions {
    /// Error-correction level stored in the code.
    pub error_correction: ErrorCorrection,
    /// Fixed version, or `None` to pick the smallest one that fits.
    pub version: Option<u8>,
    /// Fixed mask pattern (tests and reproducibility), or `None` for the best one.
    pub mask: Option<u8>,
}

impl Default for QrOptions {
    fn default() -> Self {
        Self {
            error_correction: ErrorCorrection::Medium,
            version: None,
            mask: None,
        }
    }
}

/// A finished QR code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrCode {
    /// Version 1–10.
    pub version: u8,
    /// Error-correction level used to build it.
    pub error_correction: ErrorCorrection,
    /// Mask pattern applied to the data modules.
    pub mask: u8,
    /// Side length in modules (`4 * version + 17`).
    pub size: usize,
    modules: Vec<bool>,
}

impl QrCode {
    /// Whether the module at `(x, y)` is dark. Origin is the top-left corner.
    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        self.modules[y * self.size + x]
    }

    /// Dark modules, for diagnostics and tests.
    pub fn dark_modules(&self) -> usize {
        self.modules.iter().filter(|module| **module).count()
    }

    /// One row of the module matrix as `#` and `.`, without the quiet zone.
    pub fn row(&self, y: usize) -> String {
        (0..self.size)
            .map(|x| if self.is_dark(x, y) { '#' } else { '.' })
            .collect()
    }

    /// Characters per rendered line: the matrix plus the quiet zone.
    pub fn rendered_width(&self) -> usize {
        self.size + 2 * QUIET_ZONE
    }

    /// Lines the half-block rendering occupies, quiet zone included.
    pub fn rendered_lines(&self) -> usize {
        self.rendered_width().div_ceil(2)
    }

    /// Renders the code with Unicode half blocks, two module rows per line.
    ///
    /// `inverted` swaps the colours for light-on-dark terminals: scanners only
    /// care about contrast, so both renderings are valid. The quiet zone is part
    /// of the drawing rather than the terminal background, which is what makes
    /// the inverted rendering scannable on a dark theme.
    pub fn render(&self, inverted: bool) -> String {
        let width = self.rendered_width();
        let mut rendered = String::with_capacity(self.rendered_lines() * (width + 1));
        for row in 0..self.rendered_lines() {
            let upper = (row * 2) as isize - QUIET_ZONE as isize;
            let lower = upper + 1;
            for column in 0..width {
                let x = column as isize - QUIET_ZONE as isize;
                let top_dark = self.dark_or_quiet(x, upper);
                let bottom_dark = self.dark_or_quiet(x, lower);
                let (top_dark, bottom_dark) = if inverted {
                    (!top_dark, !bottom_dark)
                } else {
                    (top_dark, bottom_dark)
                };
                rendered.push(match (top_dark, bottom_dark) {
                    (false, false) => ' ',
                    (true, false) => '▀',
                    (false, true) => '▄',
                    (true, true) => '█',
                });
            }
            while rendered.ends_with(' ') {
                rendered.pop();
            }
            rendered.push('\n');
        }
        rendered
    }

    /// Renders one character per module; used by tests and by terminals whose
    /// font cannot draw half blocks.
    pub fn render_ascii(&self) -> String {
        let side = "  ".repeat(QUIET_ZONE);
        let mut rendered = String::new();
        for _ in 0..QUIET_ZONE {
            rendered.push('\n');
        }
        for y in 0..self.size {
            rendered.push_str(&side);
            rendered.push_str(&self.row(y));
            rendered.push_str(&side);
            rendered.push('\n');
        }
        for _ in 0..QUIET_ZONE {
            rendered.push('\n');
        }
        rendered
    }

    /// Encodes `text`, for symmetry with the free [`encode`] function.
    pub fn encode(text: &str, options: QrOptions) -> Result<Self, QrError> {
        encode_with_options(text, options)
    }

    /// Renders the symbol as a standalone SVG document.
    ///
    /// One `<path>` carries every dark module, so the document stays small and
    /// diffs cleanly in tests. `module_pixels` is the side of one module in user
    /// units — the image is `(size + 2 * QUIET_ZONE) * module_pixels` square —
    /// and `inverted` swaps the colours for light-on-dark backgrounds.
    pub fn to_svg(&self, module_pixels: usize, inverted: bool) -> String {
        self.to_svg_with_title(module_pixels, inverted, "")
    }

    /// [`QrCode::to_svg`] with a `<title>` the browser shows on hover and screen
    /// readers announce.
    ///
    /// The title is XML-escaped, so it can carry the URL the symbol encodes.
    pub fn to_svg_with_title(&self, module_pixels: usize, inverted: bool, title: &str) -> String {
        let side = self.rendered_width() * module_pixels;
        let (background, foreground) = if inverted {
            ("#000000", "#ffffff")
        } else {
            ("#ffffff", "#000000")
        };
        let mut path = String::new();
        for y in 0..self.size {
            for x in 0..self.size {
                if self.is_dark(x, y) {
                    let left = (x + QUIET_ZONE) * module_pixels;
                    let top = (y + QUIET_ZONE) * module_pixels;
                    path.push_str(&format!(
                        "M{left} {top}h{module_pixels}v{module_pixels}h-{module_pixels}z"
                    ));
                }
            }
        }
        let label = if title.is_empty() {
            String::new()
        } else {
            format!("<title>{}</title>", escape_xml(title))
        };
        format!(
            concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{side}" height="{side}" "#,
                r#"viewBox="0 0 {side} {side}" role="img" aria-label="QR code">{label}"#,
                r#"<rect width="{side}" height="{side}" fill="{background}"/>"#,
                r#"<path d="{path}" fill="{foreground}"/></svg>"#
            ),
            side = side,
            background = background,
            path = path,
            foreground = foreground,
            label = label
        )
    }

    /// Renders the symbol as a PNG image.
    ///
    /// The document is 1-bit greyscale — the smallest form a QR code can take —
    /// and it is written with stored deflate blocks, so it needs no compressor
    /// and no dependency. `module_pixels` is the side of one module in pixels
    /// (at least one) and `inverted` swaps the colours for dark backgrounds,
    /// exactly like [`QrCode::to_svg`]. This is what `/actuator/qr?format=png`
    /// serves, for clients that want a raster image.
    pub fn to_png(&self, module_pixels: usize, inverted: bool) -> Vec<u8> {
        let module_pixels = module_pixels.max(1);
        let side = self.rendered_width() * module_pixels;
        let bytes_per_row = side.div_ceil(8);
        let mut raw = Vec::with_capacity((bytes_per_row + 1) * side);
        for y in 0..side {
            // Filter type 0: no prediction, which keeps the reader trivial.
            raw.push(0);
            let mut row = vec![0u8; bytes_per_row];
            for x in 0..side {
                let module_x = x / module_pixels;
                let module_y = y / module_pixels;
                let dark = module_x >= QUIET_ZONE
                    && module_y >= QUIET_ZONE
                    && module_x < QUIET_ZONE + self.size
                    && module_y < QUIET_ZONE + self.size
                    && self.is_dark(module_x - QUIET_ZONE, module_y - QUIET_ZONE);
                // An 8-bit greyscale sample with one bit set is white, so a
                // dark module clears its bit unless the colours are swapped.
                let light = if inverted { dark } else { !dark };
                if light {
                    row[x / 8] |= 1 << (7 - (x % 8));
                }
            }
            raw.extend_from_slice(&row);
        }
        let mut png = Vec::with_capacity(raw.len() + 128);
        png.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        let mut header = Vec::with_capacity(13);
        header.extend_from_slice(&(side as u32).to_be_bytes());
        header.extend_from_slice(&(side as u32).to_be_bytes());
        // Bit depth 1, colour type 0 (greyscale), deflate, no filter, no interlace.
        header.extend_from_slice(&[1, 0, 0, 0, 0]);
        push_png_chunk(&mut png, b"IHDR", &header);
        push_png_chunk(&mut png, b"IDAT", &zlib_stored(&raw));
        push_png_chunk(&mut png, b"IEND", &[]);
        png
    }

    /// Module state treating the quiet zone as light; `y == size` is the padding row.
    fn dark_or_quiet(&self, x: isize, y: isize) -> bool {
        let size = self.size as isize;
        if x < 0 || y < 0 || x >= size || y >= size {
            return false;
        }
        self.is_dark(x as usize, y as usize)
    }
}

/// Encodes `text` as a byte-mode QR code with a medium error-correction level.
pub fn encode(text: &str) -> Result<QrCode, QrError> {
    encode_with_options(text, QrOptions::default())
}

/// Encodes `text` with explicit options.
pub fn encode_with_options(text: &str, options: QrOptions) -> Result<QrCode, QrError> {
    let data = text.as_bytes();
    let version = match options.version {
        Some(version) => {
            if !(MIN_VERSION..=MAX_VERSION).contains(&version) {
                return Err(QrError::UnsupportedVersion { version });
            }
            if data.len() > data_capacity(version, options.error_correction) {
                let needs = smallest_version(data.len(), options.error_correction)?.version;
                return Err(QrError::VersionTooSmall { version, needs });
            }
            version
        }
        None => smallest_version(data.len(), options.error_correction)?.version,
    };
    let mask = match options.mask {
        Some(mask) if mask > 7 => return Err(QrError::UnsupportedMask { mask }),
        Some(mask) => Some(mask),
        None => None,
    };

    let codewords = build_codewords(data, version, options.error_correction);
    let chosen = match mask {
        Some(mask) => mask,
        None => best_mask(version, options.error_correction, &codewords),
    };
    Ok(build_matrix(
        version,
        options.error_correction,
        chosen,
        &codewords,
    ))
}

/// Address a phone on the same network can reach, if one can be detected.
///
/// Uses the routing table rather than an external crate: a UDP socket connected
/// to a documentation-range address resolves the outgoing interface without
/// sending a single packet. `None` means the machine has no usable route, and
/// callers keep the address the application printed.
pub fn local_ipv4() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    match socket.local_addr().ok()? {
        std::net::SocketAddr::V4(address) => {
            let ip = *address.ip();
            if ip.is_loopback() || ip.is_unspecified() {
                None
            } else {
                Some(ip)
            }
        }
        std::net::SocketAddr::V6(_) => None,
    }
}

/// Rewrites a loopback or wildcard URL so another device can open it.
///
/// Addresses that are already reachable, and URLs without a host, are returned
/// unchanged, which keeps the printed link faithful to what the application
/// logged when there is nothing better to offer.
pub fn reachable_url(url: &str, address: Option<Ipv4Addr>) -> String {
    let Some(address) = address else {
        return url.to_string();
    };
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let (authority, path) = match rest.find('/') {
        Some(index) => rest.split_at(index),
        None => (rest, ""),
    };
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let (host, port) = split_host_port(host_port);
    if !is_local_host(&host) {
        return url.to_string();
    }
    match port {
        Some(port) => format!("{scheme}://{address}:{port}{path}"),
        None => format!("{scheme}://{address}{path}"),
    }
}

/// Splits `host:port`, handling the bracketed IPv6 spelling.
fn split_host_port(authority: &str) -> (String, Option<String>) {
    if let Some(rest) = authority.strip_prefix('[') {
        let Some((host, remainder)) = rest.split_once(']') else {
            return (authority.to_string(), None);
        };
        let port = remainder
            .strip_prefix(':')
            .filter(|port| !port.is_empty())
            .map(str::to_string);
        return (format!("[{host}]"), port);
    }
    match authority.rsplit_once(':') {
        Some((host, port))
            if !port.is_empty() && port.chars().all(|character| character.is_ascii_digit()) =>
        {
            (host.to_string(), Some(port.to_string()))
        }
        _ => (authority.to_string(), None),
    }
}

/// Whether `host` only resolves on this machine.
fn is_local_host(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    if lower == "localhost" {
        return true;
    }
    let bare = lower.trim_start_matches('[').trim_end_matches(']');
    if bare == "::" || bare == "::1" {
        return true;
    }
    match bare.parse::<Ipv4Addr>() {
        Ok(address) => address.is_loopback() || address.is_unspecified(),
        Err(_) => false,
    }
}

/// Whether the half-block rendering has to be inverted for this terminal.
///
/// Reads `COLORFGBG` (`foreground;background`), which many terminal emulators
/// export: background indexes 0–7 are the dark half of the palette, so the code
/// has to be drawn as light modules on dark. Unknown values keep the plain
/// rendering, which is the right polarity on a light background.
pub fn prefers_inverted(colorfgbg: Option<&str>) -> bool {
    let Some(value) = colorfgbg else {
        return false;
    };
    let background = value
        .rsplit(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match background.parse::<u8>() {
        Ok(index) => index < 8,
        Err(_) => matches!(background.as_str(), "black" | "dark"),
    }
}

/// [`prefers_inverted`] for the current environment.
pub fn default_inverted_for_terminal() -> bool {
    prefers_inverted(std::env::var("COLORFGBG").ok().as_deref())
}

/// How a code should be drawn: whether to draw one at all, one character per
/// module, a forced polarity, and the error-correction level.
///
/// `cargo linda run --qr` and `cargo linda ui --qr` fill it from their flags;
/// the actuator and the dashboard use the same shape for the SVG they serve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QrRequest {
    /// Whether a code should be printed at all.
    pub enabled: bool,
    /// One character per module, for terminals that cannot draw half blocks.
    pub ascii: bool,
    /// `Some(true)` when `--qr-invert` forced the rendering used by dark terminals.
    pub inverted: Option<bool>,
    /// Error-correction level for the printed code.
    pub error_correction: ErrorCorrection,
}

impl Default for QrRequest {
    fn default() -> Self {
        Self {
            enabled: false,
            ascii: false,
            inverted: None,
            error_correction: ErrorCorrection::Medium,
        }
    }
}

/// Appends one PNG chunk: length, type, data, and the CRC over type and data.
fn push_png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

/// Wraps `data` in a zlib stream made of stored deflate blocks.
///
/// Stored blocks carry their bytes verbatim, so the "compression" is a framing
/// of at most 65535 bytes per block plus the two checksums — which is all a QR
/// image needs, and it keeps the encoder free of dependencies.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 0xffff * 5 + 16);
    // Deflate, 32 KiB window: the only header a stored stream can use.
    out.extend_from_slice(&[0x78, 0x01]);
    let mut blocks = data.chunks(0xffff).peekable();
    if blocks.peek().is_none() {
        // An empty stream still needs a final, empty block.
        out.extend_from_slice(&[1, 0, 0, 0xff, 0xff]);
    }
    while let Some(block) = blocks.next() {
        let final_block = blocks.peek().is_none();
        out.push(u8::from(final_block));
        let length = block.len() as u16;
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&(!length).to_le_bytes());
        out.extend_from_slice(block);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// CRC-32 as PNG defines it: the IEEE polynomial, reflected, seeded with ones.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let carry = crc & 1 == 1;
            crc >>= 1;
            if carry {
                crc ^= 0xedb8_8320;
            }
        }
    }
    !crc
}

/// Adler-32, the checksum an uncompressed zlib stream ends with.
fn adler32(data: &[u8]) -> u32 {
    const MODULUS: u32 = 65_521;
    let mut low = 1u32;
    let mut high = 0u32;
    for byte in data {
        low = (low + u32::from(*byte)) % MODULUS;
        high = (high + low) % MODULUS;
    }
    (high << 16) | low
}

/// Escapes the characters XML reserves in text nodes.
fn escape_xml(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// Ready-to-print block: a label, the code, and the URL it encodes.
///
/// Includes the address underneath so it can be copied by hand when a phone is
/// not at hand, and so a failed scan never hides where the application lives.
pub fn terminal_panel(
    url: &str,
    options: QrOptions,
    inverted: bool,
    ascii: bool,
) -> Result<String, QrError> {
    let code = encode_with_options(url, options)?;
    let mut panel = String::new();
    panel.push_str("Scan to open on your phone:\n");
    if ascii {
        panel.push_str(&code.render_ascii());
    } else {
        panel.push_str(&code.render(inverted));
    }
    panel.push_str(url);
    panel.push('\n');
    Ok(panel)
}

/// Version chosen for a payload of `bytes` bytes.
fn smallest_version(bytes: usize, level: ErrorCorrection) -> Result<FittedVersion, QrError> {
    let mut capacity = 0;
    for version in MIN_VERSION..=MAX_VERSION {
        capacity = data_capacity(version, level);
        if bytes <= capacity {
            return Ok(FittedVersion { version, capacity });
        }
    }
    Err(QrError::DataTooLong { bytes, capacity })
}

struct FittedVersion {
    version: u8,
    #[allow(dead_code)]
    capacity: usize,
}

/// Error-correction codewords per block, per version and level (`L`, `M`, `Q`, `H`).
const EC_CODEWORDS_PER_BLOCK: [[usize; 4]; MAX_VERSION as usize] = [
    [7, 10, 13, 17],  // v1
    [10, 16, 22, 28], // v2
    [15, 26, 18, 22], // v3
    [20, 18, 26, 16], // v4
    [26, 24, 18, 22], // v5
    [18, 16, 24, 28], // v6
    [20, 18, 18, 26], // v7
    [24, 22, 22, 26], // v8
    [30, 22, 20, 24], // v9
    [18, 26, 24, 28], // v10
];

/// Block layout per version and level: `[blocks, data codewords]` for the first
/// group and, when present, `[blocks, data codewords]` for the second group
/// (whose blocks carry one extra codeword).
const BLOCKS: [[[usize; 4]; 4]; MAX_VERSION as usize] = [
    [[1, 19, 0, 0], [1, 16, 0, 0], [1, 13, 0, 0], [1, 9, 0, 0]],
    [[1, 34, 0, 0], [1, 28, 0, 0], [1, 22, 0, 0], [1, 16, 0, 0]],
    [[1, 55, 0, 0], [1, 44, 0, 0], [2, 17, 0, 0], [2, 13, 0, 0]],
    [[1, 80, 0, 0], [2, 32, 0, 0], [2, 24, 0, 0], [4, 9, 0, 0]],
    [
        [1, 108, 0, 0],
        [2, 43, 0, 0],
        [2, 15, 2, 16],
        [2, 11, 2, 12],
    ],
    [[2, 68, 0, 0], [4, 27, 0, 0], [4, 19, 0, 0], [4, 15, 0, 0]],
    [[2, 78, 0, 0], [4, 31, 0, 0], [2, 14, 4, 15], [4, 13, 1, 14]],
    [
        [2, 97, 0, 0],
        [2, 38, 2, 39],
        [4, 18, 2, 19],
        [4, 14, 2, 15],
    ],
    [
        [2, 116, 0, 0],
        [3, 36, 2, 37],
        [4, 16, 4, 17],
        [4, 12, 4, 13],
    ],
    [
        [2, 68, 2, 69],
        [4, 43, 1, 44],
        [6, 19, 2, 20],
        [6, 15, 2, 16],
    ],
];

/// Centre coordinates of the alignment patterns, per version.
const ALIGNMENT: [&[usize]; MAX_VERSION as usize] = [
    &[],
    &[6, 18],
    &[6, 22],
    &[6, 26],
    &[6, 30],
    &[6, 34],
    &[6, 22, 38],
    &[6, 24, 42],
    &[6, 26, 46],
    &[6, 28, 50],
];

/// Data bytes a version holds after the mode and count indicators.
fn data_capacity(version: u8, level: ErrorCorrection) -> usize {
    let entry = table_entry(version, level);
    let bits = entry
        .groups
        .iter()
        .map(|(blocks, data)| blocks * data * 8)
        .sum::<usize>();
    (bits - 4 - count_bits(version)) / 8
}

/// Bits in the byte-mode character-count indicator.
fn count_bits(version: u8) -> usize {
    if version < 10 {
        8
    } else {
        16
    }
}

struct RsEntry {
    /// `(blocks, data codewords)` per group.
    groups: Vec<(usize, usize)>,
    ec_codewords: usize,
}

fn table_entry(version: u8, level: ErrorCorrection) -> RsEntry {
    let column = BLOCKS[version as usize - 1][level.index()];
    let mut groups = vec![(column[0], column[1])];
    if column[2] != 0 {
        groups.push((column[2], column[3]));
    }
    RsEntry {
        groups,
        ec_codewords: EC_CODEWORDS_PER_BLOCK[version as usize - 1][level.index()],
    }
}

/// Interleaved data + error-correction codewords ready for placement.
fn build_codewords(data: &[u8], version: u8, level: ErrorCorrection) -> Vec<u8> {
    let entry = table_entry(version, level);
    // The data segment is padded up to the number of data codewords, which is one
    // or two bytes longer than the payload capacity reported by `data_capacity`.
    let data_codewords = entry
        .groups
        .iter()
        .map(|(blocks, block_data)| blocks * block_data)
        .sum::<usize>();

    let mut bits = BitBuffer::new();
    bits.push(0b0100, 4);
    bits.push(data.len() as u32, count_bits(version));
    for byte in data {
        bits.push((*byte).into(), 8);
    }
    // Terminator, byte alignment, and the alternating pad bytes.
    let capacity_bits = data_codewords * 8;
    let remaining = capacity_bits.saturating_sub(bits.len());
    bits.push(0, remaining.min(4));
    while !bits.len().is_multiple_of(8) {
        bits.push(0, 1);
    }
    let mut payload = bits.into_bytes();
    let mut pad = 0xEC;
    while payload.len() < data_codewords {
        payload.push(pad);
        pad ^= 0xEC ^ 0x11;
    }

    let (exp, log) = gf_tables();
    let mut blocks: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    let mut offset = 0;
    for (count, block_data) in &entry.groups {
        for _ in 0..*count {
            let chunk = payload[offset..offset + block_data].to_vec();
            offset += block_data;
            let ec = rs_remainder(&chunk, entry.ec_codewords, &exp, &log);
            blocks.push((chunk, ec));
        }
    }

    let mut interleaved = Vec::with_capacity(blocks.iter().map(|(d, ec)| d.len() + ec.len()).sum());
    let longest = blocks.iter().map(|(data, _)| data.len()).max().unwrap_or(0);
    for index in 0..longest {
        for (data, _) in &blocks {
            if let Some(byte) = data.get(index) {
                interleaved.push(*byte);
            }
        }
    }
    for index in 0..entry.ec_codewords {
        for (_, ec) in &blocks {
            interleaved.push(ec[index]);
        }
    }
    interleaved
}

/// Big-endian bit accumulator used for the data segment.
struct BitBuffer {
    bits: Vec<bool>,
}

impl BitBuffer {
    fn new() -> Self {
        Self { bits: Vec::new() }
    }

    fn push(&mut self, value: u32, length: usize) {
        for index in (0..length).rev() {
            self.bits.push((value >> index) & 1 == 1);
        }
    }

    fn len(&self) -> usize {
        self.bits.len()
    }

    fn into_bytes(self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.bits.len() / 8);
        for chunk in self.bits.chunks(8) {
            let mut byte = 0u8;
            for (index, bit) in chunk.iter().enumerate() {
                if *bit {
                    byte |= 1 << (7 - index);
                }
            }
            bytes.push(byte);
        }
        bytes
    }
}

/// Exponentiation and logarithm tables for GF(256) with the QR primitive 0x11D.
fn gf_tables() -> ([u8; 512], [u8; 256]) {
    let mut exp = [0u8; 512];
    let mut log = [0u8; 256];
    let mut value: u16 = 1;
    for (exponent, slot) in exp.iter_mut().enumerate().take(255) {
        *slot = value as u8;
        log[value as usize] = exponent as u8;
        value <<= 1;
        if value & 0x100 != 0 {
            value ^= 0x11D;
        }
    }
    // The tables repeat every 255 entries, so the range above is doubled.
    for exponent in 255..512 {
        exp[exponent] = exp[exponent - 255];
    }
    (exp, log)
}

fn gf_multiply(left: u8, right: u8, exp: &[u8; 512], log: &[u8; 256]) -> u8 {
    if left == 0 || right == 0 {
        return 0;
    }
    exp[log[left as usize] as usize + log[right as usize] as usize]
}

/// Generator polynomial of the Reed–Solomon code, without its leading `1`.
fn generator_polynomial(degree: usize, exp: &[u8; 512], log: &[u8; 256]) -> Vec<u8> {
    let mut polynomial = vec![1u8];
    for index in 0..degree {
        let mut next = vec![0u8; polynomial.len() + 1];
        for (position, coefficient) in polynomial.iter().enumerate() {
            next[position] ^= coefficient;
            next[position + 1] ^= gf_multiply(*coefficient, exp[index], exp, log);
        }
        polynomial = next;
    }
    polynomial.remove(0);
    polynomial
}

/// Error-correction codewords for one block.
fn rs_remainder(data: &[u8], degree: usize, exp: &[u8; 512], log: &[u8; 256]) -> Vec<u8> {
    let generator = generator_polynomial(degree, exp, log);
    let mut remainder = vec![0u8; degree];
    for byte in data {
        let factor = byte ^ remainder[0];
        remainder.rotate_left(1);
        remainder[degree - 1] = 0;
        if factor != 0 {
            for (index, coefficient) in generator.iter().enumerate() {
                remainder[index] ^= gf_multiply(*coefficient, factor, exp, log);
            }
        }
    }
    remainder
}

/// Builds the module matrix with a fixed mask.
fn build_matrix(version: u8, level: ErrorCorrection, mask: u8, codewords: &[u8]) -> QrCode {
    let size = 4 * version as usize + 17;
    let mut matrix = Matrix::new(size);
    matrix.draw_finder(0, 0);
    matrix.draw_finder(size - 7, 0);
    matrix.draw_finder(0, size - 7);
    // Alignment patterns come before the timing patterns: a centre that sits on a
    // timing line is then drawn in full and the timing line simply skips it.
    matrix.draw_alignment(ALIGNMENT[version as usize - 1]);
    matrix.draw_timing();
    matrix.draw_format(level, mask);
    if version >= 7 {
        matrix.draw_version(version);
    }
    matrix.place_data(codewords, mask);
    QrCode {
        version,
        error_correction: level,
        mask,
        size,
        modules: matrix.modules,
    }
}

/// Function modules are drawn first; data fills whatever is still free.
struct Matrix {
    size: usize,
    modules: Vec<bool>,
    reserved: Vec<bool>,
}

impl Matrix {
    fn new(size: usize) -> Self {
        Self {
            size,
            modules: vec![false; size * size],
            reserved: vec![false; size * size],
        }
    }

    fn set(&mut self, x: usize, y: usize, dark: bool) {
        self.modules[y * self.size + x] = dark;
        self.reserved[y * self.size + x] = true;
    }

    fn is_reserved(&self, x: usize, y: usize) -> bool {
        self.reserved[y * self.size + x]
    }

    /// Finder pattern plus its separator ring, drawn from the top-left corner.
    fn draw_finder(&mut self, left: usize, top: usize) {
        for y in top as isize - 1..=top as isize + 7 {
            for x in left as isize - 1..=left as isize + 7 {
                if x < 0 || y < 0 || x >= self.size as isize || y >= self.size as isize {
                    continue;
                }
                let row = y - top as isize;
                let column = x - left as isize;
                let dark = (0..7).contains(&row) && (column == 0 || column == 6)
                    || (0..7).contains(&column) && (row == 0 || row == 6)
                    || (2..=4).contains(&row) && (2..=4).contains(&column);
                self.set(x as usize, y as usize, dark);
            }
        }
    }

    fn draw_timing(&mut self) {
        for index in 8..self.size - 8 {
            if !self.is_reserved(index, 6) {
                self.set(index, 6, index.is_multiple_of(2));
            }
            if !self.is_reserved(6, index) {
                self.set(6, index, index.is_multiple_of(2));
            }
        }
    }

    fn draw_alignment(&mut self, centres: &[usize]) {
        for top in centres {
            for left in centres {
                if self.is_reserved(*left, *top) {
                    continue;
                }
                for row in -2isize..=2 {
                    for column in -2isize..=2 {
                        let x = (*left as isize + column) as usize;
                        let y = (*top as isize + row) as usize;
                        let dark = row.abs() == 2 || column.abs() == 2 || (row == 0 && column == 0);
                        self.set(x, y, dark);
                    }
                }
            }
        }
    }

    fn draw_format(&mut self, level: ErrorCorrection, mask: u8) {
        let bits = bch_format((level.format_bits() << 3) | mask as u32);
        for index in 0..15 {
            let dark = (bits >> index) & 1 == 1;
            if index < 6 {
                self.set(8, index, dark);
            } else if index < 8 {
                self.set(8, index + 1, dark);
            } else {
                self.set(8, self.size - 15 + index, dark);
            }
            if index < 8 {
                self.set(self.size - index - 1, 8, dark);
            } else if index < 9 {
                self.set(15 - index, 8, dark);
            } else {
                self.set(14 - index, 8, dark);
            }
        }
        // The module above the bottom-left finder is always dark.
        self.set(8, self.size - 8, true);
    }

    fn draw_version(&mut self, version: u8) {
        let bits = bch_version(version as u32);
        for index in 0..18 {
            let dark = (bits >> index) & 1 == 1;
            let row = index / 3;
            let column = index % 3;
            self.set(column + self.size - 11, row, dark);
            self.set(row, column + self.size - 11, dark);
        }
    }

    /// Fills free modules in the standard zigzag, applying the mask.
    fn place_data(&mut self, codewords: &[u8], mask: u8) {
        let mut bit_index = 7i32;
        let mut byte_index = 0usize;
        let mut row = self.size as isize - 1;
        let mut direction = -1isize;
        let mut column = self.size as isize - 1;
        while column > 0 {
            if column == 6 {
                column -= 1;
            }
            loop {
                for offset in 0..2isize {
                    let x = (column - offset) as usize;
                    let y = row as usize;
                    if self.is_reserved(x, y) {
                        continue;
                    }
                    let mut dark = false;
                    if byte_index < codewords.len() {
                        dark = (codewords[byte_index] >> bit_index) & 1 == 1;
                    }
                    if mask_applies(mask, y, x) {
                        dark = !dark;
                    }
                    self.modules[y * self.size + x] = dark;
                    bit_index -= 1;
                    if bit_index < 0 {
                        byte_index += 1;
                        bit_index = 7;
                    }
                }
                row += direction;
                if row < 0 || row >= self.size as isize {
                    row -= direction;
                    direction = -direction;
                    break;
                }
            }
            column -= 2;
        }
    }
}

/// Whether mask pattern `mask` inverts the module at row `row`, column `column`.
fn mask_applies(mask: u8, row: usize, column: usize) -> bool {
    let (row, column) = (row as u32, column as u32);
    match mask {
        0 => (row + column).is_multiple_of(2),
        1 => row.is_multiple_of(2),
        2 => column.is_multiple_of(3),
        3 => (row + column).is_multiple_of(3),
        4 => (row / 2 + column / 3).is_multiple_of(2),
        5 => (row * column) % 2 + (row * column) % 3 == 0,
        6 => ((row * column) % 2 + (row * column) % 3).is_multiple_of(2),
        _ => ((row * column) % 3 + (row + column) % 2).is_multiple_of(2),
    }
}

/// BCH(15, 5) format information with the fixed mask required by the spec.
fn bch_format(data: u32) -> u32 {
    let generator = 0b101_0011_0111;
    let mut remainder = data << 10;
    // Long division: cancel the leading term while the remainder is long enough.
    // The condition compares the lengths instead of subtracting them, so the
    // shift can never underflow.
    while bit_length(remainder) >= bit_length(generator) {
        remainder ^= generator << (bit_length(remainder) - bit_length(generator));
    }
    ((data << 10) | remainder) ^ 0b101_0100_0001_0010
}

/// BCH(18, 6) version information for versions 7 and above.
fn bch_version(version: u32) -> u32 {
    let generator = 0b1_1111_0010_0101;
    let mut remainder = version << 12;
    while bit_length(remainder) >= bit_length(generator) {
        remainder ^= generator << (bit_length(remainder) - bit_length(generator));
    }
    (version << 12) | remainder
}

fn bit_length(value: u32) -> u32 {
    if value == 0 {
        0
    } else {
        32 - value.leading_zeros()
    }
}

/// Mask chosen by the penalty heuristic; lower is better.
fn best_mask(version: u8, level: ErrorCorrection, codewords: &[u8]) -> u8 {
    let mut chosen = 0u8;
    let mut best_penalty = u32::MAX;
    for mask in 0..8 {
        let code = build_matrix(version, level, mask, codewords);
        let penalty = mask_penalty(&code);
        if penalty < best_penalty {
            best_penalty = penalty;
            chosen = mask;
        }
    }
    chosen
}

/// Penalty score of a finished matrix.
///
/// Implements the four scoring rules of the specification, including the
/// 1:1:3:1:1 finder-like pattern check, so the chosen mask is the same one a
/// scanner-optimising encoder would pick.
fn mask_penalty(code: &QrCode) -> u32 {
    let size = code.size as isize;
    let dark = |x: isize, y: isize| code.is_dark(x as usize, y as usize);
    let mut penalty = 0;

    // Rule 1: runs of five or more modules of the same colour.
    for index in 0..size {
        penalty += run_penalty((0..size).map(|step| dark(step, index)));
        penalty += run_penalty((0..size).map(|step| dark(index, step)));
    }

    // Rule 2: 2x2 blocks of one colour.
    for y in 0..size - 1 {
        for x in 0..size - 1 {
            let corner = dark(x, y);
            if corner == dark(x + 1, y) && corner == dark(x, y + 1) && corner == dark(x + 1, y + 1)
            {
                penalty += 3;
            }
        }
    }

    // Rule 3: finder-like patterns with four light modules on either side.
    for index in 0..size {
        penalty += pattern_penalty((0..size).map(|step| dark(step, index)));
        penalty += pattern_penalty((0..size).map(|step| dark(index, step)));
    }

    // Rule 4: deviation from an even split of dark and light modules.
    let dark_modules = code.dark_modules() as u64;
    let total = (size * size) as u64;
    // Counted in whole five-percent steps, computed exactly: flooring the
    // percentage first would turn a 45.8% share into a full step.
    let deviation = (100 * dark_modules).abs_diff(50 * total);
    penalty += 10 * (deviation / (5 * total)) as u32;
    penalty
}

fn run_penalty(dark: impl Iterator<Item = bool>) -> u32 {
    let mut penalty = 0;
    let mut previous = None;
    let mut run = 0u32;
    for module in dark {
        if previous == Some(module) {
            run += 1;
        } else {
            if run >= 5 {
                penalty += 3 + (run - 5);
            }
            previous = Some(module);
            run = 1;
        }
    }
    if run >= 5 {
        penalty += 3 + (run - 5);
    }
    penalty
}

/// The `1:1:3:1:1` finder-like core: dark, light, dark, dark, dark, light, dark.
const FINDER_LIKE_CORE: [bool; 7] = [true, false, true, true, true, false, true];

/// Rule 3 occurrences in one line.
///
/// The core counts when four light modules precede or follow it. A missing side
/// is the edge of the symbol, where the quiet zone provides the light area, and
/// an occurrence is counted once even when both sides are light.
fn pattern_penalty(dark: impl Iterator<Item = bool>) -> u32 {
    let line = dark.collect::<Vec<_>>();
    let mut penalty = 0;
    let mut index = 0;
    while index + FINDER_LIKE_CORE.len() <= line.len() {
        if line[index..index + FINDER_LIKE_CORE.len()] != FINDER_LIKE_CORE[..] {
            index += 1;
            continue;
        }
        let after = index + FINDER_LIKE_CORE.len();
        let light_before = line[index.saturating_sub(4)..index]
            .iter()
            .all(|module| !*module);
        let light_after = line[after..(after + 4).min(line.len())]
            .iter()
            .all(|module| !*module);
        if light_before || light_after {
            penalty += 40;
            index = after;
        } else {
            index += 4;
        }
    }
    penalty
}

#[cfg(test)]
mod tests {
    use super::{
        data_capacity, encode, encode_with_options, prefers_inverted, reachable_url,
        terminal_panel, ErrorCorrection, QrError, QrOptions, MAX_VERSION, QUIET_ZONE,
    };

    /// Reference figures captured from an independent encoder (`qrcode`): the
    /// chosen mask and the number of dark modules for a payload that fills the
    /// version, together with every symbol below. Each entry is
    /// `(version, level, mask, dark modules)`, and every one of them was also
    /// decoded back from the finished matrix with `zxing-cpp`.
    const REFERENCE_SYMBOLS: [(u8, ErrorCorrection, u8, usize); 40] = [
        (1, ErrorCorrection::Low, 2, 232),
        (1, ErrorCorrection::Medium, 3, 220),
        (1, ErrorCorrection::Quartile, 7, 232),
        (1, ErrorCorrection::High, 6, 230),
        (2, ErrorCorrection::Low, 2, 324),
        (2, ErrorCorrection::Medium, 3, 322),
        (2, ErrorCorrection::Quartile, 7, 328),
        (2, ErrorCorrection::High, 1, 322),
        (3, ErrorCorrection::Low, 2, 421),
        (3, ErrorCorrection::Medium, 4, 443),
        (3, ErrorCorrection::Quartile, 7, 430),
        (3, ErrorCorrection::High, 0, 418),
        (4, ErrorCorrection::Low, 7, 547),
        (4, ErrorCorrection::Medium, 2, 553),
        (4, ErrorCorrection::Quartile, 7, 535),
        (4, ErrorCorrection::High, 2, 535),
        (5, ErrorCorrection::Low, 7, 722),
        (5, ErrorCorrection::Medium, 5, 675),
        (5, ErrorCorrection::Quartile, 2, 700),
        (5, ErrorCorrection::High, 1, 686),
        (6, ErrorCorrection::Low, 2, 851),
        (6, ErrorCorrection::Medium, 2, 857),
        (6, ErrorCorrection::Quartile, 7, 868),
        (6, ErrorCorrection::High, 2, 863),
        (7, ErrorCorrection::Low, 2, 1050),
        (7, ErrorCorrection::Medium, 5, 1072),
        (7, ErrorCorrection::Quartile, 6, 1060),
        (7, ErrorCorrection::High, 4, 1016),
        (8, ErrorCorrection::Low, 2, 1242),
        (8, ErrorCorrection::Medium, 5, 1309),
        (8, ErrorCorrection::Quartile, 2, 1248),
        (8, ErrorCorrection::High, 2, 1224),
        (9, ErrorCorrection::Low, 2, 1412),
        (9, ErrorCorrection::Medium, 7, 1443),
        (9, ErrorCorrection::Quartile, 7, 1423),
        (9, ErrorCorrection::High, 1, 1445),
        (10, ErrorCorrection::Low, 4, 1658),
        (10, ErrorCorrection::Medium, 2, 1674),
        (10, ErrorCorrection::Quartile, 4, 1684),
        (10, ErrorCorrection::High, 5, 1668),
    ];

    /// Largest byte-mode payload per version, in `L`, `M`, `Q`, `H` order,
    /// confirmed by bisection against the reference encoder.
    const REFERENCE_CAPACITIES: [[usize; 4]; 10] = [
        [17, 14, 11, 7],
        [32, 26, 20, 14],
        [53, 42, 32, 24],
        [78, 62, 46, 34],
        [106, 84, 60, 44],
        [134, 106, 74, 58],
        [154, 122, 86, 64],
        [192, 152, 108, 84],
        [230, 180, 130, 98],
        [271, 213, 151, 119],
    ];

    /// Payload that fills a version exactly, byte for byte.
    fn filling_payload(capacity: usize) -> String {
        "linda-dev-qr-".repeat(12).chars().take(capacity).collect()
    }

    fn version_one_matrix() -> Vec<&'static str> {
        vec![
            "#######.#.....#######",
            "#.....#.#####.#.....#",
            "#.###.#..#.##.#.###.#",
            "#.###.#.##..#.#.###.#",
            "#.###.#....#..#.###.#",
            "#.....#...###.#.....#",
            "#######.#.#.#.#######",
            "........#.###........",
            "#.##.###.#.##.#..#.##",
            "..#.......###.##.##..",
            "#######.#..#.###...##",
            "#.#....###.#....##.#.",
            "..#####.....#...#.#.#",
            "........#.##.#....#.#",
            "#######.#.#######....",
            "#.....#.###..#.#.####",
            "#.###.#...#.#.#..#...",
            "#.###.#.#.#......###.",
            "#.###.#.#.#.#..#..#..",
            "#.....#...#..####...#",
            "#######.#.#..#.#.....",
        ]
    }

    fn version_two_matrix() -> Vec<&'static str> {
        vec![
            "#######.....####..#######",
            "#.....#....#...#..#.....#",
            "#.###.#..#..##....#.###.#",
            "#.###.#.#.#....#..#.###.#",
            "#.###.#........##.#.###.#",
            "#.....#.#..####.#.#.....#",
            "#######.#.#.#.#.#.#######",
            "........#....#.#.........",
            ".##...#...##.#.#..##.#...",
            "#.##.#.#..##...##.##.#.##",
            "########...#.#####.####.#",
            ".##.##.##.###.##.#.###...",
            "###.#.#.#..#####..##....#",
            "..#..#..####.####.##...##",
            "##..#.#....#...##....##.#",
            "...##...#..###.##.####...",
            "##..#####.#.##..#####..#.",
            "........#.......#...#...#",
            "#######...#.#...#.#.#...#",
            "#.....#..#..#.#.#...#....",
            "#.###.#..#.#...######..##",
            "#.###.#...#.#..#.#..#.##.",
            "#.###.#.######.###.###.##",
            "#.....#.#...###.##.##....",
            "#######....#.#..###..#..#",
        ]
    }

    fn assert_rows(code: &super::QrCode, expected: &[&str]) {
        assert_eq!(code.size, expected.len());
        for (index, row) in expected.iter().enumerate() {
            assert_eq!(code.row(index), *row, "row {index}");
        }
    }

    /// Fixed version and mask: the whole matrix, module by module.
    #[test]
    fn a_forced_mask_reproduces_the_reference_matrix() {
        let options = QrOptions {
            error_correction: ErrorCorrection::Medium,
            version: Some(1),
            mask: Some(3),
        };
        let code = encode_with_options("HELLO LINDA", options).expect("encode");
        assert_rows(&code, &version_one_matrix());
        assert_eq!(code.version, 1);
        assert_eq!(code.mask, 3);
        assert_eq!(code.dark_modules(), 222);
    }

    /// Version and mask chosen by the encoder: the whole matrix again, which
    /// also pins the penalty rules used to pick the mask.
    #[test]
    fn the_chosen_mask_reproduces_the_reference_matrix() {
        let options = QrOptions {
            error_correction: ErrorCorrection::Quartile,
            version: None,
            mask: None,
        };
        let code = encode_with_options("https://linda.rs", options).expect("encode");
        assert_rows(&code, &version_two_matrix());
        assert_eq!(code.version, 2);
        assert_eq!(code.mask, 1);
        assert_eq!(code.dark_modules(), 312);
    }

    #[test]
    fn every_version_and_level_produces_the_reference_symbol() {
        for (version, level, mask, dark_modules) in REFERENCE_SYMBOLS {
            let text = filling_payload(data_capacity(version, level));
            let options = QrOptions {
                error_correction: level,
                version: Some(version),
                mask: None,
            };
            let code = encode_with_options(&text, options).expect("encode reference payload");
            assert_eq!(code.size, 4 * version as usize + 17);
            assert_eq!(code.version, version);
            assert_eq!(
                code.mask,
                mask,
                "version {version} level {}",
                level.as_str()
            );
            assert_eq!(
                code.dark_modules(),
                dark_modules,
                "version {version} level {}",
                level.as_str()
            );
        }
    }

    #[test]
    fn capacities_match_the_reference_encoder() {
        let levels = [
            ErrorCorrection::Low,
            ErrorCorrection::Medium,
            ErrorCorrection::Quartile,
            ErrorCorrection::High,
        ];
        for (index, row) in REFERENCE_CAPACITIES.iter().enumerate() {
            let version = index as u8 + 1;
            for (level_index, level) in levels.iter().enumerate() {
                assert_eq!(
                    data_capacity(version, *level),
                    row[level_index],
                    "version {version} level {}",
                    level.as_str()
                );
            }
        }
    }

    #[test]
    fn payloads_beyond_the_last_version_are_reported() {
        let capacity = data_capacity(MAX_VERSION, ErrorCorrection::High);
        let text = "H".repeat(capacity + 1);
        let options = QrOptions {
            error_correction: ErrorCorrection::High,
            ..QrOptions::default()
        };
        let error = encode_with_options(&text, options).expect_err("payload does not fit");
        assert_eq!(
            error,
            QrError::DataTooLong {
                bytes: 120,
                capacity: 119
            }
        );
        assert!(error.to_string().contains("120 bytes"));
    }

    #[test]
    fn a_version_that_is_too_small_reports_the_version_that_fits() {
        let text = "x".repeat(30);
        let options = QrOptions {
            error_correction: ErrorCorrection::Medium,
            version: Some(1),
            mask: None,
        };
        let error = encode_with_options(&text, options).expect_err("version one is too small");
        assert_eq!(
            error,
            QrError::VersionTooSmall {
                version: 1,
                needs: 3
            }
        );
        assert!(error.to_string().contains("at least version 3"));
    }

    #[test]
    fn unsupported_versions_and_masks_are_rejected() {
        let options = QrOptions {
            version: Some(MAX_VERSION + 1),
            ..QrOptions::default()
        };
        assert_eq!(
            encode_with_options("linda", options).expect_err("version out of range"),
            QrError::UnsupportedVersion { version: 11 }
        );
        let options = QrOptions {
            mask: Some(8),
            ..QrOptions::default()
        };
        assert_eq!(
            encode_with_options("linda", options).expect_err("mask out of range"),
            QrError::UnsupportedMask { mask: 8 }
        );
    }

    #[test]
    fn error_correction_levels_parse_from_the_command_line() {
        assert_eq!(ErrorCorrection::parse("l"), Some(ErrorCorrection::Low));
        assert_eq!(
            ErrorCorrection::parse(" Quartile "),
            Some(ErrorCorrection::Quartile)
        );
        assert_eq!(ErrorCorrection::parse("high"), Some(ErrorCorrection::High));
        assert_eq!(ErrorCorrection::parse("nonsense"), None);
        assert_eq!(ErrorCorrection::Low.as_str(), "L");
        assert_eq!(ErrorCorrection::High.format_bits(), 0b10);
    }

    /// Parses a half-block rendering back into module rows, treating the quiet
    /// zone as light, so the renderer can be checked against the matrix.
    fn parse_half_blocks(rendered: &str, size: usize) -> Vec<Vec<bool>> {
        let rows = rendered.lines().count() * 2;
        let mut modules = vec![vec![false; size + 2 * QUIET_ZONE]; rows];
        for (line_index, line) in rendered.lines().enumerate() {
            for (column, character) in line.chars().enumerate() {
                let (top, bottom) = match character {
                    ' ' => (false, false),
                    '▀' => (true, false),
                    '▄' => (false, true),
                    '█' => (true, true),
                    other => panic!("unexpected half block {other:?}"),
                };
                modules[line_index * 2][column] = top;
                modules[line_index * 2 + 1][column] = bottom;
            }
        }
        modules
    }

    #[test]
    fn half_block_rendering_round_trips_through_the_quiet_zone() {
        let code = encode_with_options(
            "HELLO LINDA",
            QrOptions {
                error_correction: ErrorCorrection::Medium,
                version: Some(1),
                mask: Some(3),
            },
        )
        .expect("encode");
        for inverted in [false, true] {
            let rendered = code.render(inverted);
            assert_eq!(rendered.lines().count(), code.rendered_lines());
            let modules = parse_half_blocks(&rendered, code.size);
            assert_eq!(modules.len(), code.rendered_lines() * 2);
            for (row, module_row) in modules.iter().enumerate() {
                assert_eq!(module_row.len(), code.rendered_width());
                for (column, module) in module_row.iter().enumerate() {
                    let x = column as isize - QUIET_ZONE as isize;
                    let y = row as isize - QUIET_ZONE as isize;
                    let dark = code.dark_or_quiet(x, y);
                    assert_eq!(*module, dark != inverted, "module ({x}, {y})");
                }
            }
            for line in rendered.lines() {
                assert!(line.chars().count() <= code.rendered_width());
            }
        }
    }

    #[test]
    fn ascii_rendering_keeps_one_line_per_module_row() {
        let code = encode_with_options(
            "linda",
            QrOptions {
                version: Some(1),
                ..QrOptions::default()
            },
        )
        .expect("encode");
        let rendered = code.render_ascii();
        let quiet = "  ".repeat(QUIET_ZONE);
        let lines = rendered.lines().collect::<Vec<_>>();
        assert_eq!(lines.len(), code.size + 2 * QUIET_ZONE);
        for (index, line) in lines.iter().enumerate() {
            if index < QUIET_ZONE || index >= QUIET_ZONE + code.size {
                assert!(line.is_empty(), "quiet line {index}");
                continue;
            }
            assert_eq!(
                format!("{quiet}{}{quiet}", code.row(index - QUIET_ZONE)),
                *line
            );
        }
    }

    #[test]
    fn loopback_urls_are_rewritten_for_other_devices() {
        let address = Some(std::net::Ipv4Addr::new(192, 168, 1, 20));
        assert_eq!(
            reachable_url("http://127.0.0.1:8080/actuator/health", address),
            "http://192.168.1.20:8080/actuator/health"
        );
        assert_eq!(
            reachable_url("http://0.0.0.0:3000", address),
            "http://192.168.1.20:3000"
        );
        assert_eq!(
            reachable_url("http://localhost:8787/", address),
            "http://192.168.1.20:8787/"
        );
        assert_eq!(
            reachable_url("http://[::1]:8787/", address),
            "http://192.168.1.20:8787/"
        );
        assert_eq!(
            reachable_url("https://[::1]", address),
            "https://192.168.1.20"
        );
        assert_eq!(
            reachable_url("http://user@127.0.0.1:8080/x", address),
            "http://192.168.1.20:8080/x"
        );
        assert_eq!(
            reachable_url("http://192.168.1.5:8080/", address),
            "http://192.168.1.5:8080/"
        );
        assert_eq!(
            reachable_url("http://127.0.0.1:8080", None),
            "http://127.0.0.1:8080"
        );
        assert_eq!(reachable_url("not a url", address), "not a url");
    }

    #[test]
    fn terminal_polarity_follows_the_background_colour() {
        assert!(prefers_inverted(Some("15;0")));
        assert!(prefers_inverted(Some("0;7")));
        assert!(prefers_inverted(Some("15;black")));
        assert!(!prefers_inverted(Some("0;15")));
        assert!(!prefers_inverted(Some("0;8")));
        assert!(!prefers_inverted(Some("default")));
        assert!(!prefers_inverted(Some("")));
        assert!(!prefers_inverted(None));
    }

    #[test]
    fn the_terminal_panel_labels_the_code_and_repeats_the_url() {
        let url = "http://192.168.1.20:8080";
        let panel = terminal_panel(url, QrOptions::default(), false, false).expect("panel");
        assert!(panel.starts_with("Scan to open on your phone:\n"));
        assert!(panel.ends_with("http://192.168.1.20:8080\n"));
        let code = encode(url).expect("encode");
        assert_eq!(panel.lines().count(), 1 + code.rendered_lines() + 1);
    }

    /// CRC-32 written again in the test: the file is checked, not trusted.
    fn test_crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for byte in data {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                let carry = crc & 1 == 1;
                crc >>= 1;
                if carry {
                    crc ^= 0xedb8_8320;
                }
            }
        }
        !crc
    }

    /// Adler-32 written again in the test.
    fn test_adler32(data: &[u8]) -> u32 {
        let mut low = 1u32;
        let mut high = 0u32;
        for byte in data {
            low = (low + u32::from(*byte)) % 65_521;
            high = (high + low) % 65_521;
        }
        (high << 16) | low
    }

    /// Walks the chunks of a PNG, checking every length and CRC.
    fn png_chunks(png: &[u8]) -> Vec<(String, Vec<u8>)> {
        assert_eq!(
            &png[..8],
            &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a],
            "PNG signature"
        );
        let mut chunks = Vec::new();
        let mut offset = 8;
        while offset < png.len() {
            let length = u32::from_be_bytes(png[offset..offset + 4].try_into().expect("length"));
            let kind = std::str::from_utf8(&png[offset + 4..offset + 8])
                .expect("chunk type")
                .to_owned();
            let data = png[offset + 8..offset + 8 + length as usize].to_vec();
            let stored = u32::from_be_bytes(
                png[offset + 8 + length as usize..offset + 12 + length as usize]
                    .try_into()
                    .expect("crc"),
            );
            assert_eq!(
                stored,
                test_crc32(&png[offset + 4..offset + 8 + length as usize]),
                "{kind}"
            );
            chunks.push((kind, data));
            offset += 12 + length as usize;
        }
        chunks
    }

    /// Reads a stored zlib stream back into the raw scanlines it frames.
    fn inflate_stored(zlib: &[u8]) -> Vec<u8> {
        assert_eq!(&zlib[..2], &[0x78, 0x01], "zlib header");
        let mut raw = Vec::new();
        let mut offset = 2;
        loop {
            let header = zlib[offset];
            assert_eq!(header & 0b110, 0, "only stored blocks are written");
            let length =
                u16::from_le_bytes(zlib[offset + 1..offset + 3].try_into().expect("len")) as usize;
            let complement =
                u16::from_le_bytes(zlib[offset + 3..offset + 5].try_into().expect("nlen"));
            assert_eq!(complement, !(length as u16), "NLEN complements LEN");
            raw.extend_from_slice(&zlib[offset + 5..offset + 5 + length]);
            offset += 5 + length;
            if header & 1 == 1 {
                break;
            }
        }
        let checksum = u32::from_be_bytes(zlib[offset..offset + 4].try_into().expect("adler"));
        assert_eq!(checksum, test_adler32(&raw), "adler-32");
        raw
    }

    /// Rebuilds the pixel matrix from a PNG this module wrote.
    fn png_pixels(png: &[u8]) -> (usize, usize, Vec<bool>) {
        let chunks = png_chunks(png);
        let header = &chunks[0].1;
        assert_eq!(chunks[0].0, "IHDR");
        let width = u32::from_be_bytes(header[..4].try_into().expect("width")) as usize;
        let height = u32::from_be_bytes(header[4..8].try_into().expect("height")) as usize;
        assert_eq!(header[8], 1, "bit depth");
        assert_eq!(header[9], 0, "greyscale");
        assert_eq!(
            &header[10..],
            &[0, 0, 0],
            "deflate, no filter, no interlace"
        );
        let mut compressed = Vec::new();
        for (kind, data) in &chunks[1..] {
            match kind.as_str() {
                "IDAT" => compressed.extend_from_slice(data),
                "IEND" => assert!(data.is_empty(), "IEND carries no data"),
                other => panic!("unexpected chunk {other}"),
            }
        }
        let raw = inflate_stored(&compressed);
        let bytes_per_row = width.div_ceil(8);
        assert_eq!(raw.len(), (bytes_per_row + 1) * height, "scanline count");
        let mut pixels = Vec::with_capacity(width * height);
        for row in raw.chunks(bytes_per_row + 1) {
            assert_eq!(row[0], 0, "filter type");
            for x in 0..width {
                let byte = row[1 + x / 8];
                pixels.push(byte & (1 << (7 - (x % 8))) != 0);
            }
        }
        (width, height, pixels)
    }

    #[test]
    fn the_png_round_trips_to_the_module_matrix() {
        let code = encode("http://192.168.1.20:8080").expect("encode");
        let png = code.to_png(3, false);
        let (width, height, pixels) = png_pixels(&png);

        let side = code.rendered_width() * 3;
        assert_eq!((width, height), (side, side));
        let pixel = |x: usize, y: usize| pixels[y * width + x];
        // Top-left quiet zone is light, and every module keeps its colour.
        assert!(
            pixel(0, 0) && pixel(side - 1, side - 1),
            "quiet zone is white"
        );
        // A 1-bit image is white where the bit is set, so a dark module is 0.
        for y in 0..code.size {
            for x in 0..code.size {
                let want_white = !code.is_dark(x, y);
                assert_eq!(
                    pixel((x + QUIET_ZONE) * 3, (y + QUIET_ZONE) * 3),
                    want_white,
                    "module ({x}, {y})"
                );
            }
        }
    }

    #[test]
    fn the_inverted_png_swaps_the_colours() {
        let code = encode("http://192.168.1.20:8080").expect("encode");
        let png = code.to_png(1, true);
        let (width, _, pixels) = png_pixels(&png);

        // The quiet zone is black now and a known dark module is white.
        assert!(!pixels[0], "quiet zone is black when inverted");
        assert_eq!(
            pixels[QUIET_ZONE * width + QUIET_ZONE],
            code.is_dark(0, 0),
            "a dark module is white when inverted"
        );
    }

    #[test]
    fn the_png_scales_with_the_module_size() {
        let code = encode("petclinic").expect("encode");
        for module_pixels in [1, 2, 10] {
            let png = code.to_png(module_pixels, false);
            let (width, _, _) = png_pixels(&png);
            assert_eq!(width, code.rendered_width() * module_pixels);
        }
        // A zero module size would be an invalid image, so it is read as one.
        let (width, _, _) = png_pixels(&code.to_png(0, false));
        assert_eq!(width, code.rendered_width());
    }

    #[test]
    fn the_svg_renderer_draws_every_dark_module_once() {
        let code = encode("http://192.168.1.20:8080").expect("encode");
        let svg = code.to_svg(4, false);

        let side = code.rendered_width() * 4;
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
        assert!(svg.contains(&format!("width=\"{side}\" height=\"{side}\"")));
        assert!(svg.contains(&format!("viewBox=\"0 0 {side} {side}\"")));
        assert!(svg.contains("role=\"img\""));
        assert!(svg.ends_with("</svg>"));
        // One `M…h4v4h-4z` subpath per dark module: the quiet zone adds no
        // geometry of its own, it is the background rectangle.
        assert_eq!(svg.matches("h4v4h-4z").count(), code.dark_modules());
        assert_eq!(svg.matches("<rect").count(), 1);
        assert!(svg.contains("fill=\"#ffffff\""));
        assert!(svg.contains("fill=\"#000000\""));
    }

    #[test]
    fn the_inverted_svg_swaps_the_colours() {
        let code = encode("http://192.168.1.20:8080").expect("encode");
        let normal = code.to_svg(8, false);
        let inverted = code.to_svg(8, true);

        let background_of = |svg: &str| {
            svg.split('>')
                .find(|chunk| chunk.starts_with("<rect"))
                .map(str::to_owned)
                .expect("background rectangle")
        };
        assert!(background_of(&normal).contains("fill=\"#ffffff\""));
        assert!(background_of(&inverted).contains("fill=\"#000000\""));
        // The same modules are drawn, only the colours change.
        assert_eq!(
            normal.matches("h8v8h-8z").count(),
            inverted.matches("h8v8h-8z").count()
        );
    }

    #[test]
    fn the_svg_carries_an_escaped_title() {
        let url = "http://192.168.1.20:8080/pets?a=1&b=2";
        let code = encode("http://192.168.1.20:8080").expect("encode");
        let plain = code.to_svg(4, false);
        let titled = code.to_svg_with_title(4, false, url);

        assert!(!plain.contains("<title>"));
        assert!(titled.contains("<title>http://192.168.1.20:8080/pets?a=1&amp;b=2</title>"));
        // Only the title changes: the geometry is the same.
        assert_eq!(
            titled.matches("h4v4h-4z").count(),
            plain.matches("h4v4h-4z").count()
        );
    }

    #[test]
    fn the_svg_scales_with_the_module_size() {
        let code = encode("hi").expect("encode");
        let small = code.to_svg(1, false);
        let large = code.to_svg(10, false);

        assert!(small.contains(&format!("width=\"{}\"", code.rendered_width())));
        assert!(large.contains(&format!("width=\"{}\"", code.rendered_width() * 10)));
    }

    #[test]
    fn the_ascii_panel_has_one_line_per_module_row() {
        let url = "http://192.168.1.20:8080";
        let panel = terminal_panel(url, QrOptions::default(), false, true).expect("panel");
        assert!(panel.ends_with("http://192.168.1.20:8080\n"));
        let code = encode(url).expect("encode");
        assert_eq!(panel.lines().count(), 1 + code.size + 2 * QUIET_ZONE + 1);
    }

    /// The margin is the standard's four modules, and the constant says so.
    ///
    /// The number is pinned on its own because a margin that is too narrow is
    /// invisible to this module: every test above reads the matrix back with the
    /// test's own reader, which finds the symbol at any margin. The two-module
    /// margin this once had passed all of them and failed third-party detectors
    /// instead (OpenCV refused a version-10 code at large module sizes), and
    /// ISO/IEC 18004 asks for four on every side.
    #[test]
    fn the_quiet_zone_is_the_four_modules_of_the_standard() {
        assert_eq!(QUIET_ZONE, 4, "ISO/IEC 18004 quiet zone");
        let code = encode("http://192.168.1.20:8080").expect("encode");
        // The margin is added on both sides, in modules and in pixels.
        assert_eq!(code.rendered_width(), code.size + 2 * QUIET_ZONE);
        let (width, height, _) = png_pixels(&code.to_png(3, false));
        assert_eq!(
            (width, height),
            (code.rendered_width() * 3, code.rendered_width() * 3)
        );
        let svg_side = code.rendered_width() * 3;
        assert!(code
            .to_svg(3, false)
            .contains(&format!("width=\"{svg_side}\" height=\"{svg_side}\"")));
    }

    /// Every rendering leaves the margin empty: the first and last dark module
    /// sit `QUIET_ZONE` modules away from the edge, in all three outputs.
    #[test]
    fn every_rendering_leaves_the_quiet_zone_empty() {
        let code = encode("http://192.168.1.20:8080").expect("encode");
        let size = code.size;
        let margin = QUIET_ZONE;

        // PNG, at four pixels per module: the dark pixels of the symbol start
        // and end exactly where the margin does.
        let module_pixels = 4;
        let png = code.to_png(module_pixels, false);
        let (width, height, pixels) = png_pixels(&png);
        assert_eq!(
            (width, height),
            (
                code.rendered_width() * module_pixels,
                code.rendered_width() * module_pixels
            )
        );
        let mut columns = [usize::MAX, 0];
        let mut rows = [usize::MAX, 0];
        for y in 0..height {
            for x in 0..width {
                // A 1-bit greyscale image is white where the bit is set.
                if !pixels[y * width + x] {
                    columns[0] = columns[0].min(x);
                    columns[1] = columns[1].max(x);
                    rows[0] = rows[0].min(y);
                    rows[1] = rows[1].max(y);
                }
            }
        }
        assert_eq!(
            columns,
            [margin * module_pixels, (margin + size) * module_pixels - 1],
            "horizontal margin in the PNG"
        );
        assert_eq!(
            rows,
            [margin * module_pixels, (margin + size) * module_pixels - 1],
            "vertical margin in the PNG"
        );

        // SVG: every subpath starts inside the margin, and the last one ends
        // within it.
        let svg = code.to_svg(module_pixels, false);
        let mut lefts = Vec::new();
        for subpath in svg.split('M').skip(1) {
            if let Some(end) = subpath.find(['h', 'v']) {
                let mut numbers = subpath[..end]
                    .split(' ')
                    .map(|number| number.parse::<usize>().expect("coordinate"));
                lefts.push(numbers.next().expect("x"));
            }
        }
        assert_eq!(
            lefts.len(),
            code.dark_modules(),
            "one subpath per dark module"
        );
        assert_eq!(
            (lefts.iter().min(), lefts.iter().max()),
            (
                Some(&(margin * module_pixels)),
                Some(&((margin + size - 1) * module_pixels))
            ),
            "horizontal margin in the SVG"
        );

        // Terminal: each matrix line keeps its indentation, and the two
        // rendering lines the top margin occupies are blank.
        let ascii = code.render_ascii();
        let indentation = "  ".repeat(margin);
        let matrix_lines: Vec<&str> = ascii.lines().filter(|line| !line.is_empty()).collect();
        assert_eq!(matrix_lines.len(), size);
        for line in matrix_lines {
            assert!(
                line.starts_with(&indentation) && line.ends_with(&indentation),
                "{line:?}"
            );
            assert_eq!(line.trim().len(), size);
        }
        let half_blocks = code.render(false);
        assert_eq!(half_blocks.lines().count(), code.rendered_lines());
        for line in half_blocks.lines() {
            assert!(
                line.is_empty() || line.starts_with(&" ".repeat(margin)),
                "{line:?}"
            );
        }
        assert!(
            half_blocks.lines().take(margin / 2).all(str::is_empty),
            "the top margin is drawn, not trimmed away"
        );
    }
}
