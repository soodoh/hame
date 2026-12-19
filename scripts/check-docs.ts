#!/usr/bin/env bun
// Deterministic format check for GLOSSARY.md and docs/adr/, so reviewers need not re-derive the
// mechanical rules in .agents/skills/domain-modeling/GLOSSARY-FORMAT.md by hand:
//   1. Each glossary definition has at most two sentences.
//   2. Every **Term** inside a definition matches a defined entry (case-sensitive, plural `s` allowed).
//   3. No _Avoid_ word equals a defined term, and none appears twice (under one entry or two).
//   4. docs/adr/NNNN-*.md numbers are unique. Gaps are allowed: they mark deleted or superseded ADRs.
//   5. docs/roadmap.md table rows have no run of 2+ spaces before a `|`. Biome's markdown formatter is off for
//      that file (biome.json), so padding to column width would creep back by hand and bloat every row-edit diff.
// Always checks the whole repo state, whatever files a hook staged.
// Usage: bun scripts/check-docs.ts [repo-root]
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";

const MAX_SENTENCES = 2;

type Entry = {
	term: string;
	line: number;
	avoidLine: number;
	definition: string;
	avoid: string[];
};

const stripParentheticals = (text: string): string => {
	let previous: string;
	let current = text;
	do {
		previous = current;
		current = current.replace(/\([^()]*\)/g, "");
	} while (current !== previous);
	return current;
};

const parseEntries = (text: string): Entry[] => {
	const entries: Entry[] = [];
	const lines = text.split(/\r?\n/);
	for (let i = 0; i < lines.length; i++) {
		const header = /^\*\*(.+?)\*\*:\s*$/.exec(lines[i] ?? "");
		if (header?.[1] === undefined) continue;
		const definition: string[] = [];
		const line = i + 1;
		let avoid: string[] = [];
		let avoidLine = line;
		for (i++; i < lines.length && (lines[i] ?? "").trim() !== ""; i++) {
			const text = lines[i] ?? "";
			const avoidMatch = /^_Avoid_:\s*(.*)$/.exec(text);
			if (avoidMatch?.[1] !== undefined) {
				avoidLine = i + 1;
				avoid = stripParentheticals(avoidMatch[1])
					.split(",")
					.map((word) => word.trim().toLowerCase())
					.filter((word) => word !== "");
			} else {
				definition.push(text.trim());
			}
		}
		entries.push({
			term: header[1],
			line,
			avoidLine,
			definition: definition.join(" "),
			avoid,
		});
	}
	return entries;
};

const countSentences = (definition: string): number => {
	const plain = definition.replace(/`[^`]*`/g, "");
	const terminators = plain.match(/[.!?](?=\s|$)/g)?.length ?? 0;
	return Math.max(terminators, plain.trim() === "" ? 0 : 1);
};

export const checkGlossary = (text: string): string[] => {
	const errors: string[] = [];
	const at = (line: number): string => `GLOSSARY.md:${line}:`;
	const entries = parseEntries(text);
	const terms = new Set(entries.map((entry) => entry.term));

	for (const { term, line, definition } of entries) {
		const sentences = countSentences(definition);
		if (sentences > MAX_SENTENCES) {
			errors.push(
				`${at(line)} **${term}** has ${sentences} sentences; the limit is ${MAX_SENTENCES}`,
			);
		}
		for (const match of definition.matchAll(/\*\*(.+?)\*\*/g)) {
			const name = match[1] ?? "";
			const singular = name.endsWith("s") ? name.slice(0, -1) : undefined;
			if (
				!terms.has(name) &&
				!(singular !== undefined && terms.has(singular))
			) {
				errors.push(
					`${at(line)} **${term}** bolds **${name}**, which matches no defined entry (terms are case-sensitive)`,
				);
			}
		}
	}

	const termsByLowercase = new Map(
		[...terms].map((term) => [term.toLowerCase(), term]),
	);
	const owners = new Map<string, { term: string; line: number }[]>();
	for (const { term, avoidLine, avoid } of entries) {
		for (const word of avoid) {
			owners.set(word, [
				...(owners.get(word) ?? []),
				{ term, line: avoidLine },
			]);
		}
	}
	for (const [word, listedUnder] of owners) {
		const where = listedUnder
			.map(({ term, line }) => `${at(line)} under **${term}**`)
			.join("; ");
		const defined = termsByLowercase.get(word);
		if (defined !== undefined) {
			errors.push(
				`${where}: _Avoid_ word "${word}" is the defined term **${defined}**`,
			);
		}
		if (listedUnder.length > 1) {
			errors.push(
				`${where}: _Avoid_ word "${word}" is listed ${listedUnder.length} times`,
			);
		}
	}
	return errors;
};

export const checkAdrs = (fileNames: string[]): string[] => {
	const errors: string[] = [];
	const numbers = new Map<number, string[]>();
	for (const name of fileNames) {
		// Unnumbered files such as a README or template are not ADRs.
		if (!name.endsWith(".md") || !/^\d/.test(name)) continue;
		const match = /^(\d{4})-.+\.md$/.exec(name);
		if (match?.[1] === undefined) {
			errors.push(`docs/adr/${name}: name must look like NNNN-title.md`);
			continue;
		}
		const number = Number(match[1]);
		numbers.set(number, [...(numbers.get(number) ?? []), name]);
	}
	for (const [number, names] of numbers) {
		if (names.length > 1) {
			errors.push(
				`docs/adr: number ${String(number).padStart(4, "0")} is used by ${names.join(", ")}`,
			);
		}
	}
	return errors;
};

export const checkRoadmap = (text: string): string[] => {
	const errors: string[] = [];
	let inFence = false;
	const lines = text.split(/\r?\n/);
	for (let i = 0; i < lines.length; i++) {
		const line = lines[i] ?? "";
		if (/^\s*(```|~~~)/.test(line)) {
			inFence = !inFence;
			continue;
		}
		if (!inFence && line.startsWith("|") && / {2,}\|/.test(line)) {
			errors.push(
				`docs/roadmap.md:${i + 1}: table row pads a cell with 2+ spaces before a "|"; write compact cells (\`| a | b |\`, separator \`| --- | --- |\`)`,
			);
		}
	}
	return errors;
};

export const checkRepo = (root: string): string[] => {
	const errors: string[] = [];
	const glossaryPath = join(root, "GLOSSARY.md");
	if (existsSync(glossaryPath)) {
		errors.push(...checkGlossary(readFileSync(glossaryPath, "utf8")));
	} else {
		errors.push("GLOSSARY.md:1: file not found");
	}
	const adrDir = join(root, "docs", "adr");
	if (existsSync(adrDir)) {
		errors.push(...checkAdrs(readdirSync(adrDir)));
	}
	const roadmapPath = join(root, "docs", "roadmap.md");
	if (existsSync(roadmapPath)) {
		errors.push(...checkRoadmap(readFileSync(roadmapPath, "utf8")));
	}
	return errors;
};

if (import.meta.main) {
	const root = resolve(process.argv[2] ?? join(import.meta.dir, ".."));
	const errors = checkRepo(root);
	for (const error of errors) {
		console.error(`check-docs: ${error}`);
	}
	if (errors.length > 0) {
		console.error(`check-docs: ${errors.length} problem(s) found`);
		process.exit(1);
	}
	console.log(
		"check-docs: GLOSSARY.md, docs/adr and docs/roadmap.md are well-formed",
	);
}
