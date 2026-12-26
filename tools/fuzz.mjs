// Compare katex-pure with real KaTeX on random formulas.
// Usage: node fuzz.mjs <katex-dir> <renderer> [count] [seed]
// The renderer is the program of examples/render.rs.
// Prints the shortest differences, and fails if there are any.

import {spawnSync} from "node:child_process";
import path from "node:path";
import {pathToFileURL} from "node:url";

const [katexDir, renderer, countArg, seedArg] = process.argv.slice(2);
if (!katexDir || !renderer) {
    console.error("usage: fuzz.mjs <katex-dir> <renderer> [count] [seed]");
    process.exit(2);
}
const count = Number(countArg || 20000);
const seed = Number(seedArg || Math.floor(Math.random() * 1e9));
if (!Number.isInteger(count) || count <= 0 || !Number.isInteger(seed)) {
    console.error("count and seed must be integers");
    process.exit(2);
}
const katex = (await import(pathToFileURL(path.resolve(katexDir, "katex.mjs")))).default;

const BATCH = 5000;
const MAX_DIFFS = 10;
const MAX_DEPTH = 3;

// Random generator with a seed: mulberry32.
let state = seed | 0;
function random() {
    state = (state + 0x6D2B79F5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
}

const integer = n => Math.floor(random() * n);
const pick = list => list[integer(list.length)];
const chance = p => random() < p;
const words = s => s.trim().split(/\s+/);

// Vocabulary. Spaces separate words, so commands that contain one are added apart.

const ATOMS = [..."abxfAZ012+-=<,;!()[]|/:'~*.\u00e9\u2211\u4e2d\u03b1\u{1d400}\u{1d7d9}", "\\ ", ...words(String.raw`
    \alpha \Gamma \varepsilon \infty \cdot \le \to \int \oint \iint \oiint \oiiint \sum \prod
    \bigcup \lim \sin \max \det \smallint \langle \rangle \, \; \! \: \quad \qquad \nobreak
    \allowbreak \ldots \cdots \dots \partial \nabla \hbar \mid \| \vdots \ddots \{ \} \prime \neq
    \notin \TeX \LaTeX \KaTeX \& \% \$ \# \_ \boxdot \Box \ne \bmod \surd \char"41 \iff \implies
    \degree \colon \copyright \pounds \therefore \coloneqq \varinjlim \R`)];

const UNARY = words(String.raw`
    \hat \vec \bar \dot \ddot \tilde \breve \check \grave \acute \mathring \widehat \widetilde
    \widecheck \overline \underline \overbrace \underbrace \overbracket \underbracket
    \overrightarrow \overleftarrow \overleftrightarrow \Overrightarrow \overgroup \undergroup
    \overleftharpoon \overlinesegment \utilde \underleftarrow \underlinesegment
    \boxed \fbox \cancel \bcancel \xcancel \sout \phase \angl \sqrt \sqrt[3] \sqrt[ab]
    \mathbf \mathrm \mathbb \mathcal \mathfrak \mathsf \mathtt \mathit \mathnormal \mathscr
    \boldsymbol \bm \pmb \text \textbf \textit \textmd \textup \texttt \textsf \textrm \emph
    \mathop \mathbin \mathrel \mathopen \mathclose \mathpunct \mathinner \mathord
    \mathllap \mathrlap \mathclap \llap \rlap \clap \smash \smash[b] \smash[t] \phantom \hphantom
    \vphantom \operatorname \operatorname* \xrightarrow \xleftarrow[y] \xLeftrightarrow
    \xmapsto[ab] \xrightleftharpoons \xlongequal \xhookrightarrow \xtofrom \xleftequilibrium
    \raisebox{0.3em} \textcolor{red} \textcolor{#0f0} \colorbox{red} \fcolorbox{red}{blue}
    \vcenter \hbox \not \substack \href{u} \url \htmlClass{k} \htmlId{i} \htmlStyle{color:red}
    \htmlData{a=b} \pod \pmod \^ \' \" \c \textcircled \reflectbox \ket \braket \set
    \displaystyle \begingroup\endgroup`);

const BINARY = words(String.raw`
    \frac \binom \tfrac \dfrac \cfrac \dbinom \overset \underset \stackrel
    \genfrac(]{0pt}{0} \genfrac\{\}{2pt}{} \genfrac<.{}{3}`);

const INFIX = words(String.raw`\over \choose \atop \brace \brack \above{2pt}`);

const SWITCHES = words(String.raw`
    \tiny \scriptsize \small \large \Huge \displaystyle \textstyle \scriptstyle
    \scriptscriptstyle \color{blue} \rm \bf \it \sf \tt \cal`);

const DELIMITERS = words(String.raw`
    ( ) [ ] \{ \} | \| . / < > \langle \rangle \lfloor \rceil \lceil \rfloor \uparrow \Downarrow
    \Updownarrow \lgroup \rgroup \lmoustache \rmoustache \backslash \vert \lVert`);

const BIG = words(String.raw`\big \Big \bigg \Bigg \bigl \Bigl \biggm \Biggr`);

const MATRICES = words("matrix pmatrix bmatrix Bmatrix vmatrix Vmatrix smallmatrix pmatrix*");
const ENVIRONMENTS = [...MATRICES, ...words(`
    array array darray subarray cases dcases rcases aligned alignedat gathered split align align*
    gather gather* equation alignat`)];
const ARGUMENTS = {
    array: ["{lc}", "{c|r}", "{|l||c:r|}", "{cc|}", "{c}"],
    darray: ["{lc}", "{r|l}"],
    subarray: ["{l}", "{c}"],
    alignedat: ["{2}"],
    alignat: ["{2}"],
};

const OTHERS = [
    String.raw`\kern1em`, String.raw`\mkern-3mu`, String.raw`\hspace{2mu}`, String.raw`\hskip5pt`,
    String.raw`\rule[1pt]{2em}{1ex}`, String.raw`\rule{30em}{0.1em}`, String.raw`\verb|a b~|`,
    String.raw`\verb*!x y!`, "\\\\", "\\\\[1em]", String.raw`\newline`,
    String.raw`\mathchoice{a}{b}{c}{d}`, String.raw`\tag{1}`, String.raw`\tag*{x}`,
    String.raw`\includegraphics[height=1em,totalheight=2em,width=3em,alt=x]{u}`,
    String.raw`\def\foo#1{#1^#1}`, String.raw`\newcommand\foo[1][z]{(#1)}`, String.raw`\let\foo=+`,
    String.raw`\begin{CD}A@>a>b>B\\@VcVV@AAdA\\C@=D\end{CD}`,
    String.raw`\begin{CD}A@<<x<B@.C\\@|@.@VVV\\D@>>>E@>>>F\end{CD}`,
    String.raw`\text{\ss\aa\i}`, String.raw`\foo`, "%c\n", "\n", "  ",
];

function sequence(depth, max = 3) {
    return Array.from({length: 1 + integer(max)}, () => formula(depth)).join(chance(0.8) ? " " : "");
}

const braced = (depth, max) => `{${sequence(depth, max)}}`;

function scripts(depth) {
    const base = pick([
        () => pick(ATOMS),
        () => braced(depth),
        () => pick(UNARY) + braced(depth, 1),
        () => pick(words(String.raw`\sum \int \oiint \lim \operatorname*{ab} \mathop{x}`)) +
            pick(["", "\\limits", "\\nolimits"]),
    ])();
    return base + pick([
        () => `_${braced(depth)}`,
        () => `^${braced(depth)}`,
        () => `_${braced(depth)}^${braced(depth)}`,
        () => `'^${braced(depth)}`,
    ])();
}

function environment(depth) {
    const name = pick(ENVIRONMENTS);
    const hasLines = name in ARGUMENTS || MATRICES.includes(name);
    const line = () => hasLines && chance(0.2) ? pick(["\\hline ", "\\hdashline ", "\\hline\\hline "]) : "";
    const row = () => line() +
        Array.from({length: 1 + integer(3)}, () => sequence(depth, 2)).join("&") +
        (name.startsWith("align") && chance(0.2) ? pick(["\\tag{t}", "\\notag "]) : "");
    const end = pick(["\\\\", "\\\\[1em]", "\\\\[-0.5em]", "\\cr "]);
    const rows = Array.from({length: 1 + integer(3)}, row).join(end) + (chance(0.2) ? end + line() : "");
    const stretch = chance(0.1) ? "\\def\\arraystretch{1.5}" : "";
    return `${stretch}\\begin{${name}}${pick(ARGUMENTS[name] ?? [""])}${rows}\\end{${name}}`;
}

const SHAPES = [
    [30, () => pick(ATOMS)],
    [20, d => pick(UNARY) + braced(d)],
    [14, scripts],
    [8, d => pick(BINARY) + braced(d) + braced(d)],
    [2, d => `{${sequence(d)}${pick(INFIX)} ${sequence(d)}}`],
    [7, d => `\\left${pick(DELIMITERS)} ${sequence(d)}` +
        (chance(0.4) ? `\\middle${pick(DELIMITERS)} ${sequence(d)}` : "") +
        `\\right${pick(DELIMITERS)} `],
    [4, () => pick(BIG) + pick(DELIMITERS) + " "],
    [6, d => `{${pick(SWITCHES)} ${sequence(d)}}`],
    [2, d => `\\text{${sequence(d)}$${sequence(d)}$}`],
    [6, environment],
    [3, () => pick(OTHERS)],
];
const TOTAL_WEIGHT = SHAPES.reduce((sum, [weight]) => sum + weight, 0);

function formula(depth) {
    if (depth <= 0) return pick(ATOMS);
    let r = random() * TOTAL_WEIGHT;
    for (const [weight, make] of SHAPES) {
        r -= weight;
        if (r < 0) return make(depth - 1);
    }
    return pick(ATOMS);
}

function options() {
    const options = {displayMode: chance(0.6), trust: chance(0.8)};
    if (chance(0.1)) options.strict = pick([true, false, "ignore", "error"]);
    if (chance(0.1)) options.throwOnError = false;
    if (chance(0.05)) options.errorColor = "#f0f";
    if (chance(0.1)) options.colorIsTextColor = true;
    if (chance(0.1)) options.maxSize = pick([0, 0.5, 2]);
    if (chance(0.05)) options.maxExpand = pick([0, 3, 20]);
    if (chance(0.2)) options.macros = {"\\R": "\\mathbb{R}", "\\foo": pick(["#1+#2", "x^2", "\\bar{"])};
    return options;
}

// KaTeX splits the characters of \url into UTF-16 halves, then fails or shows garbage.
const splitsCharacters = tex => /[\u{10000}-\u{10ffff}]/u.test(tex) && tex.includes("\\url");

// Same format as expected/, except for bugs that make KaTeX throw something else.
function render({tex, options}) {
    try {
        const html = katex.renderToString(tex, {...structuredClone(options), output: "html"});
        return {html: html.toWellFormed()};
    } catch (e) {
        // Rust strings cannot hold the halves of characters that some messages have.
        return {[e instanceof katex.ParseError ? "error" : "crash"]: String(e).toWellFormed()};
    }
}

function excerpt(text, at) {
    return JSON.stringify(text.slice(Math.max(0, at - 80), at + 100));
}

console.warn = () => {};
console.error = () => {};
const print = console.log;
console.log = () => {};

const totals = {html: 0, error: 0, crash: 0};
const diffs = [];
for (let done = 0; done < count; done += BATCH) {
    const cases = Array.from({length: Math.min(BATCH, count - done)}, () => {
        let tex;
        do tex = sequence(MAX_DEPTH); while (splitsCharacters(tex));
        return {id: "fuzz", tex, options: options()};
    });
    const child = spawnSync(renderer, {
        input: cases.map(c => JSON.stringify(c) + "\n").join(""),
        encoding: "utf8",
        maxBuffer: 2 ** 30,
    });
    const lines = (child.stdout ?? "").split("\n").slice(0, -1);
    if (child.status !== 0 || lines.length !== cases.length) {
        const last = cases[lines.length];
        print(`the renderer stopped (${child.error ?? child.signal ?? child.status}), near`);
        print(JSON.stringify(last), child.stderr ?? "");
        process.exit(1);
    }
    cases.forEach((c, i) => {
        const [[wantKind, want]] = Object.entries(render(c));
        const [[gotKind, got]] = Object.entries(JSON.parse(lines[i]));
        totals[wantKind]++;
        // Anything but a panic is fine where KaTeX crashes.
        const isSame = wantKind === "crash" ? gotKind !== "panic" : wantKind === gotKind && want === got;
        if (!isSame) diffs.push({...c, wantKind, want, gotKind, got});
    });
}

diffs.sort((a, b) => a.tex.length - b.tex.length);
for (const {tex, options, wantKind, want, gotKind, got} of diffs.slice(0, MAX_DIFFS)) {
    let at = 0;
    while (at < want.length && want[at] === got[at]) at++;
    print(`--- ${JSON.stringify(tex)} ${JSON.stringify(options)}`);
    print(`want ${wantKind}: ${excerpt(want, at)}`);
    print(`got  ${gotKind}: ${excerpt(got, at)}`);
}
print(`seed ${seed}: ${count} formulas, ${diffs.length} differences ` +
    `(${totals.html} html, ${totals.error} errors, ${totals.crash} KaTeX crashes)`);
process.exit(diffs.length ? 1 : 0);
