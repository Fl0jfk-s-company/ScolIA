import assert from "node:assert/strict";
import test from "node:test";
import {
  chooseBlockReason,
  dureeForSpe,
  parseHoraire,
  slotsOverlap,
  splitRange,
  validateSelection,
  type SpeSlot,
} from "@/app/lib/spe-choix-rules";

const s = (id: string, spe: string, a: string, b: string): SpeSlot => ({
  id,
  spe,
  startsAt: `2026-12-10T${a}:00Z`,
  endsAt: `2026-12-10T${b}:00Z`,
});

test("chevauchement : bout à bout autorisé", () => {
  assert.equal(slotsOverlap(s("1", "A", "09:30", "10:00"), s("2", "B", "10:00", "10:30")), false);
  assert.equal(slotsOverlap(s("1", "A", "09:30", "10:30"), s("2", "B", "10:00", "11:00")), true);
});

test("refus : même spé, chevauchement, maximum", () => {
  const cur = [s("1", "SVT", "09:30", "10:00")];
  assert.match(chooseBlockReason(cur, s("2", "svt", "10:00", "10:30"), { maxChoix: 4 }) || "", /déjà choisi/);
  assert.match(chooseBlockReason(cur, s("3", "SES", "09:45", "10:15"), { maxChoix: 4 }) || "", /chevauche/);
  assert.equal(chooseBlockReason(cur, s("4", "SES", "10:00", "10:30"), { maxChoix: 4 }), null);
  const full = [s("a", "A", "09:00", "09:30"), s("b", "B", "09:30", "10:00"), s("c", "C", "10:00", "10:30"), s("d", "D", "10:30", "11:00")];
  assert.match(chooseBlockReason(full, s("e", "E", "11:00", "11:30"), { maxChoix: 4 }) || "", /4 choix/);
});

test("validation : minimum 4 bloquant", () => {
  const three = [s("a", "A", "09:00", "09:30"), s("b", "B", "09:30", "10:00"), s("c", "C", "10:00", "10:30")];
  const r = validateSelection(three, { minChoix: 4, maxChoix: 4 });
  assert.equal(r.ok, false);
  const four = [...three, s("d", "D", "10:30", "11:00")];
  assert.equal(validateSelection(four, { minChoix: 4, maxChoix: 4 }).ok, true);
  assert.equal(validateSelection([...four, s("e", "E", "11:00", "11:30")], { minChoix: 4, maxChoix: 4 }).ok, false);
});

test("horaires et découpage", () => {
  assert.deepEqual(parseHoraire("9h30-10h30"), { start: 570, end: 630 });
  assert.deepEqual(parseHoraire("9h30 - 12h30"), { start: 570, end: 750 });
  assert.equal(parseHoraire("n'importe quoi"), null);
  assert.equal(splitRange(570, 750, 30).length, 6);
  assert.equal(splitRange(630, 750, 60).length, 2);
  assert.equal(dureeForSpe("stss", 30, { STSS: 60 }), 60);
  assert.equal(dureeForSpe("SVT", 30, { STSS: 60 }), 30);
});
