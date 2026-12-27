import { execFileSync } from "node:child_process";
import { copyFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { resolve } from "node:path";

const cwd = fileURLToPath(new URL(".", import.meta.url));
const target = resolve(cwd, "../target");
const run = (tool, args) => execFileSync(tool, args, { cwd, stdio: "inherit" });

run("cargo", [
  "build", "--release", "--locked", "--manifest-path", "../Cargo.toml",
  "--target-dir", target, "--target", "wasm32-unknown-unknown",
]);
run("wasm-bindgen", [
  "--target", "web", "--out-dir", "pkg", "--out-name", "engine",
  resolve(target, "wasm32-unknown-unknown/release/_native.wasm"),
]);
for (const name of ["LICENSE-MIT", "LICENSE-APACHE"]) {
  copyFileSync(resolve(cwd, "..", name), resolve(cwd, "pkg", name));
}
