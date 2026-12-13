import assert from "node:assert/strict";
import test from "node:test";
import {
  blocageDecision,
  blocageReponse,
  demandeComplete,
  computeInvitationExpiry,
  couvertureCreneau,
  creneauxOverlap,
  endOfDayParis,
  hhmmToMinutes,
  isValidDateIso,
  isValidHHMM,
  isValidInvitationToken,
  statutDerive,
  validateCreneaux,
} from "@/app/lib/remplacements-rules";

test("HH:MM", () => {
  assert.ok(isValidHHMM("08:00"));
  assert.ok(isValidHHMM("23:59"));
  assert.ok(!isValidHHMM("24:00"));
  assert.ok(!isValidHHMM("8:00"));
  assert.ok(!isValidHHMM("08:60"));
  assert.equal(hhmmToMinutes("10:30"), 630);
  assert.equal(hhmmToMinutes("x"), null);
});

test("date ISO", () => {
  assert.ok(isValidDateIso("2026-12-11"));
  assert.ok(!isValidDateIso("2026-02-30"));
  assert.ok(!isValidDateIso("11/12/2026"));
});

test("chevauchement : bout à bout autorisé", () => {
  assert.ok(!creneauxOverlap({ debut: "08:00", fin: "09:00" }, { debut: "09:00", fin: "10:00" }));
  assert.ok(creneauxOverlap({ debut: "08:00", fin: "09:30" }, { debut: "09:00", fin: "10:00" }));
  assert.ok(creneauxOverlap({ debut: "08:00", fin: "12:00" }, { debut: "09:00", fin: "10:00" }));
});

test("validateCreneaux", () => {
  assert.equal(validateCreneaux([{ debut: "08:00", fin: "09:00" }, { debut: "09:00", fin: "10:00" }]), null);
  assert.match(validateCreneaux([])!, /au moins un/);
  assert.match(validateCreneaux([{ debut: "09:00", fin: "09:00" }])!, /après/);
  assert.match(validateCreneaux([{ debut: "9h", fin: "10:00" }])!, /invalides/);
  assert.match(
    validateCreneaux([{ debut: "08:00", fin: "10:00" }, { debut: "09:00", fin: "11:00" }])!,
    /chevauchent/,
  );
});

test("fin du jour à Paris : hiver (UTC+1) et été (UTC+2)", () => {
  assert.equal(endOfDayParis("2026-12-11").toISOString(), "2026-12-11T22:59:59.000Z");
  assert.equal(endOfDayParis("2026-07-01").toISOString(), "2026-07-01T21:59:59.000Z");
  // jour du changement d'heure (29 mars 2026 : passage à UTC+2 à 2h)
  assert.equal(endOfDayParis("2026-03-29").toISOString(), "2026-03-29T21:59:59.000Z");
  // 25 octobre 2026 : retour à UTC+1
  assert.equal(endOfDayParis("2026-10-25").toISOString(), "2026-10-25T22:59:59.000Z");
});

test("expiration : deadline si plus tôt", () => {
  const dl = new Date("2026-12-11T06:00:00Z");
  assert.equal(computeInvitationExpiry("2026-12-11", dl).getTime(), dl.getTime());
  const late = new Date("2026-12-12T06:00:00Z");
  assert.equal(computeInvitationExpiry("2026-12-11", late).toISOString(), "2026-12-11T22:59:59.000Z");
  assert.equal(computeInvitationExpiry("2026-12-11", null).toISOString(), "2026-12-11T22:59:59.000Z");
});

test("couverture", () => {
  assert.equal(couvertureCreneau({ disponibles: 0, attribues: 0 }), "aucun");
  assert.equal(couvertureCreneau({ disponibles: 2, attribues: 0 }), "disponibles");
  assert.equal(couvertureCreneau({ disponibles: 0, attribues: 1 }), "attribue");
});

test("statut dérivé", () => {
  const now = new Date("2026-12-11T10:00:00Z");
  assert.equal(statutDerive({ statut: "ouverte", date: "2026-12-11" }, now), "ouverte");
  assert.equal(statutDerive({ statut: "ouverte", date: "2026-12-10" }, now), "expiree");
  assert.equal(statutDerive({ statut: "ouverte", date: "2026-12-11", deadline: new Date("2026-12-11T09:00:00Z") }, now), "expiree");
  assert.equal(statutDerive({ statut: "annulee", date: "2026-12-12" }, now), "annulee");
  assert.equal(statutDerive({ statut: "pourvue", date: "2026-12-10" }, now), "pourvue");
});

test("blocage de réponse", () => {
  const now = new Date("2026-12-11T10:00:00Z");
  const ok = { statut: "ouverte", date: "2026-12-11" };
  const inv = { expiresAt: new Date("2026-12-11T22:59:59Z") };
  assert.equal(blocageReponse(ok, inv, now), null);
  assert.match(blocageReponse({ ...ok, statut: "annulee" }, inv, now)!, /annulée/);
  assert.match(blocageReponse({ ...ok, statut: "pourvue" }, inv, now)!, /pourvue/);
  assert.match(blocageReponse(ok, { expiresAt: new Date("2026-12-11T09:00:00Z") }, now)!, /expiré/);
});

test("format du jeton d'invitation", () => {
  assert.ok(isValidInvitationToken("abcdefghijklmnopqrstuv"));
  assert.ok(isValidInvitationToken("A-_0123456789abcdefghi"));
  assert.ok(!isValidInvitationToken("abcdefghijklmnopqrstu"));
  assert.ok(!isValidInvitationToken("abcdefghijklmnopqrstuvw"));
  assert.ok(!isValidInvitationToken("abcdefghijklmnopqrst.v"));
  assert.ok(!isValidInvitationToken(null));
});

test("décision partielle : decidedAt seul ne rend pas la demande pourvue", () => {
  const now = new Date("2026-12-11T10:00:00Z");
  assert.equal(statutDerive({ statut: "ouverte", date: "2026-12-11", decidedAt: new Date("2026-12-11T08:00:00Z") }, now), "ouverte");
  assert.equal(statutDerive({ statut: "pourvue", date: "2026-12-11", decidedAt: new Date("2026-12-11T08:00:00Z") }, now), "pourvue");
});

test("demandeComplete : tous les créneaux doivent avoir une personne", () => {
  assert.equal(demandeComplete(["a", "b"], ["a", "b", "a"]), true);
  assert.equal(demandeComplete(["a", "b"], ["a"]), false);
  assert.equal(demandeComplete(["a"], []), false);
  assert.equal(demandeComplete([], []), false);
});

test("blocage de décision : l'heure limite ne bloque pas, la fin du jour oui", () => {
  const ouverte = { statut: "ouverte", date: "2026-12-11" };
  assert.equal(blocageDecision(ouverte, new Date("2026-12-11T15:00:00Z")), null);
  assert.equal(blocageDecision({ statut: "pourvue", date: "2026-12-11" }, new Date("2026-12-11T15:00:00Z")), null);
  assert.match(blocageDecision(ouverte, new Date("2026-12-11T23:30:00Z"))!, /expiré/);
  assert.match(blocageDecision(ouverte, new Date("2026-12-12T08:00:00Z"))!, /expiré/);
  assert.match(blocageDecision({ statut: "annulee", date: "2026-12-11" }, new Date("2026-12-11T08:00:00Z"))!, /annulée/);
});
