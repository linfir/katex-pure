katex_version := "v0.19.1"
katex_sha256 := "751e29ffb0c5bc184f08692a0aa905ff86a59ced07f635a27e72a7b7bc53036c"
katex_src_sha256 := "b9b3265088b0e913d518c04ca4f624ec453b55558466cd8dca4a1ff23e9a447f"
download_dir := "downloads"
katex_archive := download_dir / "katex-" + katex_version + ".tar.gz"
katex_src_archive := download_dir / "katex-src-" + katex_version + ".tar.gz"

# Download and extract both KaTeX archives into vendor/
vendor: katex-dist katex-src

# Download and extract the KaTeX release bundle into vendor/katex-dist, unless already there
katex-dist: (fetch katex_archive "https://github.com/KaTeX/KaTeX/releases/download/" + katex_version + "/katex.tar.gz" katex_sha256 "vendor/katex-dist")

# Download and extract the KaTeX sources into vendor/katex-src, unless already there
katex-src: (fetch katex_src_archive "https://github.com/KaTeX/KaTeX/archive/refs/tags/" + katex_version + ".tar.gz" katex_src_sha256 "vendor/katex-src")

# Download archive from url, check its hash, and extract it into dir, stamped with the version
[private]
fetch archive url sha256 dir:
    #!/usr/bin/env bash
    set -euo pipefail
    [ "$(cat {{dir}}/.version 2>/dev/null)" = "{{katex_version}}" ] && exit 0
    mkdir -p {{download_dir}}
    [ -f {{archive}} ] || curl -sSfL -o {{archive}} {{url}}
    echo "{{sha256}}  {{archive}}" | sha256sum -c --quiet -
    rm -rf {{dir}}
    mkdir -p {{dir}}
    tar xzf {{archive}} -C {{dir}} --strip-components=1
    echo "{{katex_version}}" > {{dir}}/.version

# Extract TeX inputs from vendor/katex-src into corpus/
corpus: katex-src tools-deps
    node tools/extract-corpus.mjs vendor/katex-src corpus

# Install the npm dependencies of tools/, unless already there
[private]
tools-deps:
    [ -d tools/node_modules ] || npm ci --prefix tools --silent

# Render corpus/ with real KaTeX into expected/, and time it
oracle: katex-dist
    node tools/render-oracle.mjs vendor/katex-dist corpus expected

# Generate the data tables of src/data/ from the KaTeX sources
data: katex-src
    node --disable-warning=MODULE_TYPELESS_PACKAGE_JSON tools/generate-data.mjs vendor/katex-src src/data
    cargo +nightly fmt

# Copy the style sheet and the fonts of KaTeX into assets/, listed in src/assets.rs
assets: katex-dist
    node tools/extract-assets.mjs vendor/katex-dist assets src/assets.rs
    cargo +nightly fmt

# Regenerate corpus/bee.jsonl from the formulas of bee's sites
corpus-bee:
    bee export-math corpus/bee.jsonl

# Compare our output with expected/, printing the first few diffs of each file (DIFFS=n, CORPUS=name)
test:
    cargo test --release -- --nocapture

# Same as test, but record the new pass counts in tests/pass-counts.json
test-update:
    UPDATE=1 cargo test --release -- --nocapture

# Time our renderer on corpus/, to compare with the timings of oracle
bench:
    cargo bench --bench corpus

# Compare our output with KaTeX's on random formulas, from a random seed unless given
fuzz count="20000" seed="": katex-dist
    cargo build --release --example render
    node tools/fuzz.mjs vendor/katex-dist target/release/examples/render {{count}} {{seed}}
