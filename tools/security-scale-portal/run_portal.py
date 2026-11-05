#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Cross-platform launcher (Windows 10, Linux & macOS) compiling with `-C opt-level=2`
and executing the Native Rust `Linda Security & Scalability Torture Lab` on `0.0.0.0:8088`.
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_OUT = Path(tempfile.gettempdir()) / "linda-offline-check"
OUT_DIR = Path(os.environ.get("LINDA_PORTAL_OUT", str(DEFAULT_OUT)))
EXE_SUFFIX = ".exe" if os.name == "nt" else ""
PORTAL_BIN = OUT_DIR / f"linda_security_scale_portal{EXE_SUFFIX}"


def proc_macro_filename(stem: str) -> str:
    if sys.platform == "win32":
        return f"{stem}.dll"
    if sys.platform == "darwin":
        return f"lib{stem}.dylib"
    return f"lib{stem}.so"


def find_rustc() -> str:
    sysroot_rustc = Path("/tmp/rust-sysroot/bin/rustc")
    if sysroot_rustc.is_file():
        return str(sysroot_rustc)
    return os.environ.get("RUSTC", "rustc")


def ensure_base_shims(rustc: str, env: dict[str, str]) -> Path:
    shim_dir = REPO_ROOT / "tools/offline-check"
    rlib_shims = [
        ("parking_lot", shim_dir / "shim_parking_lot.rs", OUT_DIR / "libparking_lot_shim.rlib"),
        ("tempfile", shim_dir / "shim_tempfile.rs", OUT_DIR / "libtempfile_shim.rlib"),
        ("toml", shim_dir / "shim_toml.rs", OUT_DIR / "libtoml_shim.rlib"),
        ("ctrlc", shim_dir / "shim_ctrlc.rs", OUT_DIR / "libctrlc_shim.rlib"),
        ("libc", shim_dir / "shim_libc.rs", OUT_DIR / "liblibc_shim.rlib"),
    ]
    for crate_name, src_path, out_path in rlib_shims:
        if not out_path.is_file():
            subprocess.run(
                [
                    rustc,
                    "--edition",
                    "2021",
                    "--crate-type",
                    "lib",
                    "--crate-name",
                    crate_name,
                    str(src_path),
                    "-o",
                    str(out_path),
                ],
                cwd=REPO_ROOT,
                env=env,
                check=True,
            )

    thiserror_dylib = OUT_DIR / proc_macro_filename("thiserror_shim")
    if not thiserror_dylib.is_file():
        subprocess.run(
            [
                rustc,
                "--edition",
                "2021",
                "--crate-type",
                "proc-macro",
                "--crate-name",
                "thiserror",
                str(shim_dir / "shim_thiserror.rs"),
                "-o",
                str(thiserror_dylib),
            ],
            cwd=REPO_ROOT,
            env=env,
            check=True,
        )
    return thiserror_dylib


