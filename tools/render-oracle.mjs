// Render corpus/*.jsonl with real KaTeX into expected/*.jsonl, line by line.
// Usage: node render-oracle.mjs <katex-dir> <corpus-dir> <expected-dir>
// Each line is {"html"} or {"error"}, plus "warnings" when KaTeX warned.

import fs from "node:fs";
import path from "node:path";
import {pathToFileURL} from "node:url";

const [katexDir, corpusDir, outDir] = process.argv.slice(2);
if (!katexDir || !corpusDir || !outDir) {
    console.error("usage: render-oracle.mjs <katex-dir> <corpus-dir> <expected-dir>");
    process.exit(2);
}

const katex = (await import(pathToFileURL(path.resolve(katexDir, "katex.mjs")))).default;

// Options are cloned per call, since KaTeX mutates the macros object.
// \message and \errmessage output is dropped, as katex-pure drops them.
function render({tex, options}) {
    const warnings = [];
    const {warn, log, error} = console;
    console.warn = (...args) => warnings.push(args.join(" "));
    console.log = console.error = () => {};
    let result;
    try {
        result = {html: katex.renderToString(tex, {...structuredClone(options), output: "html"})};
    } catch (e) {
        result = {error: String(e)};
    } finally {
        Object.assign(console, {warn, log, error});
    }
    if (warnings.length) result.warnings = warnings;
    return result;
}

fs.mkdirSync(outDir, {recursive: true});
const names = fs.readdirSync(corpusDir).filter(n => n.endsWith(".jsonl")).sort();
for (const name of names) {
    const cases = fs.readFileSync(path.join(corpusDir, name), "utf8")
        .split("\n").filter(l => l).map(l => JSON.parse(l));
    const results = cases.map(render);
    fs.writeFileSync(path.join(outDir, name), results.map(r => JSON.stringify(r) + "\n").join(""));

    // Time a second, warmed-up pass, without the warning capture.
    const {warn, log, error} = console;
    console.warn = console.log = console.error = () => {};
    const start = process.hrtime.bigint();
    for (const {tex, options} of cases) {
        try {
            katex.renderToString(tex, {...structuredClone(options), output: "html"});
        } catch {}
    }
    const ms = Number(process.hrtime.bigint() - start) / 1e6;
    Object.assign(console, {warn, log, error});

    const errors = results.filter(r => "error" in r).length;
    const us = (ms * 1000 / cases.length).toFixed(1);
    console.log(`${name}: ${cases.length} cases, ${errors} errors, ${ms.toFixed(0)} ms (${us} us/case)`);
}
