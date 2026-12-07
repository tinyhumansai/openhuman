import rehypeKatex from 'rehype-katex';

/**
 * Normalize LaTeX math delimiters emitted by upstream LLMs into the
 * `$...$` / `$$...$$` form that `remark-math` understands.
 *
 * Models frequently emit `\[ ... \]` (display) and `\( ... \)` (inline)
 * or even bare `[ ... ]` blocks containing `\begin{vmatrix}`, `\cdot`,
 * `x_1`, etc. Without this normalization those land in chat as raw
 * source instead of rendered math.
 */

const DISPLAY_BACKSLASH = /\\\[([\s\S]+?)\\\]/g;
const INLINE_BACKSLASH = /\\\(([\s\S]+?)\\\)/g;

// Bare `[ ... ]` block that contains a LaTeX-only signal (\begin, \cdot,
// \times, etc.) and lives on its own line. Conservative: avoids matching
// markdown link/image syntax (`[text](url)`, `![alt](src)`).
const DISPLAY_BARE_BRACKETS =
  /(^|\n)[ \t]*\[[ \t]*((?:[^[\]\n]|\n(?!\n))*?\\(?:begin|end|frac|sqrt|cdot|times|sum|int|prod|lim|left|right|vmatrix|pmatrix|bmatrix|matrix|mathrm|mathbf|mathbb|alpha|beta|gamma|delta|theta|pi|sigma|infty)[^[\]]*?)[ \t]*\][ \t]*(?=\n|$)/g;

// Fenced code blocks, inline code spans and any placeholder characters
// already in the text are masked before delimiter normalization and restored
// verbatim afterwards, so "use `\[x^2\]`" keeps its code span intact.
const PROTECTED_SEGMENTS = /```[\s\S]*?```|`[^`\n]+`|[\uE000\uE001]+/g;

// Sentinel uses Unicode Private Use Area (U+E000 / U+E001):
//  - non-control (ESLint `no-control-regex` does not fire)
//  - wrapped on both sides so the restore regex matches *only* placeholders
//    and never stray digits inside math bodies (e.g. `$$a^2$$`).
const PLACEHOLDER_OPEN = '';
const PLACEHOLDER_CLOSE = '';
const PLACEHOLDER = /(\d+)/g;

export function normalizeLatexDelimiters(input: string): string {
  if (!input || (!input.includes('\\') && !input.includes('['))) return input;

  const protectedSegments: string[] = [];
  let out = input.replace(PROTECTED_SEGMENTS, match => {
    protectedSegments.push(match);
    return `${PLACEHOLDER_OPEN}${protectedSegments.length - 1}${PLACEHOLDER_CLOSE}`;
  });

  out = out.replace(DISPLAY_BACKSLASH, (_m, body) => `\n\n$$${body}$$\n\n`);
  out = out.replace(INLINE_BACKSLASH, (_m, body) => `$${body}$`);
  out = out.replace(DISPLAY_BARE_BRACKETS, (_m, lead, body) => `${lead}\n$$${body}$$\n`);

  if (protectedSegments.length > 0) {
    out = out.replace(PLACEHOLDER, (_m, i) => protectedSegments[Number(i)] ?? '');
  }
  return out;
}

/**
 * Heuristic: does this string likely contain LaTeX math?
 *
 * We use this to gate `remark-math` + `rehype-katex` so plain chat
 * messages (e.g. "$10 vs $20", "[link](url)") are never reinterpreted as
 * math. Only content the LLM clearly intended as math turns the plugins
 * on.
 */
const LATEX_SIGNATURE =
  /\\(?:begin|end|frac|sqrt|cdot|times|sum|int|prod|lim|left|right|vmatrix|pmatrix|bmatrix|matrix|mathrm|mathbf|mathbb|alpha|beta|gamma|delta|theta|pi|sigma|infty)\b|\\\[|\\\(|\$\$/;

export function hasLatexContent(input: string): boolean {
  if (!input) return false;
  return LATEX_SIGNATURE.test(input);
}

/** `rehype-katex` capping user-specified dimensions, such as `\rule` sizes, at 10em. */
export const KATEX_REHYPE_PLUGIN: [typeof rehypeKatex, { maxSize: number }] = [
  rehypeKatex,
  { maxSize: 10 },
];
