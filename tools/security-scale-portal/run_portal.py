#!/usr/bin/env python3
"""Launcher compiling (with -C opt-level=2) and executing the Native Rust
Linda Security & Scalability Torture Lab on 0.0.0.0:8088.
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
OUT_DIR = Path(os.environ.get("LINDA_PORTAL_OUT", "/tmp/linda-offline-check"))
PORTAL_BIN = OUT_DIR / "linda_security_scale_portal"


def find_rustc() -> str:
    sysroot_rustc = Path("/tmp/rust-sysroot/bin/rustc")
    if sysroot_rustc.is_file():
        return str(sysroot_rustc)
    return os.environ.get("RUSTC", "rustc")


def ensure_compiled() -> Path:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    rustc = find_rustc()
    env = os.environ.copy()
    if Path("/tmp/rust-sysroot/lib").is_dir():
        prev_ld = env.get("LD_LIBRARY_PATH", "")
        env["LD_LIBRARY_PATH"] = f"/tmp/rust-sysroot/lib:{prev_ld}" if prev_ld else "/tmp/rust-sysroot/lib"
    env["CARGO_MANIFEST_DIR"] = str(REPO_ROOT)

    core_shim = REPO_ROOT / "tools/offline-check/linda_core_shim.rs"
    core_rlib = OUT_DIR / "liblinda_core_shim.rlib"
    if not core_rlib.is_file():
        subprocess.run(
            [
                rustc,
                "--edition",
                "2021",
                "--crate-name",
                "linda_core",
                "--crate-type",
                "lib",
                str(core_shim),
                "-L",
                f"dependency={OUT_DIR}",
                "--extern",
                f"thiserror={OUT_DIR / 'libthiserror_shim.so'}",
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
    if not autoconfig_rlib.is_file() or autoconfig_rlib.stat().st_mtime < autoconfig_src.stat().st_mtime:
        subprocess.run(
            [
                rustc,
                "--edition",
                "2021",
                "--crate-name",
                "autoconfig_lib",
                "--crate-type",
                "lib",
                str(autoconfig_src),
                "-L",
                f"dependency={OUT_DIR}",
                "--extern",
                f"thiserror={OUT_DIR / 'libthiserror_shim.so'}",
                "--extern",
                f"parking_lot={OUT_DIR / 'libparking_lot_shim.rlib'}",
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
    latest_dep = max(server_src.stat().st_mtime, core_rlib.stat().st_mtime, autoconfig_rlib.stat().st_mtime)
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
                f"thiserror={OUT_DIR / 'libthiserror_shim.so'}",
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
    parser = argparse.ArgumentParser(description="Linda Security & Scalability Torture Lab")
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
    os.execv(str(binary), cmd)


if __name__ == "__main__":
    raise SystemExit(main())
