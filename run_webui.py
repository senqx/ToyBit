#!/usr/bin/env python3
"""Build and run the ToyBit node with its local web UI.

The Rust node remains the application backend. This launcher only handles
first-run wallet initialization, building, process lifecycle, and browser launch.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import signal
import subprocess
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent
DEFAULT_HOST = "127.0.0.1"
DEFAULT_PORT = 8000


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Build and launch the ToyBit web console.")
    parser.add_argument("--port", type=int, default=DEFAULT_PORT, help="HTTP/RPC port (default: 8000)")
    parser.add_argument("--data-dir", type=Path, default=ROOT / "data", help="Node data directory")
    parser.add_argument("--peers", default="", help="Comma-separated TCP gossip endpoints, e.g. 127.0.0.1:8001")
    parser.add_argument("--genesis-address", help="Reuse an existing network genesis address (required when joining an existing network with a fresh data directory)")
    parser.add_argument("--no-browser", action="store_true", help="Do not open a browser automatically")
    parser.add_argument("--debug", action="store_true", help="Build the debug binary instead of release")
    return parser.parse_args()


def run_checked(command: list[str], *, capture: bool = False) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        command,
        cwd=ROOT,
        check=True,
        text=True,
        stdout=subprocess.PIPE if capture else None,
        stderr=subprocess.PIPE if capture else None,
    )


def initialize_genesis_wallet(binary: Path, data_dir: Path, supplied_address: str | None) -> str | None:
    chain_file = data_dir / "chain.json"
    if chain_file.exists():
        return None
    if supplied_address is not None:
        if len(supplied_address) != 64 or any(char not in "0123456789abcdef" for char in supplied_address):
            raise RuntimeError("--genesis-address must be 64 lowercase hexadecimal characters")
        return supplied_address

    wallet_file = data_dir / "genesis-wallet.json"
    if wallet_file.exists():
        try:
            wallet = json.loads(wallet_file.read_text(encoding="utf-8"))
            address = wallet["address"]
            private_key = wallet["privateKey"]
            if len(address) == 64 and len(private_key) == 64:
                return address
        except (OSError, ValueError, KeyError, TypeError):
            raise RuntimeError(f"Existing genesis wallet file is invalid: {wallet_file}")

    result = run_checked([str(binary), "create-wallet", "--json"], capture=True)
    wallet = json.loads(result.stdout)
    address = wallet["address"]
    private_key = wallet["privateKey"]
    data_dir.mkdir(parents=True, exist_ok=True)

    # Keep the genesis key available for spending the initial allocation.
    # Restrict permissions on POSIX systems; Windows uses its normal ACLs.
    temporary = wallet_file.with_suffix(".tmp")
    temporary.write_text(json.dumps(wallet, indent=2) + "\n", encoding="utf-8")
    if os.name == "posix":
        temporary.chmod(0o600)
    temporary.replace(wallet_file)
    print("Created the one-time genesis wallet.")
    print(f"  Address:     {address}")
    print(f"  Private key: {wallet_file}")
    print("Keep this file secret. It controls the initial 1,000,000-unit allocation.")
    return address


def wait_for_http(port: int, process: subprocess.Popen[bytes], timeout: float = 15.0) -> bool:
    url = f"http://{DEFAULT_HOST}:{port}/"
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if process.poll() is not None:
            return False
        try:
            with urllib.request.urlopen(url, timeout=0.5) as response:
                return response.status == 200
        except (urllib.error.URLError, TimeoutError, OSError):
            time.sleep(0.2)
    return False


def main() -> int:
    args = parse_args()
    if not 1 <= args.port <= 65534:
        print("Error: --port must be between 1 and 65534 (the gossip listener uses port + 1).", file=sys.stderr)
        return 2

    cargo = shutil.which("cargo")
    if cargo is None:
        print("Error: Cargo was not found. Install the Rust toolchain, then rerun this script.", file=sys.stderr)
        return 2

    args.data_dir = args.data_dir.expanduser().resolve()
    args.data_dir.mkdir(parents=True, exist_ok=True)
    profile = "debug" if args.debug else "release"
    print(f"Building ToyBit ({profile})...")
    try:
        run_checked([cargo, "build"] + ([] if args.debug else ["--release"]))
    except subprocess.CalledProcessError as error:
        return error.returncode or 1

    binary = ROOT / "target" / profile / ("toybit.exe" if os.name == "nt" else "toybit")
    if not binary.is_file():
        print(f"Error: expected executable was not produced: {binary}", file=sys.stderr)
        return 1

    try:
        genesis_address = initialize_genesis_wallet(binary, args.data_dir, args.genesis_address)
    except (subprocess.CalledProcessError, RuntimeError, KeyError, ValueError, OSError) as error:
        print(f"Error initializing genesis wallet: {error}", file=sys.stderr)
        return 1

    command = [str(binary), "start-node", "--port", str(args.port), "--data-dir", str(args.data_dir)]
    if genesis_address:
        command += ["--genesis-address", genesis_address]
    if args.peers:
        command += ["--peers", args.peers]

    print(f"Starting node; web UI: http://{DEFAULT_HOST}:{args.port}/")
    process = subprocess.Popen(command, cwd=ROOT)
    try:
        if not wait_for_http(args.port, process):
            return process.poll() if process.poll() is not None else 1
        if not args.no_browser:
            try:
                import webbrowser
                webbrowser.open(f"http://{DEFAULT_HOST}:{args.port}/")
            except Exception as error:  # Browser launch is optional; the server remains usable.
                print(f"Could not open browser automatically: {error}", file=sys.stderr)
        print("ToyBit is running. Press Ctrl+C to stop the node.")
        return process.wait()
    except KeyboardInterrupt:
        print("\nStopping ToyBit...")
        if os.name == "nt":
            process.terminate()
        else:
            process.send_signal(signal.SIGTERM)
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
        return 0
    finally:
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()


if __name__ == "__main__":
    raise SystemExit(main())
