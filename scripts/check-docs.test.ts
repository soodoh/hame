import { expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { checkAdrs, checkGlossary, checkRoadmap } from "./check-docs.ts";

const glossary = (...entries: string[]): string =>
	`# Ctx\n\nIntro.\n\n## Language\n\n### Group\n\n${entries.join("\n\n")}\n`;

const entry = (term: string, definition: string, avoid?: string): string =>
	`**${term}**:\n${definition}${avoid === undefined ? "" : `\n_Avoid_: ${avoid}`}`;

test("a clean glossary passes", () => {
	const text = glossary(
		entry("Order", "A request. It is placed.", "purchase"),
		entry("Invoice", "A bill for an **Order**s.", "bill (not a **Order**)"),
	);
	expect(checkGlossary(text)).toEqual([]);
});

test("rule 1: a definition over two sentences fails", () => {
	const text = glossary(entry("Order", "One. Two. Three."));
	const errors = checkGlossary(text);
	expect(errors).toHaveLength(1);
	expect(errors[0]).toContain("Order");
	expect(errors[0]).toContain("3 sentences");
});

test("glossary errors carry the 1-based line of the offending entry", () => {
	const text =
		"# Ctx\n\n**Order**:\nOne. Two. Three.\n_Avoid_: x\n\n**Bill**:\nA **Ghost**.\n_Avoid_: order\n";
	expect(checkGlossary(text)).toEqual([
		"GLOSSARY.md:3: **Order** has 3 sentences; the limit is 2",
		expect.stringContaining("GLOSSARY.md:7: **Bill** bolds **Ghost**"),
		expect.stringContaining("GLOSSARY.md:9: under **Bill**"),
	]);
});

test("rule 1: wrapped lines and bold terms count as one definition", () => {
	const text = glossary(entry("Order", "One that\nwraps. Two."));
	expect(checkGlossary(text)).toEqual([]);
});

test("rule 2: a bolded term with no entry fails", () => {
	const errors = checkGlossary(glossary(entry("Order", "Uses a **Ghost**.")));
	expect(errors).toHaveLength(1);
	expect(errors[0]).toContain("**Ghost**");
});

test("rule 2: case mismatch fails but a plural s passes", () => {
	const text = glossary(
		entry("Steady", "The daemon."),
		entry("Thread", "Run by **steady**."),
		entry("Run", "Many **Steadys** and **Threads**."),
	);
	const errors = checkGlossary(text);
	expect(errors).toHaveLength(1);
	expect(errors[0]).toContain("**steady**");
});

test("rule 3: an _Avoid_ word that is a defined term fails", () => {
	const text = glossary(
		entry("Pane", "A region."),
		entry("Terminal", "A shell.", "pane, tab"),
	);
	const errors = checkGlossary(text);
	expect(errors).toHaveLength(1);
	expect(errors[0]).toContain("pane");
	expect(errors[0]).toContain("Pane");
});

test("rule 3: an _Avoid_ word under two entries fails, qualifiers ignored", () => {
	const text = glossary(
		entry("Order", "A request.", "tab (when you mean an order), window"),
		entry("Invoice", "A bill.", "window, tab"),
	);
	const errors = checkGlossary(text);
	expect(errors).toHaveLength(2);
	expect(errors.join("\n")).toContain("tab");
	expect(errors.join("\n")).toContain("window");
});

test("rule 3: the same word twice under one entry fails", () => {
	const errors = checkGlossary(
		glossary(entry("Order", "A request.", "bill, bill")),
	);
	expect(errors).toHaveLength(1);
});

test("rule 3: commas inside a qualifier do not split the word", () => {
	const text = glossary(
		entry("Order", "A request.", "bill (a, b, c)"),
		entry("Invoice", "A bill.", "a"),
	);
	expect(checkGlossary(text)).toEqual([]);
});

test("rule 4: numbers must be unique", () => {
	const errors = checkAdrs(["0003-a.md", "0004-b.md", "0004-c.md"]);
	expect(errors).toHaveLength(1);
	expect(errors[0]).toContain("0004");
});

test("rule 4: gaps pass, since they mark deleted or superseded ADRs", () => {
	expect(checkAdrs(["0003-a.md", "0005-b.md"])).toEqual([]);
	expect(checkAdrs(["0003-a.md", "0004-b.md", "0006-c.md"])).toEqual([]);
	expect(checkAdrs(["0003-a.md", "0004-b.md", "0005-c.md"])).toEqual([]);
	expect(checkAdrs([])).toEqual([]);
});

test("rule 4: a duplicate number still fails next to a gap", () => {
	const errors = checkAdrs(["0003-a.md", "0005-b.md", "0005-c.md"]);
	expect(errors).toHaveLength(1);
	expect(errors[0]).toContain("0005");
});

test("rule 4: a numbered file that is not NNNN- fails, unnumbered ones are ignored", () => {
	expect(checkAdrs(["0003-a.md", "7-b.md"])).toHaveLength(1);
	expect(checkAdrs(["0003-a.md", "README.txt", "README.md"])).toEqual([]);
});

const table = (...rows: string[]): string =>
	`# Roadmap\n\nIntro.\n\n${rows.join("\n")}\n\nOutro.\n`;

test("rule 5: a compact roadmap table passes", () => {
	const text = table("| A | B |", "| --- | --- |", "| one | two words |");
	expect(checkRoadmap(text)).toEqual([]);
});

test("rule 5: a padded cell fails with its 1-based line", () => {
	const text = table("| A   | B |", "| --- | --- |", "| one | two |");
	expect(checkRoadmap(text)).toEqual([
		expect.stringContaining("docs/roadmap.md:5:"),
	]);
});

test("rule 5: a separator row padded with spaces fails", () => {
	const text = table("| A | B |", "| ---   | --- |");
	expect(checkRoadmap(text)).toEqual([
		expect.stringContaining("docs/roadmap.md:6:"),
	]);
});

test("rule 5: padding before the closing pipe fails", () => {
	expect(checkRoadmap(table("| A | B  |"))).toHaveLength(1);
});

test("rule 5: double spaces in prose, and between words inside a cell, pass", () => {
	const text = table("| A | B  c |", "| --- | --- |");
	expect(checkRoadmap(`${text}\nProse  with  gaps | and a pipe.\n`)).toEqual(
		[],
	);
});

test("rule 5: padded rows inside a code fence pass", () => {
	const text = "```\n| A   | B |\n```\n";
	expect(checkRoadmap(text)).toEqual([]);
});

test("the CLI checks a repo root and exits non-zero on a breach", () => {
	const root = mkdtempSync(join(tmpdir(), "check-docs-"));
	try {
		mkdirSync(join(root, "docs", "adr"), { recursive: true });
		writeFileSync(join(root, "docs", "adr", "0001-a.md"), "# a\n");
		writeFileSync(join(root, "GLOSSARY.md"), glossary(entry("Order", "A.")));
		const script = join(import.meta.dir, "check-docs.ts");
		const ok = Bun.spawnSync(["bun", script, root]);
		expect(ok.exitCode).toBe(0);
		writeFileSync(join(root, "docs", "adr", "0003-c.md"), "# c\n");
		expect(Bun.spawnSync(["bun", script, root]).exitCode).toBe(0);
		writeFileSync(join(root, "docs", "adr", "0003-d.md"), "# d\n");
		const bad = Bun.spawnSync(["bun", script, root]);
		expect(bad.exitCode).toBe(1);
		expect(bad.stderr.toString()).toContain("0003");
		rmSync(join(root, "docs", "adr", "0003-d.md"));
		writeFileSync(join(root, "docs", "roadmap.md"), table("| A | B |"));
		expect(Bun.spawnSync(["bun", script, root]).exitCode).toBe(0);
		writeFileSync(join(root, "docs", "roadmap.md"), table("| A   | B |"));
		const padded = Bun.spawnSync(["bun", script, root]);
		expect(padded.exitCode).toBe(1);
		expect(padded.stderr.toString()).toContain("docs/roadmap.md:5:");
	} finally {
		rmSync(root, { recursive: true, force: true });
	}
});
