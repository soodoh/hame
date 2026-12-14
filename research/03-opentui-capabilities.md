# OpenTUI Capabilities for t3-tui

_Research snapshot taken 2026-12-14 against primary sources:_
- **OpenTUI**: `https://github.com/anomalyco/opentui` (`sst/opentui` redirects here), `@opentui/core` / `@opentui/solid` / `@opentui/react` **v0.9.17** (published 2026-12-07), local clone at `/tmp/opentui-research/opentui` (commit `5cbcc0598cc6159b6491369536ea52b202b0ffe1`).
- **OpenCode**: `https://github.com/anomalyco/opencode` (`sst/opencode` redirects here), local clone at `/tmp/opentui-research/opencode` (commit `a1c800ab43df03678b50fe00cd30c97686e48ffd`, pinning `@opentui/*` `0.9.13`).
- **T3 Code**: `/tmp/t3code-research/repo/packages/client-runtime/package.json`.
- **Local runtime**: Bun `1.4.5`.

## Answer

OpenTUI (`anomalyco/opentui`, v0.9.17) covers nearly every primitive **t3-tui** needs out of the box—including a **native Zig CommonMark/GFM streaming Markdown engine**, a **native Zig `ScrollBox` with `layoutMode: "list"`, viewport culling, sticky scroll, and layout anchoring**, a **multi-line `Textarea` with native atomic extmarks**, a **unified/split `DiffRenderable`**, **Kitty keyboard + SGR mouse + OSC 8/52/9/777/99 protocols**, a **headless test renderer**, and—crucially—a **built-in `EmbeddedTerminalRenderable` statically linking Ghostty's `libghostty-vt`** with zero external terminal-emulation dependencies.

- **Recommended binding**: **`@opentui/solid`** (paired with `@opentui/core` for core-only renderables and `@opentui/keymap` for layered shortcuts). Solid is OpenTUI's flagship production binding (used by OpenCode), has 3.4× more test files than `@opentui/react` (47 vs 14), has dedicated Node.js CI coverage, avoids VDOM diffing over retained native nodes, and pairs cleanly with T3's framework-agnostic Effect-based `client-runtime`.
- **Key gaps to plan for**:
  1. **Tree-sitter grammars**: Only JS/JSX, TS/TSX, Markdown, and Zig ship bundled; other languages require configuring/bundling WASM + `.scm` queries.
  2. **Diff viewer**: Single-file per `DiffRenderable`, no intra-line/word-level diffing, no built-in hunk header banners, and >3,000-line diffs need app-level chunk virtualization (as OpenCode does).
  3. **Composer UI**: `Textarea` has native extmarks and highlights for `@`/`#` chips, but autocomplete popups, Tab focus traversal across panes, and password masking are app-level responsibilities.
  4. **Embedded terminal quirks**: `EmbeddedTerminalRenderable` is not in Solid/React's default JSX catalogue, defaults to a small 10,000-byte constructor-only `maxScrollback` (requiring a tiny adapter class in Solid), draws characters only (no nested Kitty/Sixel graphics), and has a host-selection/mouse-forwarding overlap.
  5. **Pre-1.0 churn**: Fast release cadence with breaking API changes across minor versions (`0.8.0`, `0.9.0`); pin exact `@opentui/*` versions.

---

## 1. Repository, Packages, and Binding Choice (Solid vs React vs Core)

### Canonical home
Both `sst/opentui` and `sst/opencode` redirect to `anomalyco/opentui` (`https://github.com/anomalyco/opentui`) and `anomalyco/opencode` (`https://github.com/anomalyco/opencode`). Published npm packages under `@opentui/*` point to `https://github.com/anomalyco/opentui.git`.

### Architecture
OpenTUI is a retained-mode native scene engine written in **Zig** (with vendored, patched C++ **Yoga** for layout, **libghostty-vt** for embedded terminal emulation, native CommonMark/GFM Markdown parsing, native stdin parsing, and native diff-encoded ANSI output) exposed to TypeScript via FFI (`bun:ffi` / `node:ffi`) in `@opentui/core` (`/tmp/opentui-research/opentui/packages/web/src/content/docs/core-concepts/rendering-pipeline.mdx#L16-L105`, `packages/native/src/vendor/zig-deps.md`).

### Comparison of bindings

