"""Validate the exact GitHub release assets before handing them to publisher jobs."""
from email.parser import BytesHeaderParser
from hashlib import sha256
import json
from pathlib import Path
import re
import sys
import tarfile
import zipfile

from release_checks import archive, require, versions


def verify_identity(path, version):
    package = f"agentstepcheck-{version}"
    if path.suffix == ".whl":
        with zipfile.ZipFile(path) as wheel:
            data = wheel.read(f"{package}.dist-info/METADATA")
    elif path.name.endswith(".tar.gz"):
        with tarfile.open(path) as source:
            data = source.extractfile(f"{package}/PKG-INFO").read()
    elif path.suffix == ".tgz":
        with tarfile.open(path) as tar:
            metadata = json.load(tar.extractfile("package/package.json"))
            require(metadata["name"] == "agentstepcheck" and metadata["version"] == version, "npm identity")
            require(metadata["repository"]["url"] == "git+https://github.com/SudathTennakoon/agentstepcheck.git",
                    "npm repository must match the trusted publisher")
            require("publishConfig" not in metadata, "unexpected npm publishConfig")
        return
    else:
        return  # Rust packages are checked but never published by this workflow.
    headers = BytesHeaderParser().parsebytes(data)
    require(headers.get_all("Name") == ["agentstepcheck"] and headers.get_all("Version") == [version],
            f"unexpected package identity in {path.name}")


def verify(directory, expected_digest, version):
    manifest = directory / "SHA256SUMS"
    require(sha256(manifest.read_bytes()).hexdigest() == expected_digest.lower(), "unapproved SHA256SUMS")
    package = f"agentstepcheck-{version}"
    expected = {f"{package}.crate", f"agentstepcheck-cli-{version}.crate", f"{package}.tar.gz", f"{package}.tgz"}
    wheels = list(directory.glob("*.whl"))
    require(len(wheels) == 5, "expected five platform wheels")
    platforms = set()
    for path in wheels:
        match = re.fullmatch(re.escape(package) + r"-cp310-abi3-([A-Za-z0-9._]+)\.whl", path.name)
        require(match, path.name)
        platforms.add(match[1])
        expected.add(path.name)
    for pattern in ("win_amd64", "macosx_*_arm64", "macosx_*_x86_64", "manylinux*_aarch64", "manylinux*_x86_64"):
        require(any(Path(platform).match(pattern) for platform in platforms), f"missing platform {pattern}")
    files = sorted(p for p in directory.iterdir() if p != manifest)
    require({p.name for p in files} == expected, "unexpected release file set")
    require(all(p.is_file() and not p.is_symlink() for p in [manifest, *files]), "expected regular files")
    # Authenticate every file before parsing any archive or passing it to a publisher.
    lines = [f"{sha256(p.read_bytes()).hexdigest()}  {p.name}" for p in files]
    require(manifest.read_text(encoding="utf-8").splitlines() == lines, "release digest mismatch")
    for path in files:
        verify_identity(path, version)
        print(archive(path, version))


if __name__ == "__main__":
    verify(Path(sys.argv[1]), sys.argv[2], versions())
