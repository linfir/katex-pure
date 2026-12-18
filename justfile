katex_version := "v0.19.1"

# Download the KaTeX release into vendor/katex
vendor:
    rm -rf vendor
    mkdir vendor
    curl -sSfL https://github.com/KaTeX/KaTeX/releases/download/{{katex_version}}/katex.tar.gz | tar xz -C vendor
