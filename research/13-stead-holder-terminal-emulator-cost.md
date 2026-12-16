# libghostty-vt in each PTY holder vs a raw byte ring: cost and feasibility (verified and corrected)

Putting a terminal emulator in each holder is feasible from Rust today. I re-ran every measurement and the numbers held within about 3%. libghostty-vt held 10k lines of scrollback in about 7 MB, or about 2.5 MB after its built-in compression. The pure-Rust `vt100` crate needed about 25 MB. A raw ring holds the same output in 0.9 MB, but replaying a truncated ring gave a wrong screen: wrong screen buffer, wrong modes, and escape-sequence fragments printed as text.

Two findings would change a recommendation:
- **Snapshot vs VT formatter:** libghostty-vt's binary snapshot restores both the primary and alternate screens and the title. Its VT formatter does not.
- **Linux support:** the `ghostty-vt` crate supports only macOS at runtime. On Linux it is built and tested in CI only.

Everything ran under `/tmp/stead-research/`: crate sources in `crates/`, benchmarks in `vtbench/`, the zmx test in `zmxbench/`, and Zig 0.17.1 in `zig/`. All processes I started have exited and the zmx sessions are killed.

## 1. libghostty-vt crates for Rust

Versions, dates and downloads come from the crates.io API (`/api/v1/crates/<name>`). Sources are the downloaded `.crate` files in `/tmp/stead-research/crates/`.

| Crate | Latest (date), downloads | Wraps | Build | License |
|---|---|---|---|---|
| `ghostty-vt` + `ghostty-vt-sys` (repo prabirshrestha/gpui-cn) | `0.9.0+ghostty-vt.1.0.1` (2026-11-14), about 24k | Official libghostty-vt `vt-1.0.1`, commit 108cacb (`GHOSTTY.lock`) | macOS, iOS, Windows-GNU: official prebuilt, sha256 checked, no Zig. **Linux: built from the source tarball with Zig 0.17**, Zig packages resolved from the release deps tarball (`ghostty-vt-sys/README.md`) | Apache-2.0; Ghostty is MIT (`LICENSE-GHOSTTY`) |
| `libghostty-vt` + `-sys` (uzaaft/libghostty-rs) | 0.2.2 (2026-09-28), about 241k (most) | Ghostty commit a887df42 (`build.rs:5-7`) | Zig, plus a `git clone` of Ghostty at build time (`build.rs:356-385`) | MIT OR Apache-2.0 |
| `ghostty-vt-rs-sys` (raw FFI only) | 0.4.0 (2026-12-10), about 7k | libghostty-vt 1.1.0, tag `vt-1.1.0` (README; `Cargo.toml [package.metadata.ghostty]`) | Third-party prebuilt `.a` fetched with `curl` from the maintainer's GitHub releases, sha256 pinned in `prebuilt.rs`. Targets: x86_64/aarch64 Linux (gnu and musl), aarch64-darwin, iOS, wasm32. Others, including x86_64-darwin, need Zig 0.17 (README) | MIT |

More on `ghostty-vt` / `ghostty-vt-sys`:
- **Maturity.** The README says the crate is "developed primarily for gpui-cn" and that "**macOS is the only supported runtime in this release; the others build in CI**."
- **Version churn.** Three releases in a month, each pinning a different Ghostty: 0.7.2 on 10-14, 0.8.0 on 10-28, 0.9.0 on 11-14.
- **No-Zig option on Linux.** `GHOSTTY_VT_LIB_DIR` links a prebuilt `libghostty-vt.a` that you supply, with no Zig and no download. You could build it once in CI.

herdr uses none of these crates. It has its own `crates/ghostty-vt` (`publish = false`) that builds the vendored source in `vendor/libghostty-vt`: version `1.3.2-HEAD-+44f2a44df` (`vendor/libghostty-vt/VERSION`) with local patches listed in `vendor/libghostty-vt.patches.md`. It needs Zig 0.16.0 (`crates/ghostty-vt/build.rs:105,114`, tag v0.9.5).

**Build cost (re-run).** A cold `cargo build --release --bin gvt` into a fresh target directory took **2m19s** on Linux x86_64 with 24 cores and Zig on `PATH`. Zig's global cache in `~/.cache/zig` may have been warm, so a truly clean build could take longer. Without `GHOSTTY_RELEASE_DIR`, the build needs network access to `release.files.ghostty.org`. On Linux the build-dependency `ureq` (rustls) pulls in `aws-lc-sys` (`cargo tree -i aws-lc-sys`). The binary was 3.3 MB, against 0.6 MB with `vt100`.

**Serialization API in libghostty-vt 1.0.1 (`ghostty-vt` 0.9.0):**

