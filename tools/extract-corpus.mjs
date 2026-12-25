// Extract TeX inputs from the KaTeX sources into corpus/*.jsonl.
// Usage: node extract-corpus.mjs <katex-src-dir> <corpus-dir>
// Each line is {"id", "tex", "options"}; options only lists non-default keys.

import fs from "node:fs";
import path from "node:path";
import {load as loadYaml} from "js-yaml";

const [srcDir, outDir] = process.argv.slice(2);
if (!srcDir || !outDir) {
    console.error("usage: extract-corpus.mjs <katex-src-dir> <corpus-dir>");
    process.exit(2);
}

const seen = new Set();

function sortKeys(v) {
    if (v === null || typeof v !== "object") return v;
    return Object.fromEntries(Object.keys(v).sort().map(k => [k, sortKeys(v[k])]));
}

// Add a record unless an identical (tex, options) pair is already in the corpus.
// The output key is dropped: the oracle always renders HTML only.
function add(records, id, tex, options) {
    // A Rust &str cannot hold lone surrogates.
    if (!tex.isWellFormed()) return;
    const {output, ...rest} = options || {};
    options = sortKeys(rest);
    const key = JSON.stringify([tex, options]);
    if (seen.has(key)) return;
    seen.add(key);
    records.push({id, tex, options});
}

function write(name, records) {
    const lines = records.map(r => JSON.stringify(r) + "\n").join("");
    fs.writeFileSync(path.join(outDir, name), lines);
    console.log(`${name}: ${records.length}`);
}

// ---------- test/*-spec.ts ----------

// Minimal JS/TS tokenizer: enough to find string and template literals.
function tokenize(src) {
    const toks = [];
    let i = 0;
    let line = 1;
    // Template nesting: each entry counts open braces inside a ${...}.
    const tplStack = [];
    const regexAfter = new Set(["return", "typeof", "case", "do", "else", "in", "of", "new",
        "delete", "void", "throw", "yield", "await"]);

    const push = (t, v, extra) => toks.push({t, v, line, ...extra});
    const prevAllowsRegex = () => {
        const p = toks[toks.length - 1];
        if (!p) return true;
        if (p.t === "id") return regexAfter.has(p.v);
        if (p.t === "num" || p.t === "str" || p.t === "tpl" || p.t === "re") return false;
        return !(p.v === ")" || p.v === "]" || p.v === "}");
    };

    // Read a template chunk starting after ` or }; returns raw text and terminator.
    const readTemplate = () => {
        let raw = "";
        while (i < src.length) {
            const c = src[i];
            if (c === "\\") {
                raw += src.slice(i, i + 2);
                i += 2;
                continue;
            }
            if (c === "`") {
                i++;
                return {raw, end: "`"};
            }
            if (c === "$" && src[i + 1] === "{") {
                i += 2;
                return {raw, end: "${"};
            }
            if (c === "\n") line++;
            raw += c;
            i++;
        }
        throw new Error("unterminated template");
    };

    // Template parts accumulate into one token; interp marks a ${} inside.
    const startTemplate = (tok) => {
        const {raw, end} = readTemplate();
        tok.raw += raw;
        if (end === "${") {
            tok.interp = true;
            tplStack.push({tok, depth: 0});
        }
    };

    while (i < src.length) {
        const c = src[i];
        if (c === "\n") {
            line++;
            i++;
        } else if (/\s/.test(c)) {
            i++;
        } else if (c === "/" && src[i + 1] === "/") {
            while (i < src.length && src[i] !== "\n") i++;
        } else if (c === "/" && src[i + 1] === "*") {
            const end = src.indexOf("*/", i + 2);
            for (let j = i; j < end; j++) if (src[j] === "\n") line++;
            i = end + 2;
        } else if (c === "'" || c === "\"") {
            let j = i + 1;
            while (src[j] !== c) j += src[j] === "\\" ? 2 : 1;
            push("str", cook(src.slice(i + 1, j)));
            i = j + 1;
        } else if (c === "`") {
            i++;
            const tok = {t: "tpl", raw: "", interp: false, line};
            toks.push(tok);
            startTemplate(tok);
        } else if (c === "}" && tplStack.length && tplStack[tplStack.length - 1].depth === 0) {
            const {tok} = tplStack.pop();
            i++;
            startTemplate(tok);
        } else if (/[A-Za-z_$]/.test(c)) {
            let j = i;
            while (j < src.length && /[\w$]/.test(src[j])) j++;
            push("id", src.slice(i, j));
            i = j;
        } else if (/[0-9]/.test(c)) {
            let j = i;
            while (j < src.length && /[\w.]/.test(src[j])) j++;
            push("num", src.slice(i, j));
            i = j;
        } else if (c === "/" && prevAllowsRegex()) {
            let j = i + 1;
            let inClass = false;
            while (j < src.length && (inClass || src[j] !== "/")) {
                if (src[j] === "\\") j++;
                else if (src[j] === "[") inClass = true;
                else if (src[j] === "]") inClass = false;
                j++;
            }
            j++;
            while (j < src.length && /[a-z]/.test(src[j])) j++;
            push("re", src.slice(i, j));
            i = j;
        } else {
            if (tplStack.length) {
                const top = tplStack[tplStack.length - 1];
                if (c === "{") top.depth++;
                else if (c === "}") top.depth--;
            }
            push("punc", c);
            i++;
        }
    }
    return toks;
}

