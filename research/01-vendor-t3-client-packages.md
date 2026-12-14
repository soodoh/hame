# Research: Vendor and Pin T3's Client Packages

## Answer

**Recommendation: scripted, pinned source copy (`scripts/sync-t3.ts` -> `vendor/t3/`) wired as Bun workspace packages**, tracking T3's stable release tags (`vX.Y.Z`, starting at `v0.1.16`).

- **Why not git submodule or git subtree?** `pingdotgg/t3code` is **1.78 GB** on GitHub (654 MB even as a `--depth=1` shallow clone without `node_modules`) and cuts 400–2,680 commits per release across 34 packages and 7 apps. Neither submodule nor subtree lets us prune the unmodified `package.json` manifests, which otherwise force `bun install` to pull `three`, `jszip`, `@zip.js/zip.js`, `emojibase-data`, `@pierre/diffs`, `unbash`, native Rust `ffi-rs`, `@cursor/sdk` platform binaries, `@opencode/*`, and `@muse-code/sdk`, and fail to resolve pnpm's `catalog:` entries without maintaining dirty forks.
- **Why scripted copy works cleanly:** `@t3tools/client-runtime` and `@t3tools/shared` have **no root `"."` export** — every import is an explicit subpath pointing directly at TypeScript source (`./src/*.ts`) with **zero build step** and **zero TS path aliases**. Tracing the actual import graph of all 178 TUI-relevant `client-runtime` subpaths (excluding `device/*`, `zip/*`, `read-aloud`, `review-guide-tour`, `highlighting-extensions`, `work-log/embedded-scripts`, `mcp-apps`, `preview/*`, `welcome-motion`, and `mobile-*`) yields a self-contained **503-file / 5.61 MB** source closure across 25 `@t3tools/*` packages with only **9 pure-JS runtime npm dependencies** (`effect`, `gt-i18n`, `@noble/hashes`, `get-east-asian-width`, `unified`, `remark-parse`, `remark-gfm`, `remark-math`, `micromark-util-decode-string`) and **zero native binaries or `node:*` imports**.
- **How Bun resolves it:** `scripts/sync-t3.ts --ref v0.1.16` fetches the pinned tag archive, copies only the reachable non-test source files + T3's MIT `LICENSE` + a `vendor/t3/MANIFEST.json` pin record, rewrites each vendored `package.json` to strip unused dependencies and resolve `catalog:` versions from upstream `pnpm-workspace.yaml` (keeping `"workspace:*"` for internal `@t3tools/*` links), and drops in a shared `vendor/t3/tsconfig.base.json`. Verified on **Bun 1.4.5**: `bun install` + direct `.ts` subpath imports resolve natively with no compile step.

---

## 1. Vendoring Mechanism Comparison

