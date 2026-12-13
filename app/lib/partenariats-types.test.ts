import assert from "node:assert/strict";
import { test } from "node:test";
import {
  isoToDateTimeLocal,
  niveauCodeFromLabel,
  parseNotifyEmails,
  partenariatCsv,
  sanitizeFormDocuments,
  sanitizeFormQuestions,
  validateAnswers,
} from "./partenariats-types";

test("la date d'inscription reste identique après un aller-retour", () => {
  for (const iso of ["2026-01-15T08:30:00.000Z", "2026-07-15T23:45:00.000Z"]) {
    assert.equal(new Date(isoToDateTimeLocal(iso)).toISOString(), iso);
  }
  assert.equal(isoToDateTimeLocal(null), "");
  assert.equal(isoToDateTimeLocal("n'importe quoi"), "");
});

test("l'export neutralise les formules et garde les numéros", () => {
  const csv = partenariatCsv([["=1+1", "@x", "-2+3", "+cmd|x", "+33 6 12 34 56 78", 'a"b', "Léa"]]);
  assert.equal(csv, '﻿"\'=1+1";"\'@x";"\'-2+3";"\'+cmd|x";"+33 6 12 34 56 78";"a""b";"Léa"');
});

test("les questions sont nettoyées (intitulé vide, type inconnu, liste vide)", () => {
  const q = sanitizeFormQuestions([
    { id: "q1", label: "  Déjà volé ?  ", type: "oui_non", required: true },
    { id: "q2", label: "", type: "texte" },
    { id: "q1", label: "Doublon", type: "bizarre" },
    { id: "q4", label: "Taille", type: "choix", choices: [] },
    "pas un objet",
  ]);
  assert.deepEqual(
    q.map((x) => [x.id, x.label, x.type, x.required]),
    [
      ["q1", "Déjà volé ?", "oui_non", true],
      ["q1_2", "Doublon", "texte", false],
      ["q4", "Taille", "texte", false],
    ],
  );
  assert.equal(sanitizeFormDocuments([{ label: "Certificat", required: true }, { label: " " }]).length, 1);
});

test("les réponses obligatoires et les choix sont contrôlés", () => {
  const q = sanitizeFormQuestions([
    { id: "a", label: "Oui/non", type: "oui_non", required: true },
    { id: "b", label: "Taille", type: "choix", choices: ["S", "M"], required: false },
  ]);
  assert.match(validateAnswers(q, {}) || "", /manquante/);
  assert.match(validateAnswers(q, { a: "peut-être" }) || "", /invalide/);
  assert.match(validateAnswers(q, { a: "oui", b: "XXL" }) || "", /invalide/);
  assert.equal(validateAnswers(q, { a: "non", b: "M" }), null);
  assert.equal(validateAnswers(q, { a: "oui" }), null);
});

test("le niveau de la classe correspond aux niveaux de l'offre", () => {
  assert.equal(niveauCodeFromLabel("3e"), "3eme");
  assert.equal(niveauCodeFromLabel("2nde"), "2nde");
  assert.equal(niveauCodeFromLabel("Tle"), "terminale");
  assert.equal(niveauCodeFromLabel(null), null);
});

test("les personnes prévenues : adresses valides, sans doublon", () => {
  assert.deepEqual(parseNotifyEmails("a@x.fr, pas-une-adresse; A@x.fr b@y.fr"), ["a@x.fr", "b@y.fr"]);
});