def ensure_compiled() -> Path:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    rustc = find_rustc()
    env = os.environ.copy()
    if Path("/tmp/rust-sysroot/lib").is_dir():
        prev_ld = env.get("LD_LIBRARY_PATH", "")
        env["LD_LIBRARY_PATH"] = (
            f"/tmp/rust-sysroot/lib:{prev_ld}" if prev_ld else "/tmp/rust-sysroot/lib"
        )
    env["CARGO_MANIFEST_DIR"] = str(REPO_ROOT)

    thiserror_dylib = ensure_base_shims(rustc, env)

    core_shim = REPO_ROOT / "tools/offline-check/linda_core_shim.rs"
    core_rlib = OUT_DIR / "liblinda_core_shim.rlib"
    if not core_rlib.is_file():
        subprocess.run(
            [
                rustc,
                "--edition",
                "2021",
                "-C",
                "opt-level=2",
                "--crate-name",
                "linda_core",
                "--crate-type",
                "lib",
                str(core_shim),
                "-L",
                f"dependency={OUT_DIR}",
                "--extern",
                f"thiserror={thiserror_dylib}",
                "--extern",
                f"parking_lot={OUT_DIR / 'libparking_lot_shim.rlib'}",
                "--extern",
                f"tempfile={OUT_DIR / 'libtempfile_shim.rlib'}",
                "--extern",
                f"toml={OUT_DIR / 'libtoml_shim.rlib'}",
                "-o",
                str(core_rlib),
            ],
            cwd=REPO_ROOT,
            env=env,
            check=True,
        )

    autoconfig_src = REPO_ROOT / "tools/offline-check/autoconfigure_tests.rs"
    autoconfig_rlib = OUT_DIR / "libautoconfig_lib.rlib"
    if (
        not autoconfig_rlib.is_file()
        or autoconfig_rlib.stat().st_mtime < autoconfig_src.stat().st_mtime
    ):
        subprocess.run(
            [
                rustc,
                "--edition",
                "2021",
                "-C",
                "opt-level=2",
                "--crate-name",
                "autoconfig_lib",
                "--crate-type",
                "lib",
                str(autoconfig_src),
                "-L",
                f"dependency={OUT_DIR}",
                "--extern",
                f"linda_core={core_rlib}",
                "--extern",
                f"thiserror={thiserror_dylib}",
                "--extern",
                f"parking_lot={OUT_DIR / 'libparking_lot_shim.rlib'}",
                "--extern",
                f"tempfile={OUT_DIR / 'libtempfile_shim.rlib'}",
                "-A",
                "dead_code",
                "-o",
                str(autoconfig_rlib),
            ],
            cwd=REPO_ROOT,
            env=env,
            check=True,
        )

    server_src = REPO_ROOT / "tools/security-scale-portal/server.rs"
    latest_dep = max(
        server_src.stat().st_mtime,
        core_rlib.stat().st_mtime,
        autoconfig_rlib.stat().st_mtime,
    )
    if not PORTAL_BIN.is_file() or PORTAL_BIN.stat().st_mtime < latest_dep:
        subprocess.run(
            [
                rustc,
                "--edition",
                "2021",
                "-C",
                "opt-level=2",
                str(server_src),
                "-L",
                f"dependency={OUT_DIR}",
                "--extern",
                f"linda_core={core_rlib}",
                "--extern",
                f"autoconfig_lib={autoconfig_rlib}",
                "--extern",
                f"thiserror={thiserror_dylib}",
                "--extern",
                f"parking_lot={OUT_DIR / 'libparking_lot_shim.rlib'}",
                "--extern",
                f"tempfile={OUT_DIR / 'libtempfile_shim.rlib'}",
                "--extern",
                f"toml={OUT_DIR / 'libtoml_shim.rlib'}",
                "-A",
                "dead_code",
                "-o",
                str(PORTAL_BIN),
            ],
            cwd=REPO_ROOT,
            env=env,
            check=True,
        )
    return PORTAL_BIN


def main() -> int:
    parser = argparse.ArgumentParser(description="Linda Security & Scalability Torture Lab v2.0")
    parser.add_argument("--host", default="0.0.0.0")
    parser.add_argument("--port", type=int, default=8088)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()

    binary = ensure_compiled()
    if Path("/tmp/rust-sysroot/lib").is_dir():
        prev_ld = os.environ.get("LD_LIBRARY_PATH", "")
        os.environ["LD_LIBRARY_PATH"] = (
            f"/tmp/rust-sysroot/lib:{prev_ld}" if prev_ld else "/tmp/rust-sysroot/lib"
        )

    static_dir = REPO_ROOT / "tools/security-scale-portal/static"
    cmd = [
        str(binary),
        "--host",
        args.host,
        "--port",
        str(args.port),
        "--static-dir",
        str(static_dir),
    ]
    if args.self_test:
        cmd.append("--self-test")
    if os.name == "nt":
        return subprocess.call(cmd)
    os.execv(str(binary), cmd)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
