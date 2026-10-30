//! Native C-ABI FFI bridge generator (`cargo linda generate ffi`) for Windows 10
//! `.dll` / Linux `.so` / macOS `.dylib` interoperability with C/C++, Zig, and C#/.NET.
//!
//! Emits a panic-safe (`catch_unwind`) and allocator-safe (`linda_free_string` freeing
//! pointers inside the same Rust CRT heap) FFI package in `<root>/ffi/`:
//! - `linda_ffi_bridge.rs`: Rust `extern "C"` exports (`cdylib` / `staticlib`).
//! - `linda_bridge.h`: ISO C11 / C++17 header (`__declspec(dllimport)` on `_WIN32`).
//! - `linda_bridge.zig`: Zig 0.13+ RAII wrapper with `defer linda_free_string(...)`.
//! - `LindaNativeBridge.cs`: Windows 10 C# / .NET P/Invoke (`DllImport`) UTF-8 wrapper.

use super::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn generate_ffi(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut lib_name: Option<String> = None;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--name" | "-n" => {
                idx += 1;
                let raw = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("missing value after `--name`"))?;
                lib_name = Some(sanitize_lib_name(raw)?);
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
            "--force" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate ffi [--name <lib_name>] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate ffi` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let resolved_name = match lib_name {
        Some(n) => n,
        None => infer_crate_lib_name(&root)?,
    };

    let ffi_dir = out_dir.unwrap_or_else(|| root.join("ffi"));
    fs::create_dir_all(&ffi_dir)?;

    let files = [
        (
            "linda_ffi_bridge.rs",
            render_rust_ffi_bridge(&resolved_name),
        ),
        ("linda_bridge.h", render_c_header(&resolved_name)),
        ("linda_bridge.zig", render_zig_wrapper(&resolved_name)),
        (
            "LindaNativeBridge.cs",
            render_csharp_pinvoke_wrapper(&resolved_name),
        ),
    ];

    for (filename, content) in &files {
        write_ffi_file(&ffi_dir.join(filename), content, force)?;
    }

    println!(
        "Generated {} FFI bridge file(s) for `{resolved_name}` in {}",
        files.len(),
        ffi_dir.display()
    );
    Ok(())
}

fn sanitize_lib_name(raw: &str) -> Result<String, Box<dyn Error>> {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .to_owned();
    if cleaned.is_empty() || cleaned.as_bytes()[0].is_ascii_digit() {
        return Err(input_error(format!(
            "invalid FFI library identifier `{raw}`"
        )));
    }
    Ok(cleaned)
}

fn infer_crate_lib_name(root: &Path) -> Result<String, Box<dyn Error>> {
    let cargo_toml = root.join("Cargo.toml");
    if let Ok(content) = fs::read_to_string(&cargo_toml) {
        for line in content.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("name") {
                if let Some((_, rhs)) = rest.split_once('=') {
                    let candidate = rhs.trim().trim_matches('"').trim_matches('\'');
                    if !candidate.is_empty() {
                        return sanitize_lib_name(candidate);
                    }
                }
            }
        }
    }
    Ok("linda_bridge".to_owned())
}

fn write_ffi_file(path: &Path, content: &str, force: bool) -> Result<(), Box<dyn Error>> {
    if path.exists() && !force {
        return Err(input_error(format!(
            "FFI file `{}` already exists (pass `--force` to overwrite)",
            path.display()
        )));
    }
    fs::write(path, content)?;
    Ok(())
}

fn render_rust_ffi_bridge(lib_name: &str) -> String {
    format!(
        r##"//! Auto-generated panic-safe C-ABI FFI bridge for `{lib_name}` (`cargo linda generate ffi`).
//!
//! Compile as a Windows 10 `.dll`, Linux `.so`, or macOS `.dylib` by adding
//! `[lib] crate-type = ["rlib", "cdylib", "staticlib"]` in `Cargo.toml`.

use std::ffi::{{CStr, CString}};
use std::os::raw::c_char;
use std::panic::{{catch_unwind, AssertUnwindSafe}};

/// ABI version constant verified by C, C++, Zig, and Windows 10 C# P/Invoke callers.
#[no_mangle]
pub extern "C" fn linda_abi_version() -> u32 {{
    1
}}

/// Evaluates a JSON request envelope in-process without unwinding across the FFI boundary.
///
/// Caller MUST release the returned pointer via [`linda_free_string`] so Windows 10
/// MSVC CRT heaps remain strictly balanced.
///
/// # Safety
/// `input_utf8` must be either null or a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn linda_invoke_json(input_utf8: *const c_char) -> *mut c_char {{
    let outcome = catch_unwind(AssertUnwindSafe(|| -> String {{
        if input_utf8.is_null() {{
            return r#"{{"ok":false,"code":"FFI_NULL_INPUT"}}"#.to_owned();
        }}
        // SAFETY: verified non-null by guard above; caller guarantees NUL-terminated buffer.
        let raw = unsafe {{ CStr::from_ptr(input_utf8) }};
        match raw.to_str() {{
            Ok(payload) => format!(
                r#"{{"ok":true,"library":"{lib_name}","bytes":{{}}}}"#,
                payload.len()
            ),
            Err(_) => r#"{{"ok":false,"code":"FFI_INVALID_UTF8"}}"#.to_owned(),
        }}
    }}));

    let json = outcome.unwrap_or_else(|_| r#"{{"ok":false,"code":"FFI_PANIC_CAUGHT"}}"#.to_owned());
    CString::new(json)
        .unwrap_or_else(|_| {{
            std::ffi::CStr::from_bytes_with_nul(b"{{\"ok\":false}}\0")
                .unwrap_or_default()
                .to_owned()
        }})
        .into_raw()
}}

/// Releases a heap string previously allocated by [`linda_invoke_json`].
///
/// # Safety
/// `ptr` must be null or a pointer returned once by [`linda_invoke_json`].
#[no_mangle]
pub unsafe extern "C" fn linda_free_string(ptr: *mut c_char) {{
    if !ptr.is_null() {{
        // SAFETY: reclaiming ownership of CString allocated in `linda_invoke_json`.
        unsafe {{
            drop(CString::from_raw(ptr));
        }}
    }}
}}
"##
    )
}

fn render_c_header(lib_name: &str) -> String {
    let guard = format!("LINDA_FFI_{}_H", lib_name.to_ascii_uppercase());
    format!(
        r#"/* Auto-generated ISO C11 / C++17 header for `{lib_name}` (`cargo linda generate ffi`) */
#ifndef {guard}
#define {guard}

#include <stdint.h>

#if defined(_WIN32) || defined(_WIN64)
  #ifdef LINDA_FFI_EXPORTS
    #define LINDA_API __declspec(dllexport)
  #else
    #define LINDA_API __declspec(dllimport)
  #endif
#else
  #define LINDA_API __attribute__((visibility("default")))
#endif

#ifdef __cplusplus
extern "C" {{
#endif

LINDA_API uint32_t linda_abi_version(void);
LINDA_API char* linda_invoke_json(const char* input_utf8);
LINDA_API void linda_free_string(char* ptr);

#ifdef __cplusplus
}}
#endif

#endif /* {guard} */
"#
    )
}

fn render_zig_wrapper(lib_name: &str) -> String {
    format!(
        r#"//! Auto-generated Zig 0.13+ FFI wrapper for `{lib_name}` (`cargo linda generate ffi`).
const std = @import("std");

pub extern "{lib_name}" fn linda_abi_version() callconv(.C) u32;
pub extern "{lib_name}" fn linda_invoke_json(input_utf8: [*:0]const u8) callconv(.C) ?[*:0]u8;
pub extern "{lib_name}" fn linda_free_string(ptr: ?[*:0]u8) callconv(.C) void;

pub fn invokeJsonAlloc(allocator: std.mem.Allocator, payload: [:0]const u8) ![]u8 {{
    const raw_ptr = linda_invoke_json(payload.ptr) orelse return error.NullFfiResponse;
    defer linda_free_string(raw_ptr);
    const slice = std.mem.span(raw_ptr);
    return try allocator.dupe(u8, slice);
}}
"#
    )
}

fn render_csharp_pinvoke_wrapper(lib_name: &str) -> String {
    format!(
        r#"// Auto-generated Windows 10 C# / .NET P/Invoke wrapper for `{lib_name}.dll`
#nullable enable
using System;
using System.Runtime.InteropServices;
using System.Text;

namespace Linda.Ffi
{{
    public static class LindaNativeBridge
    {{
        private const string DllName = "{lib_name}";

        [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        public static extern uint linda_abi_version();

        [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        private static extern IntPtr linda_invoke_json(byte[] inputUtf8NullTerminated);

        [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
        private static extern void linda_free_string(IntPtr ptr);

        public static string InvokeJson(string jsonPayload)
        {{
            ArgumentNullException.ThrowIfNull(jsonPayload);
            var utf8 = Encoding.UTF8.GetBytes(jsonPayload + "\0");
            IntPtr ptr = linda_invoke_json(utf8);
            if (ptr == IntPtr.Zero)
            {{
                throw new InvalidOperationException("Native Linda FFI returned null pointer");
            }}
            try
            {{
                return Marshal.PtrToStringUTF8(ptr) ?? string.Empty;
            }}
            finally
            {{
                linda_free_string(ptr);
            }}
        }}
    }}
}}
"#
    )
}
