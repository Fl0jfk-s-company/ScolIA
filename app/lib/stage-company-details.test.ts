import { test } from "node:test";
import assert from "node:assert/strict";
import { describeCompanyDetailsChanges, parseCompanyDetails } from "./stage-company-details";

const current = { name: "Dupont SARL", address: "1 rue A", city: "Rouen", activity: "Menuiserie" };

test("garde les champs non saisis et décrit la différence", () => {
  const r = parseCompanyDetails({ city: " Le Havre " }, current);
  assert.ok(r.ok);
  assert.equal(r.details.name, "Dupont SARL");
  assert.equal(describeCompanyDetailsChanges(current, r.details), "Ville : Rouen → Le Havre");
});

test("refuse une saisie identique, un nom vide ou un SIRET incomplet", () => {
  assert.equal(parseCompanyDetails({ ...current }, current).ok, false);
  assert.equal(parseCompanyDetails({ name: "  " }, current).ok, false);
  assert.equal(parseCompanyDetails({ siret: "123" }, current).ok, false);
});

test("accepte un SIRET avec espaces et tolère un ancien SIRET mal formé non modifié", () => {
  const r = parseCompanyDetails({ siret: "123 456 789 00012" }, current);
  assert.ok(r.ok);
  assert.equal(r.details.siret, "12345678900012");
  assert.ok(parseCompanyDetails({ city: "Caen" }, { ...current, siret: "123" }).ok);
});
