"""Test both locally built crate archives together before the library is published."""
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

from release_checks import archive, versions


def unpack(package, work):
    with tarfile.open(package) as tar:
        for entry in tar:
            output = (work / entry.name).resolve()
            if not entry.isfile() or not output.is_relative_to(work / package.stem):
                raise ValueError(f"Unexpected archive member in {package}")
            output.parent.mkdir(parents=True, exist_ok=True)
            with output.open("xb") as file:
                file.write(tar.extractfile(entry).read())
    return work / package.stem


def verify(directory):
    version = versions()
    work = Path(tempfile.mkdtemp(prefix="asc-crates-")).resolve()
    print(f"Testing archive contents in {work}", flush=True)
    lib, cli = [directory / f"{name}-{version}.crate" for name in ("agentstepcheck", "agentstepcheck-cli")]
    for package in (lib, cli):
        print(archive(package, version))
    library, binary = unpack(lib, work), unpack(cli, work)
    # Cargo normally resolves the CLI's dependency via crates.io. The patch only
    # affects the extracted test copy and points at the matching library archive.
    env = dict(os.environ, CARGO_TARGET_DIR=str(Path(os.getenv("CARGO_TARGET_DIR", "target")).resolve()))
    options = ["cargo", "test", "--quiet", "--all-features"]
    subprocess.run(options + ["--locked"], env=env, cwd=library, check=True)
    patch = f"patch.crates-io.agentstepcheck.path='{library.as_posix()}'"
    subprocess.run(options + ["--config", patch], env=env, cwd=binary, check=True)


if __name__ == "__main__":
    verify(Path(sys.argv[1]).resolve())
