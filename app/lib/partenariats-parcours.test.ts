import assert from "node:assert/strict";
import { test } from "node:test";
import {
  addFamilyHash,
  buildToken,
  checkFamilyChoose,
  etapeStates,
  familyCanChange,
  generateSecret,
  hashSecret,
  parseToken,
  verifySecret,
} from "./partenariats-parcours";
import { formatDeadline, slugifyPartenariat } from "./partenariats-types";

const ID = "11111111-2222-3333-4444-555555555555";
const OFFRE = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";

test("jeton : aller-retour et refus d’un secret d’un autre usage", () => {
  const secret = generateSecret();
  const parsed = parseToken(buildToken(ID, secret));
  assert.deepEqual(parsed, { id: ID, secret });
  assert.ok(verifySecret("famille", [hashSecret("famille", secret)], secret));
  // Un lien partenaire ne vaut pas lien famille, et inversement.
  assert.equal(verifySecret("famille", [hashSecret("partenaire", secret)], secret), false);
  assert.equal(verifySecret("famille", [hashSecret("famille", generateSecret())], secret), false);
  assert.equal(parseToken("pas-un-jeton"), null);
  assert.equal(parseToken(`${ID}.court`), null);
  assert.equal(parseToken(null), null);
});

test("liens famille : les anciens restent valables, dans une limite", () => {
  let hashes: string[] = [];
  for (let i = 0; i < 70; i++) hashes = addFamilyHash(hashes, `h${i}`);
  assert.equal(hashes.length, 60);
  assert.equal(hashes[0], "h10");
  assert.equal(hashes.at(-1), "h69");
});

test("délai de changement d’un créneau", () => {
  const now = new Date("2027-01-10T12:00:00Z");
  assert.ok(familyCanChange("2027-01-17T12:00:00Z", 168, now));
  assert.equal(familyCanChange("2027-01-17T11:59:00Z", 168, now), false);
  assert.ok(familyCanChange("2027-01-10T12:30:00Z", 0, now));
  assert.equal(familyCanChange("n'importe quoi", 0, now), false);
});

test("choix d’un créneau par une famille", () => {
  const now = new Date("2027-01-10T12:00:00Z");
  const target = { status: "ouvert", startsAt: "2027-02-01T09:00:00Z", offreId: OFFRE };
  const base = {
    creneauxEnabled: true,
    inscriptionStatus: "validee" as const,
    deadlineHours: 168,
    target,
    offreId: OFFRE,
    current: null,
    targetId: "c2",
    now,
  };
  assert.deepEqual(checkFamilyChoose(base), { ok: true });
  assert.equal(checkFamilyChoose({ ...base, inscriptionStatus: "soumise" }).ok, false);
  assert.equal(checkFamilyChoose({ ...base, creneauxEnabled: false }).ok, false);
  assert.equal(checkFamilyChoose({ ...base, target: { ...target, status: "annule" } }).ok, false);
  assert.equal(checkFamilyChoose({ ...base, target: { ...target, offreId: "autre" } }).ok, false);
  assert.equal(
    checkFamilyChoose({ ...base, target: { ...target, startsAt: "2027-01-12T09:00:00Z" } }).ok,
    false,
  );
  // Créneau actuel trop proche : on ne peut plus en changer en ligne.
  assert.equal(
    checkFamilyChoose({
      ...base,
      current: { id: "c1", status: "ouvert", startsAt: "2027-01-13T09:00:00Z" },
    }).ok,
    false,
  );
  // Créneau actuel annulé : on peut en choisir un autre.
  assert.equal(
    checkFamilyChoose({
      ...base,
      current: { id: "c1", status: "annule", startsAt: "2027-01-13T09:00:00Z" },
    }).ok,
    true,
  );
});

test("calendrier : étapes passées, en cours, à venir", () => {
  const etapes = [{ id: "a" }, { id: "b" }, { id: "c" }];
  assert.deepEqual(etapeStates(etapes, "b"), ["passee", "en_cours", "a_venir"]);
  assert.deepEqual(etapeStates(etapes, null), ["a_venir", "a_venir", "a_venir"]);
});

test("libellés et adresses réservées", () => {
  assert.equal(formatDeadline(168), "7 jours");
  assert.equal(formatDeadline(36), "36 heures");
  assert.equal(slugifyPartenariat("Dossier"), "dossier-offre");
  assert.equal(slugifyPartenariat("BIA 2026"), "bia-2026");
});