// Evaluate the escapes of a JS string literal body.
function cook(s) {
    let out = "";
    for (let i = 0; i < s.length; i++) {
        if (s[i] !== "\\") {
            out += s[i];
            continue;
        }
        const c = s[++i];
        const simple = {n: "\n", t: "\t", r: "\r", b: "\b", f: "\f", v: "\v", 0: "\0"};
        if (c in simple) {
            out += simple[c];
        } else if (c === "x") {
            out += String.fromCharCode(parseInt(s.slice(i + 1, i + 3), 16));
            i += 2;
        } else if (c === "u" && s[i + 1] === "{") {
            const end = s.indexOf("}", i);
            out += String.fromCodePoint(parseInt(s.slice(i + 2, end), 16));
            i = end;
        } else if (c === "u") {
            out += String.fromCharCode(parseInt(s.slice(i + 1, i + 5), 16));
            i += 4;
        } else if (c === "\n") {
            // Line continuation.
        } else {
            out += c;
        }
    }
    return out;
}

// The TeX string of a literal token, or null if it is not a plain literal.
function literal(tok, tagged) {
    if (!tok) return null;
    if (tok.t === "str") return tok.v;
    if (tok.t === "tpl" && !tok.interp) return tagged ? tok.raw : cook(tok.raw);
    return null;
}

// Functions and template tags whose first argument is a TeX input.
const INPUT_FUNCS = new Set(["expect", "r", "getBuilt", "getParsed", "getMathML", "getHTML",
    "toParseLike", "toBuildLike", "renderToString", "__renderToDomTree", "__renderToHTMLTree",
    "__parse", "parseTree"]);
const INPUT_TAGS = new Set([...INPUT_FUNCS, "raw"]);
// Position of the settings argument in each matcher.
const MATCHER_SETTINGS = {toParse: 0, toBuild: 0, toWarn: 0, toFailWithParseError: 1,
    toParseLike: 1, toBuildLike: 1};
const KNOWN_SETTINGS = {strictSettings: {strict: true}, nonstrictSettings: {strict: false},
    trustSettings: {trust: true}};

// Split the arguments of a call whose "(" is at toks[open].
// Returns [start, end) ranges and the index of the closing ")".
function callArgs(toks, open) {
    const args = [];
    let depth = 0;
    let start = open + 1;
    for (let k = open; k < toks.length; k++) {
        const v = toks[k].t === "punc" ? toks[k].v : null;
        if (v === "(" || v === "[" || v === "{") {
            depth++;
        } else if (v === ")" || v === "]" || v === "}") {
            depth--;
            if (depth === 0) {
                if (k > start) args.push([start, k]);
                return {args, close: k};
            }
        } else if (v === "," && depth === 1) {
            args.push([start, k]);
            start = k + 1;
        }
    }
    return {args, close: toks.length};
}

