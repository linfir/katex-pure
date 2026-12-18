katex_version := "v0.19.1"
katex_sha256 := "751e29ffb0c5bc184f08692a0aa905ff86a59ced07f635a27e72a7b7bc53036c"
download_dir := "downloads"
katex_archive := download_dir / "katex-" + katex_version + ".tar.gz"

# Download the KaTeX release into vendor/katex
vendor:
    mkdir -p {{download_dir}}
    [ -f {{katex_archive}} ] || curl -sSfL -o {{katex_archive}} https://github.com/KaTeX/KaTeX/releases/download/{{katex_version}}/katex.tar.gz
    echo "{{katex_sha256}}  {{katex_archive}}" | sha256sum -c -
    rm -rf vendor
    mkdir vendor
    tar xzf {{katex_archive}} -C vendor
