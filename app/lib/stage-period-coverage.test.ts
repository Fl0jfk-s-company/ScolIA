import { test } from "node:test";
import assert from "node:assert/strict";
import { firstFreeRangeInPeriod } from "@/app/lib/stage-period-coverage";

// Deux semaines : du lundi 7 au vendredi 18 décembre 2026.
const period = { periodStart: "2026-12-07", periodEnd: "2026-12-18" };
const week1 = { periodStart: "2026-12-07", periodEnd: "2026-12-11" };
const week2 = { periodStart: "2026-12-14", periodEnd: "2026-12-18" };

test("stage en seconde semaine : la première reste libre", () => {
  assert.deepEqual(firstFreeRangeInPeriod(period, [week2]), week1);
});

test("stage en première semaine : la seconde reste libre", () => {
  assert.deepEqual(firstFreeRangeInPeriod(period, [week1]), week2);
});

test("deux stages couvrant tous les jours ouvrés : plus rien de libre", () => {
  assert.equal(firstFreeRangeInPeriod(period, [week1, week2]), null);
});

test("aucun stage : période entière libre", () => {
  assert.deepEqual(firstFreeRangeInPeriod(period, []), period);
});
