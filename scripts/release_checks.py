"""Check release inputs and optional local archive contents without contacting registries."""
from hashlib import sha256
import json
from pathlib import Path
import re
import sys
import tarfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def versions():
    version = re.search(r'^version = "([^"]+)"', read("Cargo.toml"), re.M)[1]
    require(f'version = "{version}"' in read("bindings/Cargo.toml"), "binding version")
    require(f'version = "{version}"' in read("crates/agentstepcheck-cli/Cargo.toml"), "CLI dependency")
    for path in ["Cargo.lock", "bindings/Cargo.lock"]:
        matches = re.findall(r'name = "agentstepcheck(?:-cli|-bindings)?"\nversion = "([^"]+)"', read(path))
        require(matches == [version, version], path)
    package = json.loads(read("bindings/js/package.json"))
    lock = json.loads(read("bindings/js/package-lock.json"))
    require(package["version"] == lock["version"] == lock["packages"][""]["version"] == version, "npm version")
    require(f"## {version}" in read("CHANGELOG.md"), "changelog")
    for name in ("LICENSE-APACHE", "LICENSE-MIT"):
        for folder in ("crates/agentstepcheck", "crates/agentstepcheck-cli", "bindings"):
            require(read(name) == read(f"{folder}/{name}"), f"licence mismatch in {folder}")
    pin = re.search(r'wasm-bindgen = "=([^"]+)"', read("bindings/Cargo.toml"))[1]
    for workflow in ("ci.yml", "release-checks.yml"):
        require(f"wasm-bindgen-cli --version {pin} " in read(f".github/workflows/{workflow}"), workflow)
    return version


def check_schemas(names):
    expected = {p.name for p in (ROOT / "crates/agentstepcheck/schemas").glob("*.schema.json")}
    found = [Path(name).name for name in names if name.endswith(".schema.json")]
    require(len(found) == 8 and set(found) == expected, "packaged schema names")


def archive(path, version):
    require(f"-{version}" in path.name, f"version mismatch in {path.name}")
    if path.suffix == ".whl":
        with zipfile.ZipFile(path) as wheel:
            names = wheel.namelist()
            require("agentstepcheck/py.typed" in names and "agentstepcheck/_native.pyi" in names, "wheel types")
            require(any(n.startswith("agentstepcheck/_native") and n.endswith((".so", ".pyd")) for n in names), "wheel binary")
    else:
        with tarfile.open(path) as tar:
            names = tar.getnames()
            if path.suffix == ".tgz":
                for file in ("index.js", "index.d.ts", "pkg/engine.js", "pkg/engine_bg.wasm", "README.md"):
                    require(tar.getmember("package/" + file).size > 0, file)
                require(json.load(tar.extractfile("package/package.json"))["version"] == version, "npm archive")
            elif path.suffix == ".crate":
                require(any(n.endswith("/Cargo.toml") for n in names), "Cargo manifest")
                if path.name.startswith("agentstepcheck-" + version):
                    check_schemas(names)
            else:
                require(any(n.endswith("/pyproject.toml") for n in names), "sdist")
                check_schemas(names)
    for licence in ("LICENSE-APACHE", "LICENSE-MIT"):
        require(any(n.endswith("/" + licence) for n in names), f"{path.name} lacks {licence}")
    return f"{sha256(path.read_bytes()).hexdigest()}  {path.name}"


if __name__ == "__main__":
    release = versions()
    print(f"Versions, licences and Wasm pin agree for {release}")
    if len(sys.argv) > 1:
        directory = Path(sys.argv[1])
        files = sorted(p for p in directory.iterdir() if p.name.endswith((".whl", ".tgz", ".tar.gz", ".crate")))
        require(files, "no archives found")
        lines = [archive(p, release) for p in files]
        print(*lines, sep="\n")
        if "--write-checksums" in sys.argv:
            with (directory / "SHA256SUMS").open("x", encoding="utf-8", newline="\n") as out:
                out.write("\n".join(lines) + "\n")
