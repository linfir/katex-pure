katex_version := "v0.19.1"
katex_sha256 := "751e29ffb0c5bc184f08692a0aa905ff86a59ced07f635a27e72a7b7bc53036c"
katex_src_sha256 := "b9b3265088b0e913d518c04ca4f624ec453b55558466cd8dca4a1ff23e9a447f"
download_dir := "downloads"
katex_archive := download_dir / "katex-" + katex_version + ".tar.gz"
katex_src_archive := download_dir / "katex-src-" + katex_version + ".tar.gz"

# Download the KaTeX release bundle into vendor/katex and its sources into vendor/katex-src
vendor:
    mkdir -p {{download_dir}}
    [ -f {{katex_archive}} ] || curl -sSfL -o {{katex_archive}} https://github.com/KaTeX/KaTeX/releases/download/{{katex_version}}/katex.tar.gz
    [ -f {{katex_src_archive}} ] || curl -sSfL -o {{katex_src_archive}} https://github.com/KaTeX/KaTeX/archive/refs/tags/{{katex_version}}.tar.gz
    echo "{{katex_sha256}}  {{katex_archive}}" | sha256sum -c -
    echo "{{katex_src_sha256}}  {{katex_src_archive}}" | sha256sum -c -
    rm -rf vendor
    mkdir -p vendor/katex-src
    tar xzf {{katex_archive}} -C vendor
    tar xzf {{katex_src_archive}} -C vendor/katex-src --strip-components=1

# Extract TeX inputs from vendor/katex-src into corpus/
corpus:
    [ -d tools/node_modules ] || npm ci --prefix tools --silent
    node tools/extract-corpus.mjs vendor/katex-src corpus

# Render corpus/ with real KaTeX into expected/, and time it
oracle:
    node tools/render-oracle.mjs vendor/katex corpus expected

# Regenerate corpus/bee.jsonl from the formulas of bee's sites
corpus-bee:
    bee export-math corpus/bee.jsonl