- **Formatter** (`fmt.rs`): output as Plain, VT or HTML.
  - Its VT extras are palette, modes, scrolling region, tabstops, pwd, keyboard, cursor, style, hyperlink, protection, kitty keyboard and charsets (`fmt.rs:39-51`). An optional selection can cover scrollback.
  - It formats only the **active screen** (`Formatter::new` doc, `fmt.rs:183`). **Tested** (`vtbench/src/bin/verify_snap.rs`): I replayed the VT output of a terminal sitting on the alternate screen into a fresh terminal. It came back on the alternate screen with the right modes, but after `1049l` the primary screen was empty and the title was lost.
  - **Tested on 1.0.1** (`verify_pwd.rs`): the pwd extra emits OSC 7 with a stray `\0`, and the cursor extra emits no DECSCUSR (cursor shape).
  - zmx works around these and more: it skips tabstops because restoring them corrupts the cursor position, strips mode 2026, re-emits the title and colour overrides, and serializes in two phases, scrollback then screen (`zmx src/terminal.zig:82-130,132-270`, tag v1.0.2). zmx calls Ghostty's Zig API at Ghostty 1.4.1-dev 53e55147 (`build.zig.zon:8`), not the C API.
- **Binary snapshot** (`snapshot.rs`, `ghostty_snapshot_encode`/`Decoder`):
  - It is "an ordered, CRC-protected binary record stream that holds everything needed to render and resume a terminal" (`snapshot.rs:3-5`).
  - **Tested:** a round trip kept the alternate screen, the modes and the title, and after `1049l` the primary screen content came back.
  - The decoder can restore history page by page (`Decoder::ready`/`next_page`).
  - **Requirement:** if the parser is mid-sequence, encoding fails with `GHOSTTY_INVALID_VALUE` unless continuation tracking (`set_continuation_max_bytes`) was enabled *before* that input arrived (`snapshot.rs:7-9`; `ghostty_snapshot_encode` doc). The encoder also needs exclusive access to the terminal.
  - Only libghostty-vt can consume the format. Absent from `libghostty-vt-sys` 0.2.2, which has no `ghostty_snapshot_*` functions; its only "snapshot" matches are about selection and grid refs.
  - herdr's `src/pane/kitty_keyboard.rs:1-4` says: "Remove once handoff restores panes from libghostty snapshots."
- **Scrollback compression:** `Terminal::compress`, Incremental (bounded, for idle callbacks) or Full (synchronous, "can stall on large scrollback") (`terminal.rs:456-463`).
- **Scrollback limits:** by bytes and/or lines, pruned in whole pages of about 400 KiB, and "almost always somewhat higher" than the line cap (`terminal.rs:748-772`).
  - The C setter's default byte limit is 10,000 bytes, rounded up to one page.
  - The Rust `TerminalOptions::default()` sets `max_scrollback` to 10,000,000 bytes, Ghostty's default (`terminal.rs:124-131`).

## 2. Memory and CPU (re-run)

**Method:** release builds of `/tmp/stead-research/vtbench`. RSS is `VmRSS` from `/proc/self/status`. The terminal is 80x24, fed SGR-coloured log lines of about 80 columns with CRLF endings: 10,024 lines, 902,160 bytes. Linux 6.12 x86_64, glibc.

| Process | RSS |
|---|---|
| Plain Rust `main` | 2.1 MB |
| Idle tokio, current_thread + `UnixListener` | 2.8 MB |
| Idle tokio, multi_thread(2) | 2.9 MB |
| ghostty-vt: empty terminal | 3.1–3.3 MB (+0.7 MB) |
| **ghostty-vt: 10k lines fed (9,428 scrollback rows kept)** | **9.9–10.1 MB** (≈ +6.8 MB) |
| ghostty-vt: same, then `compress(Full)` (1.8 ms) | **5.55 MB** total (1.9 MB anonymous) |
| ghostty-vt: 50k lines fed, 10k-line cap (9,867 rows kept) | 10.6 MB |
| **vt100 0.18.1: 10k scrollback rows** | **27.6 MB** (≈ +25.5 MB) |
| zmx daemon, idle bash session | 4.7 MB (bash child 4.2 MB) |
| zmx daemon, about 9.6k lines from the same generator (`zmx history` = 9,643 lines) | 13.5 MB |

zmx details:
- Default cap is 10,000 lines (`src/cfg.zig:12`), with no byte cap (`src/loop.zig:243-244`).
- Release builds use ReleaseSafe (`build.zig:203,208`). Whether the local binary I measured was built that way is unverified: it is 16 MB and has debug sections.

