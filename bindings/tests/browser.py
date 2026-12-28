"""Run a local browser smoke test with a separate, temporary Chromium profile."""
import argparse
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import subprocess
import tempfile
from threading import Thread

ROOT = Path(__file__).resolve().parents[1] / "js"


class Handler(SimpleHTTPRequestHandler):
    extensions_map = {**SimpleHTTPRequestHandler.extensions_map, ".wasm": "application/wasm"}


def smoke(browser):
    with ThreadingHTTPServer(("127.0.0.1", 0), partial(Handler, directory=str(ROOT))) as server:
        Thread(target=server.serve_forever, daemon=True).start()
        try:
            with tempfile.TemporaryDirectory(prefix="asc-browser-", ignore_cleanup_errors=True) as profile:
                result = subprocess.run([
                    browser, "--headless", "--disable-background-networking", "--disable-sync",
                    "--no-first-run", "--no-default-browser-check", f"--user-data-dir={profile}",
                    "--virtual-time-budget=10000", "--dump-dom",
                    f"http://127.0.0.1:{server.server_port}/test/browser.html",
                ], stdout=subprocess.PIPE, timeout=60, check=True)
                if b'data-result="passed"' not in result.stdout:
                    raise RuntimeError("Browser did not confirm the expected local Wasm result")
        finally:
            server.shutdown()
    print("Browser Wasm smoke test passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("browser", nargs="?", default="google-chrome")
    smoke(parser.parse_args().browser)