| Criterion | Git submodule | Git subtree | Scripted copy (`scripts/sync-t3.ts` -> `vendor/t3/`) |
| :--- | :--- | :--- | :--- |
| **Clone / repo footprint** | Pulls **654 MB** (`--depth=1`) to **1.78 GB** (full clone) of Electron, React Native, marketing, server, and assets (`gh api repos/pingdotgg/t3code` -> `1,819,469 KB`; `du -sh --exclude=node_modules /tmp/t3code-research/repo` -> `654M`). | Either imports the full 1.78 GB monorepo into `t3-tui`'s git history or requires maintaining 25 separate `git subtree split` branches across 400–2,680 commits/release. | **5.61 MB** (503 reachable non-test `.ts`/`.json` files) or **11.27 MB** (all 939 non-test files of the 25 packages). Plain files in git. |
| **Pruning heavy & native deps** | Impossible without maintaining a forked repo/branch: unmodified `package.json` files force `bun install` to fetch `three`, `jszip`, `emojibase-data`, `ffi-rs`, `@cursor/sdk`, etc. | Same problem: modifying `package.json` creates merge conflicts on every `git subtree pull`. | Built into the sync script: strips non-TUI exports and unused `dependencies` deterministically on every sync. |
| **`pnpm` `catalog:` handling** | Unmodified `package.json` uses `"catalog:"` from `pnpm-workspace.yaml`, which Bun does not read (Bun reads root `package.json`'s `workspaces.catalog`). Requires duplicating ~30+ catalog entries manually. | Same as submodule. | Script reads upstream `pnpm-workspace.yaml` `catalog:` and writes exact pinned versions directly into vendored `package.json` (or syncs a 9-entry `workspaces.catalog` in root `package.json`). |
| **Contributor / CI / `bun build --compile` ergonomics** | Requires `--recursive` clones, submodule init in CI/worktrees, and special handling when packaging. | Normal `git clone`, but slow/fragile `subtree pull` merges across high-churn upstream. | Normal `git clone`, zero git plumbing, clean per-upgrade PR diffs scoped to `vendor/t3/`, direct `bun build --compile`. |
| **Auditability & provenance** | Built into gitlink commit SHA. | Squash commits record upstream SHA. | Explicit `vendor/t3/MANIFEST.json` (`tag`, `commit`, `syncedAt`, `excludedExports`, `upstreamPatchesChecked`) plus verbatim MIT `LICENSE` (`/tmp/t3code-research/repo/LICENSE:1-21`). |

---

## 2. T3 Releases, Tagging, and Environment Version Discovery

### Release channels and GitHub tags

T3 Code defines three release channels in `/tmp/t3code-research/repo/docs/operations/03_release.md:3-11`, `/tmp/t3code-research/repo/.github/workflows/release.yml:7-8,155-204`, `/tmp/t3code-research/repo/scripts/resolve-nightly-release.ts:88-120`, and `/tmp/t3code-research/repo/packages/shared/src/cliRelease.ts:81-99,156-160`:

1. **Stable (`vX.Y.Z`)**:
   - Format: `v0.1.14`, `v0.1.15`, `v0.1.16` (GitHub `prerelease: false`).
   - Cadence: **17 stable `v0.1.x` releases between 2026-10-15 and 2026-12-12** (~every 3–5 days; recent tags: `v0.1.13` 2026-11-26, `v0.1.14` 2026-12-05, `v0.1.15` 2026-12-08, `v0.1.16` 2026-12-12 via `gh api repos/pingdotgg/t3code/releases`).
   - Promotion rule: manual dispatch promotes the commit of the highest published nightly (so stable ships a nightly-tested commit) and commits version bumps (`packages/contracts/package.json:3`, `apps/server/package.json`) to `main` (`docs/operations/03_release.md:7`).
2. **Nightly (`v<next-patch>-nightly.<YYYYMMDD>.<runNumber>`)**:
   - Format: e.g. `v0.1.17-nightly.20261214.6183` (GitHub `prerelease: true`, release title includes 12-char SHA).
   - Cadence: scheduled every 30 min when new commits exist and `>= 6h` elapsed (~4 releases/day; `docs/operations/03_release.md:8`). Does **not** bump `package.json` versions on `main`.
3. **Preview (`v<next-patch>-preview.<YYYYMMDD>.<runNumber>`)**:
   - Maintainer test builds kept as **draft** GitHub releases (`docs/operations/03_release.md:10`, `.github/workflows/release.yml:168-184`). Never target these.
4. **Non-server tags to ignore**: mobile tags (`android-beta-<build>`), `desktop-preview`, and the rolling `update-feed` pointer release (`docs/operations/03_release.md:22,42`).

**Pinning policy:** `t3-tui` should pin to **stable tags (`vX.Y.Z`)** by default, while allowing `scripts/sync-t3.ts --ref <tag-or-sha>` to pin a nightly tag when a user intentionally runs a nightly Environment.

### How a Client learns an Environment's version and compatibility

An Environment exposes its version and wire-protocol compatibility through three layered mechanisms already built into `contracts` and `client-runtime`:

1. **Unauthenticated HTTP discovery (pre-Pairing, pre-WebSocket):**
   - Endpoint: `GET /.well-known/t3/environment` (`packages/contracts/src/environmentHttp.ts:621-625`, handler in `apps/server/src/http.ts:575-588`, helper `fetchRemoteEnvironmentDescriptor` in `packages/client-runtime/src/environment/descriptor.ts:12-21`).
   - Returns `ExecutionEnvironmentDescriptor` (`packages/contracts/src/environment.ts:269-285`):
     - `serverVersion: TrimmedNonEmptyString` (populated from `apps/server/package.json` via `apps/server/src/serverRuntimeState.ts:83`),
     - `orchestrationProtocolVersion?: number` (currently `ORCHESTRATION_PROTOCOL_VERSION = 2` at `packages/contracts/src/environment.ts:15`; absent implies legacy v1),
     - `databaseMigration?: number`,
     - `capabilities: ExecutionEnvironmentCapabilities` (`packages/contracts/src/environment.ts:230-267` — granular feature flags for incremental wire capabilities such as `shellThreadFamilies`, `shellOlderSettled`, `voicePcm16`, `wsAckWindow`).
2. **Protocol version gating on HTTP & WebSocket:**
   - Clients attach `?orchestrationProtocol=2&clientCapabilities=...` to `/ws` (`packages/contracts/src/environment.ts:15-26`, `packages/client-runtime/src/connection/compatibility.ts:46-54`) and `x-t3-orchestration-protocol: 2` on HTTP orchestration routes (`packages/contracts/src/environmentHttp.ts:126-130`).
   - If the protocol version does not match, the server rejects `/ws` with **HTTP `426`** (`{ code: "orchestration_protocol_incompatible", orchestrationProtocolVersion: 2 }`, `apps/server/src/ws.ts:1285-1290,4827-4836`).
   - Client-side, `orchestrationProtocolCompatibilityError(descriptor)` (`packages/client-runtime/src/connection/compatibility.ts:14-36`) already blocks incompatible Environments during onboarding, route resolution, and connection supervision (`onboarding.ts:185`, `resolver.ts:329`, `layer.ts:59-60`) and distinguishes "client too old" vs "server too old".
3. **Authenticated RPC config stream:**
   - `server.getConfig` and `subscribeServerConfig` (`packages/contracts/src/rpc.ts:628,790,2505`) return `ServerConfig` (`packages/contracts/src/server.ts:1101-1172`), whose `environment` field carries the full `ExecutionEnvironmentDescriptor` (including `serverVersion`) plus fine-grained capability booleans (`shellThreadFamilies`, `threadSnapshotPagination`, `secretReferences`, etc.).

`t3-tui` gets version discovery and protocol compatibility checks for free from `client-runtime`, and can display `descriptor.serverVersion` (and warn when an Environment's `serverVersion` differs from `t3-tui`'s pinned T3 version even when `orchestrationProtocolVersion` still matches).

---

## 3. Transitive Dependencies and Subpath Isolation

### What `package.json` declares vs. what code actually imports

There is a **massive gap** between the dependencies declared in `package.json` across T3's workspace and the imports actually reachable from `client-runtime`:

- **`@t3tools/contracts`** (`packages/contracts/package.json:1-33`) is completely leaf-clean: **0** `@t3tools/*` deps and **1** npm dep (`effect: "catalog:"` -> `4.2.0`). All imports in `packages/contracts/src/` are strictly `effect/*` (`effect/Schema`, `effect/rpc/*`, `effect/http-api/*`, etc.).
- **`@t3tools/client-runtime`** (`packages/client-runtime/package.json:806-829`) declares **14** direct `@t3tools/*` dependencies (`contracts`, `shared`, `issue-tracker-linear`, 8 `provider-*` packages, `secret-provider-definitions`, `source-control-core`, `source-control-definitions`), which transitively expand via `package.json` to **26** `@t3tools/*` packages (25 reachable at runtime; `provider-acp` is declared by `provider-acp-registry`/`provider-fx`/`provider-kiro` server code but never reached by their `/client` entrypoints).
- **Crucially, both `client-runtime` (202 exports) and `shared` (188 exports) have NO root `"."` export** (`packages/client-runtime/package.json:5-802`, `packages/shared/package.json:5-759`; enforced by lint rule in `vite.config.ts:56-58`). Every import targets a specific subpath.

#### Exact AST import trace (verified with `Bun.Transpiler.scanImports`)

1. **All 202 `client-runtime` exports** reach **544 files across 25 `@t3tools/*` packages**:
   - `client-runtime` (325 files), `shared` (89 files), `contracts` (88 files), plus **only 42 files total** across the 22 helper packages (`provider-*/src/{client,settings}.ts`, `source-control-*/src/shared/definition.ts`, `secret-provider-*/src/shared/definition.ts`, `issue-tracker-linear/src/shared/issueUrl.ts`).
   - **None** of the server SDKs or native modules declared in those packages' `package.json` files are ever imported by `client-runtime`:
     - `@cursor/sdk` (platform binaries), `@muse-code/sdk`, `@opencode-ai/sdk`, `@opencode/{client,protocol,schema}`, `@effect/platform-node`, `diff`, `yaml`, `jsonc-parser` live exclusively in `src/server/*` of the provider/source-control packages.
     - `ffi-rs` (`packages/shared/package.json:768`) is only a `typeof import("ffi-rs")` type parameter in `packages/shared/src/managedPolicyFile.ts:206` (Windows registry policy loader, never imported by `client-runtime`).
     - `node:*` builtins (`node:fs`, `node:child_process`, `node:sqlite`, etc.) live only in server-side `packages/shared` subpaths and are never imported by `client-runtime`.

2. **Isolating heavy GUI-only npm dependencies in `client-runtime`:**
   Every heavyweight npm dependency in `packages/client-runtime/package.json:807-828` is strictly isolated to specific non-TUI subpaths:

   | npm package | Only imported by | Needed by `t3-tui`? |
   | :--- | :--- | :--- |
   | `three` (`0.180.0`) | `src/device/*` (10 files: 3D phone/fold viewer) | No |
   | `jszip` (`3.10.1`) | `src/zip/boundedZip.ts` | No |
   | `@zip.js/zip.js` (`2.25.0`) | `src/zip/encryptedZip.ts` | No |
   | `emojibase-data` (`18.0.0`) | `src/readAloudEmoji.ts` (dynamic import for TTS) | No |
   | `@pierre/diffs` (`1.7.0-beta.4`) | `src/reviewGuideTour.ts`, `src/work-log/embeddedScripts.ts`, `src/highlightingExtensions.ts` | No |
   | `unbash` (`^5.0.0`) | `src/work-log/embeddedScripts.ts` | No |

3. **Resulting TUI-relevant closure (178 `client-runtime` exports)** — excluding `./device/*`, `./zip/*`, `./read-aloud`, `./review-guide-tour`, `./highlighting-extensions`, `./work-log/embedded-scripts`, `./mcp-apps`, `./state/mcp-apps`, `./preview/*`, `./welcome-motion`, and `./mobile-*`:
   - **503 files (5.61 MB)** across 25 `@t3tools/*` packages.
   - **9 pure-JS runtime npm dependencies** (all catalog versions from `pnpm-workspace.yaml:66-113`):
     1. `effect` (`4.2.0`) — core runtime, Schema, RPC, HTTP, WebSocket, reactivity (858 imports)
     2. `gt-i18n` (`2.0.0-samsara.15`) — MIT pure-JS i18n (`msg` / `mFallback`, 107 imports). Verified directly in Bun 1.4.5: works at runtime with **no** bundler plugin; `mFallback(msg\`Host ${{ host: "devbox" }}\`)` evaluates to `"Host devbox"`.
     3. `@noble/hashes` (`1.8.0`) — SHA-256 in `packages/shared/src/{telemetryId,hostRequest}.ts`
     4. `get-east-asian-width` (`^1.6.0`) — terminal display width in `packages/shared/src/terminalOutput.ts`
     5. `unified` (`11.0.5`), `remark-parse` (`11.0.0`), `remark-gfm` (`4.0.1`), `micromark-util-decode-string` (`2.0.1`) — used by `packages/shared/src/{composerContextReferences,threadLinks,markdownLinks,markdownWindowsPaths}.ts` (imported by `userMessage.ts`, `operations/commands.ts`, `work-log/itemDetail.ts`, `work-log/userInput.ts`)
     6. `remark-math` (`6.0.0`) — only pulled via `client-runtime/src/pullRequestMarkdown.ts:1` -> `shared/src/markdownChunks.ts:8` -> `shared/src/markdownMath.ts:3` (omitting `./pull-request-markdown` drops `remark-math` too).
   - **Typechecking devDependencies:** `@types/mdast` (for `import type { ... } from "mdast"` in `shared/src/*`) and `mdast-util-to-hast` (referenced by `/// <reference types="mdast-util-to-hast" />` at `packages/shared/src/markdownMath.ts:1`, unless `./pull-request-markdown` is excluded).

### Upstream `pnpm` patches audit

`pnpm-workspace.yaml:250-336` lists 36 `patchedDependencies`. Auditing against the TUI closure:
- **`patches/effect@4.2.0.patch`** (`pnpm-workspace.yaml:315`): modifies **only** `effect/ai/*` (`McpSchema`, `McpServer`, `internal/mcp*` for MCP Events SEP-3415). Zero files in `contracts`, `client-runtime`, or `shared` import `effect/ai`. **Unpatched stock `effect@4.2.0` works cleanly.**
- **Markdown patches** (`pnpm-workspace.yaml:200,255-261`): T3 overrides `remark-math>micromark-extension-math` to `micromark-extension-llm-math@3.1.0` and patches 6 micromark/mdast packages for exact web/server find-in-thread parity. None are required for `composerContextReferences` / `threadLinks` to compile or run, though if `t3-tui` later uses `shared/markdownChunks` or `shared/markdownPipeline` for rendering, Bun supports `patchedDependencies` natively in root `package.json`.
- All other patches (Electron, React Native, Expo, `@cursor/sdk`, `@opencode-ai/sdk`, `@pierre/diffs`, `@zip.js/zip.js`, `node-pty`, `dbus-next`, `knip`) are outside the TUI closure.

---

## 4. pnpm Workspace, TS Config, and Bun Workspace Resolution

### What T3's packages actually require

- **Build steps:** **None.** Every package in the 25-package closure exports raw `./src/*.ts` files directly (`packages/contracts/package.json:9-22`, `packages/client-runtime/package.json:5-802`, `packages/shared/package.json:5-759`). Only `issue-tracker-linear` and `source-control-github` define a `generate: graphqlgen` script, solely for `src/server/*.graphql` files outside the client closure.
- **Path aliases:** **None in `packages/*`.** The sole alias in `/tmp/t3code-research/repo/vite.config.ts:285-287` (`"~": "./apps/web/src"`) is scoped to `apps/web`. Inside `packages/*`, all internal imports are either relative `.ts` paths or `@t3tools/<pkg>[/<subpath>]` package specifiers.
- **Non-`.ts` assets:** Only **1** JSON file in the entire 25-package client closure: `packages/shared/src/speechRecommendationPolicy.json` (imported with `resolveJsonModule: true`).
- **TypeScript config** (`/tmp/t3code-research/repo/tsconfig.base.json:1-24`):
  - Every package's `tsconfig.json` extends `../../tsconfig.base.json` (which extends `./tsconfig.effect.json` for `@effect/language-service` lint options).
  - Key compiler flags that vendored sources rely on:
    - `"module": "NodeNext"`, `"moduleResolution": "NodeNext"` (or `"Bundler"` in Bun — note relative imports carry explicit `.ts` extensions, so `"allowImportingTsExtensions": true` is required)
    - `"noEmit": true`, `"verbatimModuleSyntax": true`, `"erasableSyntaxOnly": true`, `"resolveJsonModule": true`
    - `"strict": true`, `"noUncheckedIndexedAccess": true`, `"exactOptionalPropertyTypes": true`, `"noImplicitOverride": true`
  - Note: `tsconfig.effect.json` (`@effect/language-service` plugin with `diagnostics: false`) is only for T3's Oxlint/tsgo rules and can be dropped in `vendor/t3/tsconfig.base.json`.

### How a Bun workspace resolves it (verified on Bun 1.4.5)

Tested directly on local **Bun 1.4.5**:
1. **Workspaces + `workspace:*` + direct `.ts` `exports`:** Adding `"workspaces": { "packages": ["vendor/t3/*"] }` to `t3-tui`'s root `package.json` and declaring `"@t3tools/contracts": "workspace:*"` and `"@t3tools/client-runtime": "workspace:*"` in `t3-tui`'s `dependencies` causes `bun install` to link all vendored `@t3tools/*` packages into `node_modules/@t3tools/*`. Bun resolves subpath imports like `import { ... } from "@t3tools/client-runtime/connection"` directly to `.ts` source with zero compilation.
2. **`catalog:` resolution:** Bun 1.4.5 natively supports `"catalog:"` **when declared under `workspaces.catalog` in root `package.json`** (it does **not** read `pnpm-workspace.yaml`). In our sync script, either:
   - *(Cleaner)* inline the exact resolved versions from upstream `pnpm-workspace.yaml` `catalog:` into each vendored `package.json` (or sync the ~9 needed entries into `t3-tui`'s root `workspaces.catalog`), ensuring a single pinned `effect@4.2.0` copy across all packages (critical: Effect 4 schemas fail across duplicate `effect` copies — see `pnpm-workspace.yaml:209-214`).
3. **Important Bun quirk verified during testing:** Bun only exposes a workspace package to root-level imports when it is listed in root `package.json`'s `dependencies` (or inside an app workspace package like `apps/tui/package.json` that lists it in `dependencies`). Keeping `t3-tui` either as the root package listing `@t3tools/contracts` and `@t3tools/client-runtime` as `"workspace:*"` deps, or as `apps/cli` + `vendor/t3/*`, makes resolution deterministic for both `bun` and `tsc`.

---

## 5. Upgrade Cost and Contracts Churn

### Observed commit churn across recent stable releases

Querying `gh api repos/pingdotgg/t3code/commits` across the last four release windows:

| Window | Elapsed | Total repo commits | `packages/contracts` commits | `packages/contracts/src/rpc.ts` | `packages/client-runtime` commits | `packages/shared` commits |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: |
| `v0.1.13 -> v0.1.14` | 9.0 days | 2,681 | 115 | 12 | 298 | 356 |
| `v0.1.14 -> v0.1.15` | 2.3 days | 523 | 36 | 6 | 70 | 61 |
| `v0.1.15 -> v0.1.16` | 4.4 days | 1,360 | 58 | 1 | 150 | 165 |
| `v0.1.16 -> main` (partial) | 1.6 days | 520 | 17 | 2 | 43 | 60 |

### What this means in practice for upgrade cost

1. **Churn is high in volume, mostly additive in shape.** Every stable release touches `contracts` (36–115 commits) and `client-runtime` (70–298 commits). Inspecting the 58 `packages/contracts` commits between `v0.1.15` and `v0.1.16` shows the overwhelming majority are additive schemas, new optional capability flags, new model/provider options, and bug fixes (`wav` attachments, `pcm16` dictation, pop-out windows, GitHub merge queue status, scheduled task gate scripts).
2. **Forward-compatibility guards protect wire stability within a protocol major.** T3 explicitly wraps extensible wire shapes in `ForwardCompatibleUnion`, `ForwardCompatibleOptional`, and `ForwardCompatibleArray` (`packages/contracts/src/baseSchemas.ts:107-305`) and negotiates incremental features via optional booleans on `ExecutionEnvironmentCapabilities` (`packages/contracts/src/environment.ts:230-266`) and `ServerConfig` (`packages/contracts/src/server.ts:1118-1170`).
   - As a result, a `t3-tui` pinned to `v0.1.16` will generally remain wire-compatible with adjacent `v0.1.x` Environments while `ORCHESTRATION_PROTOCOL_VERSION` stays `2`, degrading gracefully on newer features.
   - Hard breakage happens when `ORCHESTRATION_PROTOCOL_VERSION` increments (server returns HTTP `426`) or when an upstream refactor changes a `client-runtime` subpath signature that `t3-tui` directly calls.
3. **Why vendoring + scripted sync minimizes upgrade cost:**
   - Because `t3-tui` vendors `client-runtime` rather than re-implementing it, internal changes inside `contracts` + `client-runtime` + `shared` upgrade atomically in one `bun run sync-t3 -- v0.1.17` command.
   - The actual human work per upgrade is limited to **fixing TypeScript errors at `t3-tui`'s own call sites** (the thin boundary where `t3-tui` invokes `client-runtime` subpaths and platform adapters), plus verifying any newly introduced runtime npm dependency reported by the sync script's import scanner.
   - Target cadence: upgrade on **stable releases** when wanted (not 4x/day nightlies); expect a 10–30 minute bump for routine `v0.1.x` releases and a larger adaptation only on breaking `client-runtime` refactors or `ORCHESTRATION_PROTOCOL_VERSION` bumps.

---

## Sync Script Blueprint (`scripts/sync-t3.ts`)

1. Accept `--ref <tag-or-sha>` (defaulting to the pinned tag in `vendor/t3/MANIFEST.json`, initially `v0.1.16`).
2. Download the GitHub tarball (`https://github.com/pingdotgg/t3code/archive/refs/tags/<tag>.tar.gz`) or shallow sparse checkout into a temp dir, resolving the exact commit SHA via `gh api` / GitHub API.
3. Read upstream `packages/client-runtime/package.json` `exports`, filter out the explicit `EXCLUDED_EXPORTS` list (`./device/*`, `./zip/*`, `./read-aloud`, `./review-guide-tour`, `./highlighting-extensions`, `./work-log/embedded-scripts`, `./mcp-apps`, `./state/mcp-apps`, `./preview/*`, `./welcome-motion`, `./mobile-*`, and optionally `./pull-request-markdown`), and run `Bun.Transpiler.scanImports` (+ `import type` scan) to compute the exact reachable file set across `packages/*`.
4. Copy the reachable non-test `.ts`/`.json` files into `vendor/t3/<pkg>/src/...` plus upstream `LICENSE` into `vendor/t3/LICENSE`.
5. Generate pruned `vendor/t3/<pkg>/package.json` files:
   - Keep only exports whose target file was copied.
   - Keep `"workspace:*"` dependencies for reached `@t3tools/*` packages.
   - Include **only** external npm dependencies actually imported by the copied files, resolving `"catalog:"` against upstream `pnpm-workspace.yaml` (and fail loudly if an unexpected new npm dependency appears, so heavy/native deps can never sneak in silently).
6. Emit `vendor/t3/tsconfig.base.json` (matching upstream flags minus `@effect/language-service`) and `vendor/t3/MANIFEST.json`.
7. Run `bun install` and `bun run typecheck` to validate the bump immediately.

---

## Open Questions / Risks

1. **Bun runtime compatibility of `client-runtime` is still unverified end-to-end:** This ticket verified workspace resolution, `catalog:`, direct `.ts` exports, and `gt-i18n` on Bun 1.4.5, but **actually executing** `client-runtime`'s Effect RPC / WebSocket (`effect/socket/Socket` + `Socket.WebSocketConstructor` with Bun's global `WebSocket` and `headers` option) against a live `t3 serve` Environment needs a dedicated runtime spike/ticket (tracked in ADR 0002's consequences).
2. **`gt-i18n` prerelease pin (`2.0.0-samsara.15`):** `client-runtime` imports `gt-i18n` in 109 files and pins a prerelease tag (`2.0.0-samsara.15`) that T3 excludes from `minimumReleaseAge` (`pnpm-workspace.yaml:430`). If `gt-i18n` ever unpublishes or changes its runtime fallback behavior, `t3-tui` could either keep the locked version in `bun.lock` or alias `gt-i18n` to a ~15-line local shim (`msg` / `mFallback`) since `t3-tui` v1 is English-only.
3. **Markdown rendering parity (`remark-math` & `micromark` patches):** If `t3-tui` excludes `./pull-request-markdown`, `remark-math` and `mdast-util-to-hast` drop out completely; if `t3-tui` later imports `shared/markdownPipeline` or `shared/markdownChunks` for native terminal markdown rendering, we should verify whether any of T3's 6 markdown patches (`pnpm-workspace.yaml:255-261`) are needed for correctness.
4. **Effect 4 strict single-copy invariant:** `effect` must remain pinned to the exact version in T3's `pnpm-workspace.yaml` (`4.2.0` at `v0.1.16`); if `t3-tui` ever adds another Effect package (e.g. `@effect/platform-bun`), it must match `effect`'s exact release line.
5. **Licensing & trademark when publishing later:** T3 Code's source is **MIT** (`/tmp/t3code-research/repo/LICENSE:1-21`), so vendoring with attribution is fully permitted, while `/tmp/t3code-research/repo/TRADEMARK.md` governs use of the T3 name/brand if `t3-tui` is published publicly later.
6. **Version mismatch UX when `orchestrationProtocolVersion` matches but `serverVersion` differs:** Because `client-runtime` only hard-blocks on `orchestrationProtocolVersion !== 2`, `t3-tui` should decide whether to show a non-blocking banner when an Environment's `serverVersion` is newer/older than `vendor/t3/MANIFEST.json`'s pinned release.