ghostty-vt CPU and size, 10k-line case:
- **Parse:** 139–144 MB/s (6.3–6.5 ms) on the 0.9 MB input; 320 MB/s on 4.5 MB.
- **VT format of screen plus scrollback:** 954,562 bytes in 2.6–2.7 ms.
- **Binary snapshot:** 2,677,489 bytes in 2.3–2.4 ms, about 3× the raw input. Decode took 5.6 ms.
- **Peak:** RSS high-water mark reached about 20.4 MB during format + snapshot + decode, because decode builds a second terminal. After dropping everything, RSS stayed at about 12 MB (allocator retention).
- **Retained rows:** 9,428 against a 10,000-line cap, which is *below* the documented "almost always higher". On 50k lines it kept 9,867.

vt100 details:
- `Cell` is 32 bytes, asserted at `src/cell.rs:17`, and is allocated for every column of every row. 80 × 10k × 32 B = 25.6 MB, which matches the measurement.
- shpool documents the same overhead and offers `vt100_output_spool_width` (`libshpool/src/config.rs:266-273`, v0.11.7).
- `contents_formatted`/`state_formatted` cover only the visible screen (`src/screen.rs:318-324`).
- `contents_diff`/`state_diff` exist. 0.18.0 added `Callbacks::on_scroll` for streaming capture of rows leaving scrollback, in "basic formatted" form only (CHANGELOG).
- DECSET handles only 1, 6, 9, 25, 47, 1000/1002/1003/1005/1006, 1049 and 2004; the rest go to `unhandled` (`src/screen.rs:1373-1405`). So there is no 2026, 1004, DECAWM or kitty keyboard.
- OSC dispatch covers 0/1/2/52 only, through callbacks (`src/perform.rs:189-219`). SI/SO charsets are ignored (`src/perform.rs:25-27`).

## 3. Why replaying a truncated raw ring gives the wrong screen

**Demonstration (re-run).** `vtbench/src/bin/ringreplay.rs` runs against ghostty-vt. The stream: enter the alternate screen (1049h), hide the cursor, enable bracketed paste, paint 24 rows once, then send 20k status-line-only updates.

- **Full stream:** `Alternate`, bracketed paste on, cursor hidden, first row is the painted document.
- **Last 64 KiB only:** `Primary`, bracketed paste off, cursor visible, first row `";60H tick 017740 "`. The cut fell inside a CSI, so its tail printed as text. With 3 more bytes the first row is `"[24;60H tick 017740 "`. The body rows are blank because they were painted before the cut.

What goes wrong:
- Modes and screen selection set before the cut are lost.
- Content that a TUI drew once and then only diffed is lost.
- A cut inside an escape sequence prints the rest of that sequence as literal text.

**How zmx handles it:** it avoids replay. Every PTY byte goes to ghostty-vt, which sends a snapshot when a client re-attaches (`docs/posts/architecture.md:29-44`). zmx sends the formatter's VT output of the *active screen* (§1), so the primary screen is not restored while an app is on the alternate screen.

**How T3 handles it** (`apps/server/src/terminal/Manager.ts`, v0.1.16). T3 stores *sanitized, UTF-8-decoded text*, not raw bytes.
- **Limits:** `DEFAULT_HISTORY_LINE_LIMIT = 5_000` and `DEFAULT_HISTORY_BYTE_LIMIT = 8 MiB` (lines 113-114).
- **Trimming:** `BoundedTerminalHistory` tracks the parser state at the first retained unit (line 1212). After trimming it drops bytes until the sequence it cut through ends: "A cut inside a control sequence would replay the rest of it as text" (lines 1355-1359).
- **Reading from disk:** `readHistoryTail` scans the skipped prefix of the file to recover the parser state, and skips UTF-8 continuation bytes (lines 2922-2963).
- **Queries:** reply-provoking queries are stripped when history is ingested (lines 1470-1525): DSR/CPR, DA, DECRQM, XTVERSION, the kitty-keyboard query, DECRQSS/XTGETTCAP, OSC 10/11/12 queries and OSC 4 palette queries.
- **Cold restore:** this runs only when no live session exists (line 3923ff).
  - `neutralizeInheritedHistory` appends an exit from the alternate screen matching the last 47/1047/1049 it saw, then `INHERITED_INPUT_RESET` (lines 1424-1462).
  - The reset pops kitty keyboard flags and turns off modes 1, 9, 66, 67, 1000-1006, 1015 and 2004. It also forces 25/1035/1036 on and resets modifyOtherKeys.
- **Unfinished sequence:** a snapshot carries either the unfinished sequence (capped at 4 KiB) or a `historySequenceState` (lines 1642-1690).

So T3 makes replay safe to parse and resets input modes. It cannot recover screen content or modes set before the retained window. Its cold path shows dead history, not a live process.

## 4. Prior art for spooling to disk