| Dimension | `@opentui/solid` | `@opentui/react` | `@opentui/core` (imperative) |
| --- | --- | --- | --- |
| **Maturity & production proof** | Flagship binding. Powers **OpenCode** (`@opencode/tui` uses `@opentui/core`, `@opentui/solid`, `@opentui/keymap`, `solid-js 1.9.17`, and `effect`: `/tmp/opentui-research/opencode/packages/tui/package.json#L43-L61`, `/tmp/opentui-research/opencode/package.json#L54-L103`). **47** test files in `packages/solid`. Dedicated Linux x64 Node.js source + packed CI lanes (`runtime-support.mdx#L133`). | Supported, React `>=19.2.0` via `react-reconciler ^0.33.0` (`packages/react/package.json#L49-L70`). **14** test files in `packages/react`. **No dedicated Node.js CI lane** (`runtime-support.mdx#L132,L143-L144`). | Foundation layer; all bindings mutate Core renderables. Note: v0.9.0 **removed** Core's declarative vnode API (`h()`, `Box()`, `Text()`, `vstyles`) (`releases/0.9.0.md#L42-L53,L72`). |
| **Reactivity vs retained tree** | Fine-grained signals map directly to native scene setters with no VDOM diffing (`packages/solid/src/reconciler.ts`). | React Fiber reconciliation on each render commit (`bindings/react.mdx#L80-L81`). | Manual imperative tree management (`new ...Renderable()`, `.add()`, `.destroy()`). |
| **Built-in JSX elements & typing** | Built-in catalogue (`packages/solid/src/elements/catalogue.ts#L93-L117`), snake_case (`<tab_select>`). **Typing gap**: `<diff>` and `<line_number>` are in runtime `catalogue.ts#L103-L104` but omitted from `jsx-runtime.d.ts#L31-L53`, falling back to `OpenTUIComponents`'s loose index signature (`components/overview.mdx#L75-L76`). Fixable via `declare module "@opentui/solid"`. | Built-in catalogue (`packages/react/src/components/index.ts#L28-L51`), kebab-case (`<tab-select>`). `<diff>` and `<line-number>` have full automatic types (`components/overview.mdx#L75-L76`). | Full typed access to every renderable, including core-only classes (`EmbeddedTerminalRenderable`, `TextTableRenderable`, `SliderRenderable`, `ScrollBarRenderable`, `FrameBufferRenderable`). |
| **Constructor options caveat** | Solid constructs elements with `{ id }` only, then assigns JSX props (`packages/solid/src/reconciler.ts#L187-L199`, `bindings/solid.mdx#L151-L153`). Constructor-only options (e.g., `EmbeddedTerminalRenderable`'s `maxScrollback`) need a tiny wrapper/subclass. | Passes `{ id, ...props }` to the constructor (`packages/react/src/reconciler/host-config.ts#L59-L71`, `bindings/react.mdx#L453-L456`). | Full constructor control. |
| **Extras & tooling** | `<Portal>`, `<Dynamic>`, `writeSolidToScrollback()` / `createScrollbackWriter()` (`bindings/solid.mdx#L172-L210,L402-L438`). | React DevTools (`react-devtools-core@7`) (`bindings/react.mdx#L459-L479`). No `Portal`/`Dynamic`. | Direct access to `NativeScene`, `OptimizedBuffer`, `SyntaxStyle`, `TreeSitterClient`. |
| **Build & test setup on Bun** | Needs `jsx: "preserve"`, `jsxImportSource: "@opentui/solid"`, `preload = ["@opentui/solid/preload"]` in `bunfig.toml` (for dev & `bun test`), and `createSolidTransformPlugin()` from `@opentui/solid/bun-plugin` in `Bun.build({ compile })` (`bindings/solid.mdx#L28-L48`, `packages/solid/scripts/solid-plugin.ts`, `opencode/packages/cli/script/build.ts#L9,L38,L208`). | Zero preload plugins: standard `jsx: "react-jsx"` and `jsxImportSource: "@opentui/react"` (`bindings/react.mdx#L50-L62`). | Standard TypeScript; no JSX transform. |

**Why Solid fits t3-tui best**:
1. T3's `@t3tools/client-runtime` has **zero React dependency**—its dependencies are pure TypeScript + `effect` (`/tmp/t3code-research/repo/packages/client-runtime/package.json#L806-L829`). There is no React hook ecosystem in `client-runtime` pulling t3-tui toward React.
2. OpenCode proves the exact stack **`Bun + Effect + @opentui/solid + @opentui/core + @opentui/keymap`** in production at massive scale, giving t3-tui a battle-tested reference for transcripts, composers, diffs, embedded terminals, and headless tests.
3. Solid's fine-grained reactivity avoids full-subtree VDOM work during rapid token streaming, while `@opentui/core` remains available directly whenever imperative or core-only renderables (like `EmbeddedTerminalRenderable` or `TextTableRenderable`) are needed.

*(Note: `solid-js` `>=1.9.16` is recommended by OpenTUI docs because earlier 1.9.x releases pull a `seroval` version with security advisories: `bindings/solid.mdx#L15-L16`.)*

---

## 2. Layout, Scroll Containers, Multi-line Text Input, Markdown, and Tree-sitter

### Layout (Yoga + List Mode)
- **Engine**: Upstream Yoga (`main` commit `41118bd3a`) vendored into `packages/native` with 12 OpenTUI patches—including absolute-edge cell rounding, finite percent clamping, measure-cache fixes, and **`layoutMode: "list"`** (`packages/native/src/vendor/zig-deps.md`).
- **Properties**: Full Flexbox (`flexDirection`, `flexWrap`, `flexGrow`, `flexShrink`, `flexBasis`, `alignItems`, `alignSelf`, `alignContent`, `justifyContent`), `position: "relative" | "absolute"`, `top`/`right`/`bottom`/`left`, `width`/`height`/`min*`/`max*`, `aspectRatio`, `boxSizing` (defaults to `"border-box"`), `margin*`, `padding*`, `overflow: "visible" | "hidden" | "scroll"`, and `gap`/`rowGap`/`columnGap` (on `Box`) (`core-concepts/layout.mdx#L64-L99`).
- **Gotchas**:
  - Setting a numeric `width` or `height` sets default `flexShrink` to `0` (`layout.mdx#L77,L343`); otherwise `flexShrink` is `1`, which can shrink a 1-row header to 0 rows above a growing `ScrollBox` unless the header sets `flexShrink: 0` or the `ScrollBox` sets `flexBasis: 0` + `minHeight: 0` (`components/scrollbox.mdx#L63-L71`).
  - Scene tree nesting is capped at **256 levels** (`NativeError: ObjectLimit`) (`layout.mdx#L349`).
  - `overflow: "scroll"` only clips; actual scrolling requires `ScrollBoxRenderable` (`layout.mdx#L346`).

### Scroll Containers (`ScrollBoxRenderable`)
- **Native state (since 0.8.0)**: Scroll offset, sticky-edge tracking, clamping, and scrollbars live in native Zig (`releases/0.8.0.md#L14-L33`, `components/scrollbox.mdx#L8`). Appending to a 1,000-row sticky ScrollBox sends zero host round-trips.
- **Key capabilities**:
  - `stickyScroll: true` + `stickyStart: "bottom" | "top" | "left" | "right"` (pauses when the user scrolls away, resumes when scrolled back to the edge; `scrollbox.mdx#L73-L95`).
  - `viewportCulling: true` (default): for ≥16 direct children, native code skips paint hooks (`renderBefore`/`renderSelf`/`renderAfter`) and `onUpdate` for offscreen children and their subtrees (`scrollbox.mdx#L112-L128`). Yoga still lays them out unless paired with `layoutMode: "list"`.
  - **`contentOptions: { layoutMode: "list" }`** (0.9.0): stacks children top-to-bottom without flexing and caches each unchanged row's size, so appending or editing one row skips laying out all other rows (`layout.mdx#L181-L195`, `scrollbox.mdx#L179`).
  - **`anchor(node)` + `afterLayout(cb)`**: pins a visible row in place while prepending older history above it without any single-frame jump (`scrollbox.mdx#L250-L273`). OpenCode uses both `contentOptions={{ layoutMode: "list" }}` and `scroll.anchor(node)` in its transcript (`opencode/packages/tui/src/routes/session/index.tsx#L471-L476,L1837-L1866`).
  - `scrollBy()`, `scrollTo()`, `scrollChildIntoView(node, { align, inset })` apply immediately and re-apply after the next frame's layout (`scrollbox.mdx#L183-L249`).
- **Caveat**: `scroll.scrollTop` is not a reactive Solid signal; observe changes via `scroll.verticalScrollBar.on("change", ...)` or `onLifecyclePass` (`opencode/packages/tui/src/routes/session/index.tsx#L1841`, `patch-diff.tsx#L164-L174`).

### Multi-line Text Input (`TextareaRenderable` / `EditBufferRenderable`)
- **Capabilities** (`components/textarea.mdx`, `packages/core/src/renderables/Textarea.ts`, `EditBufferRenderable.ts`):
  - Native Zig `EditBuffer` with `word`/`char`/`none` wrapping, full cursor/word/visual-line navigation, selection (including double-click word & triple-click logical line), undo/redo, placeholder text, configurable `keyBindings` & `keyAliasMap`, bracketed paste handling, `onContentChange`, `onCursorChange`, and `onSubmit` (defaults to Meta+Return, easily rebound e.g. Return to submit / Shift+Return or Ctrl+J for newline).
  - **`traits` (`EditorTraits`)**: declares `capture: ("escape" | "navigate" | "submit" | "tab")[]`, `suspend`, and `status` so host keymaps know when the editor owns keys (`textarea.mdx#L202-L226`).
  - **Styling & native Extmarks (`textarea.extmarks`)**: `EditBufferRenderable` accepts a `SyntaxStyle` + `addHighlightByCharRange()`, and exposes `ExtmarksController` (`packages/core/src/lib/extmarks.ts#L58-L176`, `Textarea.ts#L430-L431`). Since 0.9.0, extmarks live in the native edit buffer: edits shift them automatically, undo/redo restores them, and **`virtual: true`** extmarks enforce atomic cursor movement/deletion (stepping over or deleting a whole `@file` or `[Pasted text]` chip cleanly).
  - **Offset conversion**: `editBuffer.stringIndexToCellOffset()` and `cellOffsetToStringIndex()` (added in 0.9.0) bridge UTF-16 JS string indices and display-cell buffer offsets (`releases/0.9.0.md#L57-L64`).
- **OpenCode's composer usage**: OpenCode builds its entire prompt composer—`@` mentions, skill pills, pasted-text collapse chips, slash commands, draft stash, and history—on `<textarea>` + `input.extmarks` + a custom `<Autocomplete>` popup overlay (`opencode/packages/tui/src/component/prompt/index.tsx#L690-L695,L861-L979,L1291-L1296`).
- **Gaps for t3-tui's composer**:
  - No built-in autocomplete/mention popup widget (must be built with `<box position="absolute">` / `<Portal>` + cursor coordinates from `visualCursor`).
  - No password-masking mode on `<input>` (explicitly documented in `bindings/react.mdx#L347-L348`—relevant if Pairing tokens/secrets are ever typed into an input).
  - No built-in Tab focus traversal between inputs/panes (`interaction.mdx#L176`).

### Markdown (`MarkdownRenderable`)
- **Native engine (since 0.9.0)**: Replaced `marked` with a native Zig **CommonMark 0.31.2 + GFM** engine (`components/markdown.mdx#L8,L292-L307`, `releases/0.9.0.md#L6-L38`).
- **Supported syntax**: Headings, paragraphs, blockquotes, lists (nested, ordered/unordered), GFM **tables** (`style: "grid" | "columns"`, column alignments `:---`/`:---:`/`---:`, cell padding/wrapping, borders, selectable cells), **strikethrough**, **task lists** (`☐`/`☑` when `conceal: true`, customizable `taskMarkers`), autolinks, OSC 8 hyperlinks, fenced code blocks (normalized via `infoStringToFiletype()`), and optional math (`extensions: ["math"]` for `$...$` / `$$...$$`).
- **Streaming**: `streaming: true` parses appended text incrementally without re-lexing prior content, holds back ambiguous trailing lines (potential table rows, closing fences, setext underlines) until decided so block kinds never flicker, and exposes `committedBlockCount` + `blocks` (`markdown.mdx#L93-L124`).
- **Extensibility**:
  - `renderBlock(block, context)` & `createMarkdownCodeBlockRenderer({ lang: fn })` replace specific blocks or custom fenced languages (`markdown.mdx#L198-L263`).
  - `inlineHook` + `inlineHookFilter` rewrite spans in prose/headings/tables without pulling non-matching blocks off the native fast path, and `targetAt(x, y)` enables clickable inline targets (`markdown.mdx#L265-L268`).
- **OpenCode usage**: Uses `<markdown streaming={...} conceal={true} tableOptions={{ style: "grid", ... }} />` directly for both assistant responses and reasoning bodies (`opencode/packages/tui/src/routes/session/message-parts.tsx#L141-L148`).

### Syntax Highlighting (Tree-sitter)
- **Architecture**: `TreeSitterClient` runs **`web-tree-sitter@0.25.10`** in a background Worker thread (`reference/tree-sitter.mdx#L15,L380-L407`), shared by `CodeRenderable`, `MarkdownRenderable` fenced code blocks, and `DiffRenderable`. Streaming code fences in Markdown send only newly appended bytes via `highlightAppend` (`releases/0.9.0.md#L119`).
- **Bundled grammars (major gap)**: `@opentui/core` bundles **only 4 language families** (`reference/tree-sitter.mdx#L21-L31`):
  - `javascript` / `javascriptreact`
  - `typescript` / `typescriptreact`
  - `markdown` / `markdown_inline`
  - `zig`
- **Adding other languages**: Register pinned WASM + `.scm` highlight queries via `addDefaultParsers()` or pre-bundle locally at build time with `@opentui/core/tree-sitter/update-assets` and Bun file imports (`with { type: "file" }`) (`tree-sitter.mdx#L205-L223,L309-L377`).
- **Production friction (from OpenCode)**: OpenCode maintains a 386-line `parsers-config.ts` pinning ~20+ upstream grammar releases (`python`, `rust`, `go`, `bash`, `c`, `cpp`, `java`, `ruby`, `php`, `html`, etc.) and explicitly documents that several `nvim-treesitter` queries are incompatible with `web-tree-sitter` and that HTML language injections currently fail (`opencode/packages/tui/src/parsers-config.ts#L1-L160`). Also note: remote URLs require network access and cache under `<dataPath>/tree-sitter`; for offline-friendly single binaries, bundling common grammars at build time is safer.

---

## 3. Diff Rendering (`DiffRenderable`)

- **What's built in** (`components/diff.mdx`, `packages/core/src/renderables/Diff.ts`):
  - Parses unified diffs via the `diff` package (`parsePatch`, `Diff.ts#L7,L202`) and composes internal `LineNumberRenderable` + `CodeRenderable` panes.
  - **`view: "unified" | "split"`**, with **`syncScroll: true`** linking vertical/horizontal wheel scrolling in split view (`diff.mdx#L84-L101`, `Diff.ts#L239-L250`).
  - Tree-sitter syntax highlighting (`filetype`, `syntaxStyle`), wrap-alignment across split panes when `wrapMode` is `"word"` or `"char"` (`Diff.ts#L804-L811`), configurable `gutter: { paddingLeft, paddingRight, minDigits }` (`Diff.ts#L22-L32`), full color customization (`addedBg`, `removedBg`, `contextBg`, `*ContentBg`, `*LineNumberBg`, `*SignColor`), programmatic line highlights (`setLineColor`, `highlightLines` — `Diff.ts#L1217-L1242`), and **`getHunkRowOffsets()`** for jumping between hunks (`Diff.ts#L1244-L1268`).
- **Gaps & OpenCode's production workarounds (`opencode/packages/tui/src/component/patch-diff.tsx`)**:
  1. **Single file per instance**: `DiffRenderable` renders only `patches[0]` (`diff.mdx#L82`, `Diff.ts#L210`). Multi-file turn/branch diffs require rendering one component per file (or a file list + selected-file diff pane).
  2. **No intra-line / word-level diff highlighting**: `Diff.ts` classifies lines strictly by leading `+`/`-`/` ` (`Diff.ts#L605-L645,L708-L748`); character/word-level diff emphasis is not built in.
  3. **No built-in hunk separator headers**: OpenCode splits patches per hunk (`splitPatchHunks`) and renders a 1-row hunk header `<box>` before each `<diff>` while passing a shared `gutter={{ minDigits }}` so line-number columns align across hunks (`patch-diff.tsx#L39-L96`).
  4. **Large-file stall (>3,000 lines)**: OpenCode explicitly documents `// Smaller patches render fine as a single DiffRenderable; only split files large enough to stall the TUI` (`VIRTUAL_MIN_LINES = 3000`, `VIRTUAL_CHUNK_LINES = 128`, `patch-diff.tsx#L23-L25`) and implements `VirtualAddedPatch`: fixed-height placeholder boxes for offscreen 128-line chunks, viewport-tracked via `onLifecyclePass`, sharing one `getTreeSitterClient().highlightOnce()` parse sliced per chunk (`patch-diff.tsx#L116-L202`).
  5. **Solid JSX typing**: `<diff>` needs a small `declare module "@opentui/solid"` augmentation if strict prop typing is desired (`components/diff.mdx#L17-L18`).

---

## 4. Mouse Support and the Kitty Keyboard Protocol

### Mouse Support
- **Default-on SGR mouse tracking** (`useMouse: true`, `enableMouseMovement: true`; toggleable dynamically via `renderer.useMouse = ...` as OpenCode does in `app.tsx#L660-L662`).
- **Hit testing & events** (`core-concepts/interaction.mdx#L15-L106`):
  - Native code records a paint-order hit list respecting `zIndex` and `overflow` clipping, and bubbles events through `parent` (`stopPropagation()`, `preventDefault()`).
  - Events: `onMouseDown`, `onMouseUp`, `onMouseMove`, `onMouseDrag`, `onMouseDragEnd`, `onMouseDrop`, `onMouseOver`, `onMouseOut`, `onMouseScroll` (`scroll.direction`, `scroll.delta`), plus `modifiers: { shift, alt, ctrl }`.
  - Automatic left-button drag capture and OSC 22 pointer styles (`renderer.setMousePointer("pointer" | "text" | ...)`).
  - **Built-in global text selection**: drag across selectable renderables, double-click selects word, triple-click selects logical line (500 ms threshold), Ctrl+click extends selection, `renderer.getSelection()?.getSelectedText()` extracts text (`interaction.mdx#L188-L267`).
- **Gaps**: No synthesized `click` event or `clickCount` on `MouseEvent` (`interaction.mdx#L33-L35`); no local-coordinate helper (`event.x - target.x`, `interaction.mdx#L48-L62`); `sgr_pixels` is detected in capabilities but higher-level events remain cell-based (`terminal-capabilities.mdx#L91-L92`).

### Kitty Keyboard Protocol & Input Parsing
- **Native stdin parser (sole parser since 0.9.0)**: Parses both legacy VT/xterm sequences and Kitty keyboard protocol (`CSI u`) natively in Zig (`releases/0.9.0.md#L40,L74-L75`).
- **Configuration** (`packages/core/src/renderer.ts#L859-L954`): `useKittyKeyboard` defaults to `{ disambiguate: true, alternateKeys: true }` (`disambiguate` resolves Esc timing, Alt+key ambiguity, and Shift+Enter/Ctrl+Enter; `alternateKeys` reports `baseCode`—US QWERTY layout position—so non-Latin layouts still trigger Ctrl shortcuts like Ctrl+C). Optional flags: `events: true` (press/repeat/release), `allKeysAsEscapes`, `reportText`.
- **Escape latency**: Once the terminal confirms Kitty protocol support, bare `Escape` dispatches immediately with no 20 ms timeout (`releases/0.9.0.md#L40`).
- **KeyEvent fields** (`core-concepts/keyboard.mdx#L41-L65`): `name`, `sequence`, `raw`, `source: "raw" | "kitty"`, `ctrl`, `shift`, `meta`, `option`, `super`, `hyper`, `eventType`, `repeated`, `capsLock`, `numLock`, `baseCode`.
- **Layered shortcuts (`@opentui/keymap`)**: Official companion package used by OpenCode (`packages/tui/src/context/keymap.tsx`) providing focus-scoped priority layers, leader keys, multi-stroke sequences, command discovery for palettes/help, intercepts, and a textarea editing addon (`packages/web/src/content/docs/keymap/overview.mdx`).
- **Bonus terminal protocols**: Built-in OSC 8 hyperlinks (`terminal-capabilities.mdx#L104-L119`), host + OSC 52 clipboard (`core-concepts/clipboard.mdx`), terminal window focus/blur (`onFocus`/`onBlur`), theme mode (`renderer.waitForThemeMode()` / mode 2031 / OSC 11), and **desktop notifications (`renderer.triggerNotification()` via OSC 9/777/99 with tmux/Screen DCS passthrough and Zellij OSC 99 detection)** (`core-concepts/notifications.mdx`).

---

## 5. Embedding a Terminal Emulator Inside a Pane

### Built-in `EmbeddedTerminalRenderable` (`libghostty-vt`)
OpenTUI ships **`EmbeddedTerminalRenderable` natively in `@opentui/core`** (`packages/core/src/renderables/EmbeddedTerminal.ts`, `packages/web/src/content/docs/components/embedded-terminal.mdx`). It statically links **Ghostty's VT library (`libghostty-vt`)** into OpenTUI's native Zig binary on all 8 x86_64/aarch64 targets (macOS, Linux glibc, Linux musl, Windows GNU)—no separate native dependency or WASM runtime required (`embedded-terminal.mdx#L11,L25`, `packages/native/src/vendor/zig-deps.md#L13-L23`).

**Exact match for t3-tui's ADR 0001 architecture**:
- `EmbeddedTerminalRenderable` owns **only** the VT parser, screen cell grid, scrollback, and input encoders—it does **not** spawn or own a PTY process (`embedded-terminal.mdx#L13,L29`).
- Instead, you feed PTY bytes in via `terminal.write(data)` (string or `Uint8Array`), forward `onData(bytes, source)` (`"input"` for encoded keys/mouse/paste/focus; `"response"` for drained DSR/DA/OSC 10-12 replies) back to the server-side PTY, and forward `onTerminalResize(cols, rows)` to resize the server PTY (`embedded-terminal.mdx#L57-L118`).
- Full terminal emulation: UTF-8 & wide graphemes, 24-bit color & palette (OSC 4/10/11/12), alternate screen, cursor style/blink/color mirrored to the host cursor when focused (`EmbeddedTerminal.ts#L317-L328`), mode-aware Kitty & legacy key encoding (`encodeKey`), bracketed paste (`encodePaste`), focus in/out sequences, cell-based mouse forwarding (falling back to local 3-row scrollback wheel scrolling when the child doesn't capture mouse; `EmbeddedTerminal.ts#L386-L395`), `getScroll()`, and drag text selection (`getSelectedText()`).

### How OpenCode uses it in production
OpenCode embeds its own server-side persistent PTYs directly with `EmbeddedTerminalRenderable` in `/tmp/opentui-research/opencode/packages/tui/src/component/terminal-pane.tsx`:
- Registers it in Solid via `extend({ embeddedTerminal: EmbeddedTerminalRenderable })` (`terminal-pane.tsx#L13-L19`).
- Connects over WebSocket to its server persistent PTY, replays the initial snapshot/checkpoint into `terminal.write()`, and streams live binary chunks (`terminal-pane.tsx#L181-L245`), calling `renderer.intermediateRender()` throttled to 16 ms (~60 fps) (`terminal-pane.tsx#L203-L207`).
- Intercepts keyboard events at priority 100 in `@opentui/keymap` while focused, forwarding everything to `terminal.handleKeyPress(event)` **except** the TUI's leader key so the user can always escape focus (`terminal-pane.tsx#L146-L156`).
- Injects OpenCode's theme palette into the embedded terminal via OSC 4 / OSC 10 / OSC 11 escape sequences (`terminalPalette()`, `terminal-pane.tsx#L322-L350`).
- Syncs `onTerminalResize` and container `onSizeChange` with the server PTY (`terminal-pane.tsx#L271-L310`).

### Known caveats & limitations of `EmbeddedTerminalRenderable`
1. **Not in React/Solid default catalogues; Solid `maxScrollback` caveat**: Register via `extend()`. Because Solid passes only `{ id }` to the constructor (`bindings/solid.mdx#L151-L153,L233-L237`), constructor-only options (`cols`, `rows`, and **`maxScrollback`, which defaults to only `10000` bytes — ~125 lines of 80-col plain text!**) stay at their defaults unless you subclass `EmbeddedTerminalRenderable` with a larger default `maxScrollback` (e.g., 1–4 MiB) or construct it imperatively.
2. **Character grid only**: Does not compose child Kitty graphics or Sixel images (intentionally ignores those queries so child CLIs fall back to text; `embedded-terminal.mdx#L162`).
3. **Mouse handler composition quirk**: OpenCode notes `// TODO: Revisit when embedded terminal mouse handlers can compose without replacing its internal focus handler` (`terminal-pane.tsx#L275`), placing its own `onMouseDown` on a wrapper `<box>` instead.
4. **Host selection vs child mouse reporting**: OpenTUI starts host text selection on left-down before dispatching `onMouseDown`; `preventDefault()` does not cancel it, so a drag in a mouse-reporting child app (e.g., `vim`, `htop`, nested `tmux`) can both update host selection and send mouse bytes (`embedded-terminal.mdx#L156`).
5. **Minor limits**: No mode-1016 pixel mouse forwarding; `encodePaste()` caps at 1 MiB (throws above); reply queue caps at 1 MiB; `onScreenChange` fires on every paint rather than only on content changes (`embedded-terminal.mdx#L138,L146,L172,L178`).
6. **Reply forwarding policy**: For a local PTY (`packages/examples/src/embedded-terminal-demo.ts#L42-L44`), forward both `"input"` and `"response"` from `onData`. OpenCode's remote persistent PTY forwards only `source === "input"` (`terminal-pane.tsx#L300-L302`)—t3-tui will need to verify whether T3's server PTY expects client DSR/DA replies or handles them server-side.

### Alternatives evaluated
- **`remorses/ghostty-opentui`** (npm `1.5.0`, May 2026; 86 stars): Third-party Ghostty-VT bridge for OpenTUI. Largely superseded by OpenTUI's first-party `EmbeddedTerminalRenderable`, which bundles `libghostty-vt` directly in `@opentui/core` with full native compositing, cursor sync, and input/mouse/paste encoders.
- **`@xterm/headless`** (npm `6.0.0`, Dec 2025): Pure-JS headless VT emulator. Would require writing custom cell-buffer painting into `FrameBufferRenderable`, custom Kitty/legacy keyboard and SGR mouse encoders, and runs VT parsing on the JS thread. Strictly inferior to built-in `EmbeddedTerminalRenderable` for t3-tui.

---

## 6. Rendering Performance on Long Streaming Transcripts

OpenTUI `0.8.0` and `0.9.0` were specifically engineered around OpenCode's streaming AI transcript bottlenecks, with published measurements in the release notes:

| Optimization (version) | Mechanism | Published impact |
| --- | --- | --- |
| **Damage-row repainting** (`0.8.0`) | Unchanged frames paint nothing; small updates repaint only damaged row bands (`releases/0.8.0.md#L6,L77`). | OpenCode 160×48 frame during streaming/spinners: **~28,000 → ~1,000–1,600 cell ops** (~1/20th). |
| **Native Zig streaming Markdown** (`0.9.0`) | Parses appended chunks once in Zig; writes prose directly to native text nodes without JS styled-text or Tree-sitter (`releases/0.9.0.md#L6,L119`). | Streaming a growing list: **21,430M → 5.9M instructions** (~3,600× faster); prose JS writes **1,595 → 0**; prose chars to Tree-sitter **56,223 → 0**. |
| **`layoutMode: "list"`** (`0.9.0`) | Caches unchanged row sizes in Yoga instead of re-running flex over every child (`releases/0.9.0.md#L66,L95`). | Appending 1 row to a 1,000-row list: **22.39M → 1.54M instructions** (~14.5× faster). |
| **Native `ScrollBox` + `viewportCulling` + `anchor()`** (`0.8.0`) | Native sticky-bottom follow (0 JS round-trips); offscreen subtrees skip paint/update hooks; `anchor()` prevents backfill jitter (`releases/0.8.0.md#L14-L33,L81`). | Shifted frames during history backfill: **1 → 0**; jump intermediate frames: **6 → 0**. |
| **Binary-searched long lines** (`0.8.0`) | Wrapping/highlight lookup uses binary search per row (`releases/0.8.0.md#L83`). | Bottom 30 rows of a 131,072-col highlighted line: **1.9M → 480 steps**. |
| **Shared animation clock** (`0.8.0`) | `renderer.onAnimationTick` / Solid `onAnimationTick` coalesces spinners onto one cadence (`releases/0.8.0.md#L35-L45`). | OpenCode turn render rate: **52–55 fps → 26 fps**. |
| **libc release allocator** (`0.8.0`) | Reuses freed native memory (`releases/0.8.0.md#L84`). | 200 streamed text buffers (7.7 MB live): **105 MB → ~11 MB** RSS. |

**What apps still must do on very long sessions (OpenCode lessons)**:
- OpenTUI's `viewportCulling` skips painting offscreen rows, **not** mounting their JS/Solid reactive subtrees or native nodes. OpenCode therefore uses **tail-first mount budgeting** (`TRANSCRIPT_TAIL_ROWS = 40`, `TRANSCRIPT_BACKFILL_CHUNK = 60`, `opencode/packages/tui/src/routes/session/mount-budget.ts`, `index.tsx#L170-L171,L478-L534`)—mounting only the newest ~40 weighted entries when opening a thread and backfilling older chunks on upward scroll with `scroll.anchor()` + `afterLayout()`. t3-tui should adopt this same pattern for long threads.
- Large diffs (>3,000 lines) still need chunk virtualization (`patch-diff.tsx#L23-L25`).
- High-frequency PTY streams in `EmbeddedTerminalRenderable` should throttle explicit `intermediateRender()` calls (OpenCode caps at 16 ms: `terminal-pane.tsx#L203-L207`).

---

## 7. Headless Test Rendering

OpenTUI provides a **first-class headless test harness** (`core-concepts/testing.mdx`, `packages/core/src/testing/`):
- **Core**: `createTestRenderer(options)` from `@opentui/core/testing`.
- **Solid**: `testRender(() => <App />, options)` from `@opentui/solid` (auto-disposes Solid root on `renderer.destroy()`).
- **React**: `testRender(<App />, options)` from `@opentui/react/test-utils` (wraps mount/unmount in React `act()`).
- **Keymap**: `createTestKeymap()` from `@opentui/keymap/testing` (tests layers/sequences without a renderer).

**Capabilities**:
- Runs the **real** `CliRenderer`, native Zig Session, Yoga layout, and native stdin/mouse parsers into an in-memory sink—no TTY required, no host raw mode changes (`testing.mdx#L21,L45-L56`).
- **Frame assertions**: `renderOnce()`, `flush()`, `waitFor()`, `waitForFrame()`, `waitForVisualIdle()`, `captureCharFrame()` (plain text grid for snapshot/substring assertions), `captureSpans()` (`{ cols, rows, cursor, lines }` with foreground/background/attributes), `TestRecorder` (multi-frame capture).
- **Input simulation**: `mockInput` (`typeText`, `pressKey`, `pressEnter`, `pressEscape`, `pressTab`, `pressArrow`, `pasteBracketedText`, plus Kitty mode via `kittyKeyboard: true`) and `mockMouse` (`click`, `doubleClick`, `drag`, `scroll`, `moveTo` emitting real SGR sequences) (`testing.mdx#L149-L214`).
- **Determinism**: `ManualClock` (virtual time for spinners/debounces), `MockTreeSitterClient` (deterministic highlighting without spawning a worker), `createTerminalCapabilities()` / `setRendererCapabilities()` (capability fixtures), and `nativeSceneVerify` (enabled by default in tests to verify retained damage painting matches a full repaint: `releases/0.8.0.md#L65`).
- **OpenCode proof**: OpenCode runs dozens of Solid + OpenTUI component/route tests with `bun test` and `preload = ["@opentui/solid/preload"]` (`opencode/packages/tui/bunfig.toml`, `test/routes/composer-tabs.test.tsx`, `test/cli/tui/diff-viewer.test.tsx`).

---

## 8. Stability, Release Cadence, Bun Version, and Packaging

### Release cadence & API stability
- **Status**: Pre-1.0 (`0.9.17`), actively and rapidly developed by Anomaly (the OpenCode team). **376** versions published on npm (including snapshots).
- **Cadence**: Very fast—multiple releases per week. Recent npm timeline:
  - `0.7.0` (2026-10-25) → `0.8.0` (2026-10-29) → `0.8.4` (2026-11-10) → `0.9.0` (2026-11-14) → **17 patch releases** (`0.9.1`–`0.9.17`) between 2026-11-16 and 2026-12-07.
- **Breaking-change discipline**:
  - **Minor bumps (`0.8.0`, `0.9.0`) carry substantial breaking changes**: e.g., `0.8.0` converted `ScrollBox` parts to non-renderable facades and changed `RenderContext`; `0.9.0` replaced `Markdown`'s `renderNode` with `renderBlock`, removed Core's vnode API (`h()`, `Box()`, `Text()`), removed `StdinParser`/`MouseParser`, and changed `zIndex` sibling tie-breaking (`releases/0.8.0.md#L49-L56`, `releases/0.9.0.md#L68-L86`).
  - **Patch bumps (`0.9.x`)** are overwhelmingly bug fixes, security updates (e.g., zlib 1.4 in FFmpeg in `0.9.13`), and small additive APIs.
- **Implication for t3-tui**: Pin exact `@opentui/*` versions (no `^` ranges), matching OpenCode's practice (`"0.9.13"` in workspace catalog + deliberate upgrade script).

### Runtime & Bun version requirements
- **`@opentui/core` `engines`**: `bun >= 1.3.14` (and `node >= 26.4.0` with `--experimental-ffi` and ESM) (`packages/core/package.json`, `runtime-support.mdx#L15-L25`).
- **Windows arm64**: Requires **Bun >= 1.4.0** (Bun 1.3 lacks FFI on Windows arm64) (`runtime-support.mdx#L22`).
- **Repo / ecosystem baseline**: OpenTUI itself specifies `packageManager: "bun@1.4.1"`, OpenCode uses `bun@1.4.4`, and this machine has **Bun `1.4.5`**—fully supported.
- **Native artifacts**: Cross-compiled optional npm packages ship for 8 targets: macOS (`x64`, `arm64`), Linux glibc (`x64`, `arm64`), Linux musl (`x64`, `arm64`), and Windows (`x64`, `arm64`). CI currently tests Bun on macOS arm64, Linux x64, and Windows x64 (`runtime-support.mdx#L56-L76`).
- **Standalone binary (`bun build --compile`)**: Officially supported (`reference/standalone-executables.mdx#L15-L55`). Bun embeds the native library, Tree-sitter worker, bundled grammars, and Tree-sitter WASM automatically. For Linux targets, define `"process.env.OPENTUI_LIBC"` at build time (`"glibc"` or `"musl"`); with Solid, pass `createSolidTransformPlugin()` from `@opentui/solid/bun-plugin` to `Bun.build()`.

---

## Open Questions / Risks

1. **Binding decision (Solid vs React)**: All technical evidence favors `@opentui/solid` (OpenCode parity, 3.4× test suite, Node CI, zero VDOM overhead, no React dependency in `client-runtime`). The only counter-arguments are Solid's Babel preload/build-plugin requirement and developer familiarity—worth confirming explicitly before writing the v1 spec.
2. **Tree-sitter grammar bundling policy**: Because `@opentui/core` only bundles JS/TS/Markdown/Zig, t3-tui must decide which extra languages (Python, Rust, Go, Bash, JSON, YAML, HTML/CSS, etc.) to pre-bundle via `@opentui/core/tree-sitter/update-assets` vs lazy-fetch into `~/.cache/t3-tui` (and how that affects offline use and binary size).
3. **Embedded terminal `maxScrollback`, mouse/selection conflict, and DSR reply policy**:
   - Subclassing `EmbeddedTerminalRenderable` in Solid to raise `maxScrollback` above the 10,000-byte default (e.g., to 1–4 MiB).
   - How t3-tui resolves host selection vs child mouse-reporting apps inside the terminal pane (e.g., Shift+drag or a toggle, or accepting the current OpenTUI limitation) and which leader/escape chord exits terminal focus.
   - Confirming with T3's server terminal protocol whether `onData` `"response"` bytes (DSR/DA replies) should be forwarded to T3's Environment PTY or filtered to `"input"` only (as OpenCode does).
4. **Diff viewer scope**: `DiffRenderable` has no word-level/intra-line diffing and stalls on >3,000-line single-file patches. Confirm whether line-level diffs + OpenCode-style chunk virtualization for large files meets the v1 bar (or whether intra-line diff highlighting is needed in v1).
5. **Pre-1.0 upgrade cadence**: OpenTUI's minor versions (`0.8` → `0.9`) introduce breaking changes every few weeks. Pinning an exact `@opentui/*` version alongside the pinned T3 release keeps v1 stable, with periodic deliberate bumps.
6. **Bonus capability discovered**: OpenTUI natively supports **desktop notifications (`renderer.triggerNotification()` via OSC 9/777/99 with tmux/Screen passthrough)** and **inline images (`<image>` via Kitty/Sixel/blocks)**—the notification API directly simplifies t3-tui's un-specified "Attention and notifications" work, and `<image>` lowers the cost of the roadmap inline-image item.