// Parse an object literal of plain values at toks[k] == "{"; null if not plain.
function objectLiteral(toks, k) {
    const isPunc = (j, v) => toks[j] && toks[j].t === "punc" && toks[j].v === v;
    const value = (j) => {
        const t = toks[j];
        if (!t) return null;
        if (isPunc(j, "{")) return objectAt(j);
        if (t.t === "str") return {v: t.v, next: j + 1};
        if (t.t === "tpl" && !t.interp) return {v: cook(t.raw), next: j + 1};
        if (t.t === "num") return {v: Number(t.v), next: j + 1};
        if (isPunc(j, "-") && toks[j + 1]?.t === "num") return {v: -Number(toks[j + 1].v), next: j + 2};
        if (t.t === "id" && (t.v === "true" || t.v === "false")) return {v: t.v === "true", next: j + 1};
        if (t.t === "id" && t.v === "Infinity") return null;
        return null;
    };
    const objectAt = (j) => {
        const obj = {};
        j++;
        while (!isPunc(j, "}")) {
            const kt = toks[j];
            if (!kt || (kt.t !== "id" && kt.t !== "str") || !isPunc(j + 1, ":")) return null;
            const val = value(j + 2);
            if (!val) return null;
            obj[kt.v] = val.v;
            j = val.next;
            if (isPunc(j, ",")) j++;
            else if (!isPunc(j, "}")) return null;
        }
        return {v: obj, next: j + 1};
    };
    const r = objectAt(k);
    return r ? r.v : null;
}

// Resolve a settings argument to options; {} when absent or not a plain literal.
function settingsAt(toks, range, named) {
    if (!range) return {};
    const [s, e] = range;
    const t = toks[s];
    if (e - s === 1 && t.t === "id") return named[t.v] || {};
    if (t.t === "id" && t.v === "new" && toks[s + 1]?.v === "Settings" && toks[s + 3]?.v === "{") {
        return objectLiteral(toks, s + 3) || {};
    }
    if (t.t === "punc" && t.v === "{") return objectLiteral(toks, s) || {};
    return {};
}

// Options for an expect subject ending at toks[end - 1], from the matcher that follows.
function matcherSettings(toks, end, named) {
    let k = end;
    if (toks[k]?.v !== ".") return {};
    k++;
    if (toks[k]?.v === "not" && toks[k + 1]?.v === ".") k += 2;
    const matcher = toks[k]?.v;
    if (!(matcher in MATCHER_SETTINGS)) return {};
    if (toks[k + 1]?.t === "tpl") {
        // toParseLike`...` takes no further arguments.
        return {};
    }
    if (toks[k + 1]?.v !== "(") return {};
    const {args} = callArgs(toks, k + 1);
    return settingsAt(toks, args[MATCHER_SETTINGS[matcher]], named);
}

function extractSpec(file, records) {
    const name = path.basename(file);
    const toks = tokenize(fs.readFileSync(file, "utf8"));

    // const NAME = new Settings({...}) and const NAME = "tex" declarations.
    const named = {...KNOWN_SETTINGS};
    const consts = new Map();
    for (let k = 0; k + 3 < toks.length; k++) {
        if (toks[k].t !== "id" || !["const", "let"].includes(toks[k].v)) continue;
        if (toks[k + 1].t !== "id" || toks[k + 2].v !== "=") continue;
        const id = toks[k + 1].v;
        if (toks[k + 3].v === "new" && toks[k + 4]?.v === "Settings" && toks[k + 6]?.v === "{") {
            const opts = objectLiteral(toks, k + 6);
            if (opts) named[id] = opts;
        } else {
            const tagged = toks[k + 3].t === "id" && toks[k + 4]?.t === "tpl" && INPUT_TAGS.has(toks[k + 3].v);
            const tex = tagged ? literal(toks[k + 4], true) : literal(toks[k + 3], false);
            if (tex !== null && (tagged || toks[k + 4]?.v === ";")) consts.set(id, tex);
        }
    }

    for (let k = 0; k < toks.length; k++) {
        const t = toks[k];
        const prev = toks[k - 1];
        const id = `${name}:${t.line}`;

        // tag`...`
        if (t.t === "tpl" && prev?.t === "id" && INPUT_TAGS.has(prev.v)) {
            const tex = literal(t, true);
            if (tex === null) continue;
            const opts = prev.v === "expect" ? matcherSettings(toks, k + 1, named) : {};
            add(records, id, tex, opts);
            continue;
        }

        // func("...") or func(NAME), with a literal or a const holding one.
        if (prev?.v === "(" && toks[k - 2]?.t === "id" && INPUT_FUNCS.has(toks[k - 2].v)) {
            let tex = null;
            let end = k + 1;
            if (t.t === "id" && consts.has(t.v)) {
                tex = consts.get(t.v);
            } else if (t.t === "id" && INPUT_TAGS.has(t.v) && toks[k + 1]?.t === "tpl") {
                tex = literal(toks[k + 1], true);
                end = k + 2;
            } else {
                tex = literal(t, false);
            }
            if (tex === null) continue;
            const func = toks[k - 2].v;
            const {args, close} = callArgs(toks, k - 1);
            if (args.length === 0 || args[0][1] !== end) continue;
            let opts = {};
            if (func === "expect") {
                opts = matcherSettings(toks, close + 1, named);
            } else if (!["r", "toParseLike", "toBuildLike"].includes(func)) {
                opts = settingsAt(toks, args[1], named);
            }
            add(records, id, tex, opts);
        }
    }
}

