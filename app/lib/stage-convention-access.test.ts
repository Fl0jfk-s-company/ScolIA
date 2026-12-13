import { test } from "node:test";
import assert from "node:assert/strict";
import {
  canViewStagePresence,
  conventionBelongsToChildren,
  conventionForStaff,
  redactConventionForParent,
  stageSignLinksForViewer,
} from "./stage-convention-access";
import { conventionVisibleToUser } from "./stage-referent";
import type { StageConvention } from "./stage-types";

const convention = {
  id: "conv_1",
  status: "signatures_pending",
  student: { firstName: "Léa", lastName: "Martin-Duval", className: "3e B", level: "3e", parent1Email: "mere@x.fr" },
  parentSignerEmail: "mere@x.fr",
  parent2SignerEmail: "pere@x.fr",
  studentAccessToken: "jeton-eleve",
  company: { name: "Atelier", address: "1 rue A", activity: "", tutorName: "T", tutorEmail: "tuteur@x.fr" },
  teacherReferent: { name: "P", email: "prof@x.fr", userId: "u-prof" },
  history: [{ at: "", by: "x", action: "CREATION" }],
  createdBy: { role: "staff", userId: "id-interne", name: "Agent Interne" },
  companyChangeRequest: { note: "note-correction" },
  scheduleChangeRequest: { note: "note-avenant" },
  discussion: { messages: [{ id: "m" }] },
  signatures: [
    { id: "1", role: "tuteur_entreprise", label: "Tuteur", status: "en_attente", signEmail: "tuteur@x.fr", signToken: "jeton-tuteur", signConfirmCode: "123456" },
    { id: "2", role: "parent", label: "Parent", status: "en_attente", signEmail: "pere@x.fr", signToken: "jeton-pere" },
    { id: "3", role: "professeur_referent", label: "Prof", status: "en_attente", signEmail: "prof@x.fr", signToken: "jeton-prof", paperUploadS3Key: "cle/secrete" },
  ],
} as unknown as StageConvention;

const child = { prenom: "Lea", nom: "MARTIN DUVAL", classe: "3eB", ine: "INE1" };

test("parent étranger refusé, même s'il porte le même nom dans une autre classe", () => {
  assert.equal(conventionVisibleToUser(convention, ["parent"], "autre@x.fr", "u-autre"), false);
  assert.equal(conventionBelongsToChildren(convention, []), false);
  assert.equal(conventionBelongsToChildren(convention, [{ ...child, prenom: "Tom" }]), false);
  assert.equal(conventionBelongsToChildren(convention, [{ ...child, classe: "4e A" }]), false);
});

test("parent légitime reconnu ; l'INE rattaché fait foi sur le nom", () => {
  assert.equal(conventionBelongsToChildren(convention, [child]), true);
  const attached = { ...convention, ocrMeta: { extractedAt: "", matchedEleveIne: "INE2" } };
  assert.equal(conventionBelongsToChildren(attached, [child]), false);
  // Homonyme sans INE : refusé.
  assert.equal(conventionBelongsToChildren(attached, [{ ...child, ine: null }]), false);
  assert.equal(conventionBelongsToChildren(attached, [{ ...child, prenom: "X", ine: "ine2" }]), true);
});

test("le parent ne reçoit ni jeton, ni code, ni donnée interne, ni adresse de responsable en clair", () => {
  const json = JSON.stringify(redactConventionForParent(convention));
  for (const secret of ["jeton-", "123456", "cle/secrete", "mere@x.fr", "pere@x.fr", "prof@x.fr", "CREATION", "id-interne", "Agent Interne", "note-"]) {
    assert.ok(!json.includes(secret), secret);
  }
});

test("secrétariat et direction : réponse inchangée avec tous les liens", () => {
  assert.equal(conventionForStaff(convention, ["administratif"]), convention);
  assert.equal(stageSignLinksForViewer(convention, ["administratif"], "a@x.fr").length, 3);
});

test("autre personnel : seulement son propre lien, aucun jeton dans la convention", () => {
  const links = stageSignLinksForViewer(convention, ["professeur"], "PROF@x.fr");
  assert.deepEqual(links.map((l) => l.role), ["professeur_referent"]);
  assert.ok(!JSON.stringify(conventionForStaff(convention, ["professeur"])).includes("jeton-"));
  assert.equal(stageSignLinksForViewer(convention, ["surveillant"], "").length, 0);
});

test("liste des présences en stage : personnel seulement", () => {
  assert.equal(canViewStagePresence(["parent"]), false);
  assert.equal(canViewStagePresence([]), false);
  assert.equal(canViewStagePresence(["parent", "professeur"]), true);
  assert.equal(canViewStagePresence(["cpe"]), true);
});
