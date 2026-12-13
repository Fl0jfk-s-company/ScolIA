import assert from "node:assert/strict";
import { test } from "node:test";
import { compareStartTimes, keepSourcedStartTime } from "./dashboard-week-sheet-time";
import {
  mergeWeeks,
  parseWeekHeaderStart,
  splitOcrByWeekSections,
  stripWeekendBlocks,
} from "./dashboard-week-sheet-week";

const W1 = "SEMAINE DU 30 NOVEMBRE AU 06 DÉCEMBRE 2026   Semaine B";
const W2 = "SEMAINE DU 7 AU 13 DÉCEMBRE 2026   Semaine A";

const OCR = [
  "--- Page 1 ---",
  `# ${W1}`,
  "LUNDI 30",
  "Semaine du goût au self",
  "MERCREDI 2",
  "--- Page 2 ---",
  `# ${W1}`,
  "JEUDI 3",
  "VENDREDI 4",
  "18h30 : conseil de classe",
  "| 5 SAMEDI | 6 DIMANCHE |",
  "Conférence forces et fragilités",
  "--- Page 3 ---",
  `**${W2}**`,
  "LUNDI 7",
  "--- Page 4 ---",
  W2,
  "VENDREDI 11",
  "## SAMEDI",
  "12",
  "DIMANCHE",
].join("\n");

test("les pages d'une même semaine sont réunies", () => {
  const sections = splitOcrByWeekSections(stripWeekendBlocks(OCR));
  assert.deepEqual(
    sections.map((s) => s.weekStart),
    ["2026-11-30", "2026-12-07"],
  );
  for (const part of ["LUNDI 30", "Semaine du goût", "JEUDI 3", "18h30"]) {
    assert.ok(sections[0].text.includes(part), part);
  }
  assert.ok(sections[1].text.includes("LUNDI 7"));
  assert.ok(sections[1].text.includes("VENDREDI 11"));
});

test("le week-end est retiré sans toucher à la suite", () => {
  const text = stripWeekendBlocks(OCR);
  assert.ok(!/SAMEDI|DIMANCHE|Conférence/.test(text));
  assert.ok(text.includes("--- Page 3 ---"));
});

test("une page sans en-tête et le texte avant le premier en-tête sont gardés", () => {
  const sections = splitOcrByWeekSections(`Agenda\n${W2}\nLUNDI\n--- Page 2 ---\nVENDREDI`);
  assert.equal(sections.length, 1);
  assert.ok(sections[0].text.startsWith("Agenda"));
  assert.ok(sections[0].text.endsWith("VENDREDI"));
});

test("dates d'en-tête, y compris au changement d'année", () => {
  assert.equal(parseWeekHeaderStart("Semaine du 1er au 5 février 2027"), "2027-02-01");
  assert.equal(parseWeekHeaderStart("Semaine du 28 décembre au 3 janvier 2027"), "2026-12-28");
});

test("deux résultats pour la même semaine sont additionnés", () => {
  const event = (day: "mon" | "thu", title: string) => ({ id: "x", day, startTime: "", title });
  const [week, ...rest] = mergeWeeks([
    { weekStart: "2026-11-30", events: [event("mon", "A")] },
    { weekStart: "2026-11-30", events: [event("thu", "B"), event("mon", "A")] },
  ]);
  assert.equal(rest.length, 0);
  assert.deepEqual(week.events.map((e) => e.title), ["A", "B"]);
  assert.equal(new Set(week.events.map((e) => e.id)).size, 2);
});

test("aucun horaire inventé, activités sans horaire en tête", () => {
  assert.equal(keepSourcedStartTime(undefined, ""), "");
  assert.equal(keepSourcedStartTime("8h00", "18h00 : conseil\n8h30 : bulletins"), "");
  assert.equal(keepSourcedStartTime("8h00", "8h00 : accueil"), "8h00");
  assert.equal(keepSourcedStartTime("08:00", "8h-9h : accueil"), "08:00");
  assert.equal(keepSourcedStartTime("9h30", ""), "9h30");
  assert.deepEqual(["10h30", "", "8h30"].sort(compareStartTimes), ["", "8h30", "10h30"]);
});
