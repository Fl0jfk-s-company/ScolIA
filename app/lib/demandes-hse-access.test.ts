import { test } from "node:test";
import assert from "node:assert/strict";
import {
  canAccessHseModule,
  canCancelHseDemand,
  canCreateHseOnBehalf,
  canViewHseDemand,
} from "./demandes-hse-access";
import { canAccessIntranetPath } from "./intranet-modules";

const demande = {
  status: "EN_ATTENTE",
  etablissement: "Lycée",
  createdBy: { userId: "prof-1" },
  submittedBy: { userId: "secretaire-1" },
};

test("HSE : un administratif peut atteindre l'API et déposer pour un enseignant", () => {
  assert.equal(canAccessIntranetPath("/api/demandes-hse", ["administratif"], false), true);
  assert.equal(canAccessIntranetPath("/api/demandes-hse", ["comptabilite"], false), true);
  assert.equal(canAccessHseModule(["administratif"]), true);
  assert.equal(canAccessHseModule(["comptabilite"]), true);
  assert.equal(canCreateHseOnBehalf(["administratif"]), true);
  assert.equal(canCreateHseOnBehalf(["professeur"]), false);
});

test("HSE : un parent ou un élève reste exclu", () => {
  assert.equal(canAccessIntranetPath("/api/demandes-hse", ["parent"], false), false);
  assert.equal(canAccessHseModule(["parent"]), false);
});

test("HSE : la demande déposée pour un prof est vue et annulable par le prof et le déposant seulement", () => {
  assert.equal(canViewHseDemand(demande, "prof-1", ["professeur"]), true);
  assert.equal(canViewHseDemand(demande, "secretaire-1", ["administratif"]), true);
  assert.equal(canViewHseDemand(demande, "secretaire-2", ["administratif"]), false);
  assert.equal(canCancelHseDemand(demande, "prof-1"), true);
  assert.equal(canCancelHseDemand(demande, "secretaire-1"), true);
  assert.equal(canCancelHseDemand(demande, "secretaire-2"), false);
});