// ---------- test/screenshotter/ss_data.yaml ----------

// Options as test/screenshotter/test.html builds them.
function extractScreenshotter(file, records) {
    const data = loadYaml(fs.readFileSync(file, "utf8"));
    for (const [key, value] of Object.entries(data)) {
        const item = typeof value === "string" ? {tex: value} : value;
        const opts = {strict: false, trust: true};
        if (item.display) opts.displayMode = true;
        if (item.noThrow) opts.throwOnError = false;
        if (item.errorColor) opts.errorColor = item.errorColor;
        if (item.macros) opts.macros = item.macros;
        add(records, key, item.tex, opts);
    }
}

// ---------- docs/supported.md ----------

// Scan $...$ and $$...$$ like website/lib/remarkable-katex.js does.
// Inline code spans and backslash escapes outside math are skipped, as remarkable does.
function scanMath(text) {
    const out = [];
    let pos = 0;
    while (pos < text.length) {
        const c = text[pos];
        if (c === "\\" && pos + 1 < text.length) {
            pos += 2;
            continue;
        }
        if (c === "`") {
            let n = pos;
            while (text[n] === "`") n++;
            const fence = text.slice(pos, n);
            const end = text.indexOf(fence, n);
            pos = end < 0 ? n : end + fence.length;
            continue;
        }
        if (c !== "$") {
            pos++;
            continue;
        }
        const start = pos;
        while (text[pos] === "$") pos++;
        const marker = pos - start;
        if (marker > 2) continue;
        const spanStart = pos;
        let depth = 0;
        let found = false;
        while (pos < text.length) {
            const ch = text[pos];
            const escaped = pos > 0 && text[pos - 1] === "\\";
            if (ch === "{" && !escaped) {
                depth++;
            } else if (ch === "}" && !escaped) {
                depth--;
                if (depth < 0) break;
            } else if (ch === "$" && depth === 0) {
                let end = pos + 1;
                while (text[end] === "$") end++;
                if (end - pos === marker) {
                    const tex = text.slice(spanStart, pos).replace(/[ \n]+/g, " ").trim();
                    out.push({offset: start, tex, display: marker > 1});
                    pos = end;
                    found = true;
                    break;
                }
            }
            pos++;
        }
        if (!found) pos = spanStart;
    }
    return out;
}

// Options as website/lib/remarkable-katex.js renders them.
function extractSupported(file, records) {
    const lines = fs.readFileSync(file, "utf8").split("\n");
    let inFence = false;
    // Group lines into inline blocks: one per table cell, else one per paragraph.
    // Remarkable splits table rows on every "|" before inline parsing.
    const blocks = [];
    let current = null;
    lines.forEach((l, n) => {
        if (/^\s*```/.test(l)) {
            inFence = !inFence;
            current = null;
            return;
        }
        if (inFence || l.trim() === "") {
            current = null;
            return;
        }
        if (l.startsWith("|")) {
            for (const cell of l.replace(/^\||\|$/g, "").split("|")) {
                blocks.push({line: n + 1, text: cell});
            }
            current = null;
        } else if (!current) {
            current = {line: n + 1, text: l};
            blocks.push(current);
        } else {
            current.text += "\n" + l;
        }
    });
    for (const b of blocks) {
        for (const m of scanMath(b.text)) {
            if (m.tex === "") continue;
            const line = b.line + b.text.slice(0, m.offset).split("\n").length - 1;
            const opts = {throwOnError: false, trust: true, strict: false};
            if (m.display) opts.displayMode = true;
            add(records, `supported.md:${line}`, m.tex, opts);
        }
    }
}

fs.mkdirSync(outDir, {recursive: true});

const spec = [];
const testDir = path.join(srcDir, "test");
for (const f of fs.readdirSync(testDir).filter(f => f.endsWith("-spec.ts")).sort()) {
    extractSpec(path.join(testDir, f), spec);
}
write("spec.jsonl", spec);

const ss = [];
extractScreenshotter(path.join(testDir, "screenshotter", "ss_data.yaml"), ss);
write("screenshotter.jsonl", ss);

const supported = [];
extractSupported(path.join(srcDir, "docs", "supported.md"), supported);
write("supported.jsonl", supported);