- **T3 terminal history:** append log, rewritten in full once it would exceed 2× `maxBytes` (`Manager.ts` `persistenceUpdate`, lines 1382-1410).
- **T3 provider event log:** `provider/EventNdjsonLogger.ts` writes NDJSON.
  - Limits: 10 MiB × 10 files, 512 MiB total, 14-day age, 1 s batching, 1 MiB / 512-record flushes, 64 Ki-character record cap (lines 31-45).
  - It is lossy by design: `shouldPersistProviderEvent` drops transient deltas such as `content.delta` and `item/agentMessage/delta` (lines 49-60, 195-205).
  - It is an observability log, not a recovery spool.
- **systemd-journald:**
  - Stores copies of service stdout/stderr stream fds in the service manager, so `systemctl restart` keeps them connected.
  - Stopping journald terminates them, and later writes get EPIPE.
  - It splits streams into records at `\n` and NUL, and accepts at most 4096 streams.
  - Source: `man/systemd-journald.service.xml:108-147` in the local systemd clone; systemd-journald.service(8).
- **Claude Code transcripts:** session JSONL files exist under `~/.claude/projects/<cwd-slug>/<uuid>.jsonl` (seen on this machine). I did not check their format or completeness.

## Unverified

- Behaviour on macOS and aarch64 Linux. Only x86_64 Linux was built and measured. Note the `ghostty-vt-sys` README calls Linux CI-only.
- Whether official libghostty-vt releases ship Linux prebuilts. `GHOSTTY.lock` lists only the xcframework and Windows zips. Guessed Linux file names returned 404 while the Windows zip returned 200, so probably not, but the guess is inconclusive.
- The `ghostty-vt-rs-sys` prebuilt path: not built, and the binaries' provenance is unreviewed.
- RSS with alternate-screen apps, wide terminals, heavy styles or graphemes, Kitty graphics, or Incremental compression. Steady-state RSS or fragmentation over long sessions, and whether compressed pages grow again when accessed.
- Whether the measured zmx binary was ReleaseSafe. How allocator and build-mode differences affect comparing zmx with the Rust numbers.
- zmx's tabstop/cursor workaround has not been re-tested on 1.0.1. The pwd NUL and missing cursor shape were re-tested and confirmed.
- vt100's handling of the rest of SGR (for example 58) and of scrolling regions with scrollback. The `panoptes-vt100` fork claims fixes.
- Claude Code transcript format and completeness. pi's on-disk session location: it is not under `~/.pi/agent/sessions`.

## Verification notes

1. **Benchmarks re-run:** all RSS and timing figures reproduced within about 3%. Corrected the table values: plain main 2.1, tokio 2.8/2.9, vt100 27.6, compress 1.8 ms → 5.55 MB, zmx 4.7/13.5, parse 139–144 MB/s. Added the 50k retained-row count (9,867) and the post-drop RSS of 12 MB.
2. **Omission added:** the `ghostty-vt-sys` README states "macOS is the only supported runtime in this release". Also added the release churn and the `GHOSTTY_VT_LIB_DIR` no-Zig option.
3. **Snapshot coverage:** "binary snapshot covers both screens" moved from Unverified to verified by test (`verify_snap.rs`). New finding: the VT formatter loses the primary screen and the title when the terminal is on the alternate screen.
4. **Snapshot failure mode added:** encoding fails mid-sequence unless continuation tracking was enabled beforehand.
5. **zmx formatter gaps:** these came from zmx comments against Ghostty 1.4.1-dev (Zig API), not 1.0.1. I re-tested the pwd NUL and the missing DECSCUSR on 1.0.1 and confirmed both. Fixed the citation ranges.
6. **`libghostty-vt-sys` "0 matches":** reworded. The bindings contain "snapshot" 23 times (selection and grid-ref docs) but no `ghostty_snapshot_*` API.
7. **"Bytes limit defaults to 10,000":** clarified as the C setter's default. The Rust `TerminalOptions` default is 10 MB.
8. **herdr:** the vendored source is `vendor/libghostty-vt` with local patches; `crates/ghostty-vt` only builds it.
9. **T3:** stores sanitized decoded text, not raw bytes. Cold restore applies only when no live session exists. Extended the query-strip and reset lists and adjusted line numbers.
10. **journald:** added record splitting at newline/NUL and the 4096-stream limit, so it is not a byte-faithful spool.
11. **Build:** cold build re-timed at 2m19s; the aws-lc-sys chain was confirmed with `cargo tree`. Added crates.io download counts.
12. **zmx build mode:** ReleaseSafe is confirmed for the release config only, not for the binary I measured.

New test files: `/tmp/stead-research/vtbench/src/bin/verify_snap.rs` and `/tmp/stead-research/vtbench/src/bin/verify_pwd.rs`.