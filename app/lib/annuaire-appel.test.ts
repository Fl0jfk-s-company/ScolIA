import assert from "node:assert/strict";
import { test } from "node:test";
import {
  annuaireVersLignes,
  lignesVersAnnuaire,
  nettoyerAnnuaire,
  peutUtiliserAnnuaireAppel,
  questionDeRelance,
  rapprocherComptes,
  trouverCompte,
  type CompteAnnuaire,
  rechercherAnnuaire,
  versFiche,
  type AnnuaireEntree,
} from "@/app/lib/annuaire-appel";

// Annuaire fictif, propre au test (le vrai est saisi dans les Paramètres).
const A: AnnuaireEntree[] = nettoyerAnnuaire([
  { id: "dir-l", prenom: "Anne", nom: "Martin", fonction: "Directrice du lycée", groupe: "Direction", niveau: "lycee", poste: "4001" },
  { id: "dir-e", prenom: "Élise", nom: "Durand", fonction: "Directrice de l'école", groupe: "Direction", niveau: "École", poste: "4002", portable: "4003" },
  { id: "dir-c", prenom: "Sophie", nom: "Bernard", fonction: "Directrice du collège", groupe: "Direction", niveau: "college", poste: "4004", email: "S.Bernard@Exemple.fr" },
  { id: "sec-l", prenom: "Paul", nom: "Lefèvre", fonction: "Secrétariat lycée", groupe: "Administration", niveau: "lycee", poste: "4010" },
  { id: "sec-c", prenom: "Sarah", nom: "Petit", fonction: "Secrétariat collège", groupe: "Administration", niveau: "college", poste: "4011" },
  { id: "cpe-l", prenom: "Isabelle", nom: "Roux", fonction: "CPE", groupe: "Vie scolaire", niveau: "lycee", portable: "4020" },
  { id: "cpe-c", prenom: "Sylvain", nom: "Laquievre", fonction: "CPE 4e/3e", groupe: "Vie scolaire", niveau: "college", portable: "4021" },
  { id: "inf", prenom: "Ludmila", nom: "Morel", fonction: "Infirmière scolaire", groupe: "Santé", portable: "4030" },
  { id: "hamel", prenom: "Lise", nom: "Hamel", fonction: "Responsable des surveillants", groupe: "Vie scolaire", portable: "4031" },
  { id: "cdi", nom: "CDI", fonction: "Centre de documentation", poste: "4040" },
  { id: "info", nom: "Maintenance informatique", groupe: "Entretien", portable: "4050" },
  { id: "maint", nom: "Maintenance / Entretien", groupe: "Entretien", portable: "4051" },
  { id: "samu", nom: "SAMU", groupe: "Urgences", autre: "15" },
]);
const parId = (ids: string[]) => ids.map((id) => A.find((e) => e.id === id)!);

test("nettoyage : e-mail, niveau, lignes sans nom", () => {
  assert.equal(A.length, 13);
  assert.deepEqual(A.find((e) => e.id === "dir-c")!.emails, ["s.bernard@exemple.fr"]);
  assert.equal(A.find((e) => e.id === "dir-e")!.niveau, "ecole");
  const n = nettoyerAnnuaire([{ nom: "" }, { prenom: "X", email: "pas-un-mail" }, { id: "a", nom: "A" }, { id: "a", nom: "B" }]);
  assert.equal(n.length, 3);
  assert.deepEqual(n[0].emails, []);
  assert.notEqual(n[1].id, n[2].id);
});

test("nom seul, prénom + nom, nom mal dicté", () => {
  assert.deepEqual(rechercherAnnuaire("Bernard", A).ids, ["dir-c"]);
  assert.deepEqual(rechercherAnnuaire("je voudrais appeler Anne Martin", A).ids, ["dir-l"]);
  assert.deepEqual(rechercherAnnuaire("lakièvre", A).ids, ["cpe-c"]);
  assert.deepEqual(rechercherAnnuaire("Élise", A).ids, ["dir-e"]);
  assert.deepEqual(rechercherAnnuaire("Lise Hamel", A).ids, ["hamel"]);
});

test("directrice : trois réponses, relance école / collège / lycée", () => {
  for (const q of ["directrice", "le directeur"]) {
    const r = rechercherAnnuaire(q, A);
    assert.deepEqual([...r.ids].sort(), ["dir-c", "dir-e", "dir-l"], q);
  }
  const q = questionDeRelance("directrice", parId(["dir-l", "dir-e", "dir-c"]));
  assert.match(q, /école/);
  assert.match(q, /collège/);
  assert.match(q, /lycée/);
});

test("réponse à la relance parmi les candidates", () => {
  const parmi = ["dir-l", "dir-e", "dir-c"];
  assert.deepEqual(rechercherAnnuaire("lycée", A, parmi).ids, ["dir-l"]);
  assert.deepEqual(rechercherAnnuaire("celle du collège", A, parmi).ids, ["dir-c"]);
  assert.deepEqual(rechercherAnnuaire("primaire", A, parmi).ids, ["dir-e"]);
});

test("rôle + niveau en une phrase", () => {
  assert.deepEqual(rechercherAnnuaire("la directrice du lycée", A).ids, ["dir-l"]);
  assert.deepEqual(rechercherAnnuaire("CPE lycée", A).ids, ["cpe-l"]);
  assert.deepEqual(rechercherAnnuaire("la secrétaire du collège", A).ids, ["sec-c"]);
});

test("même service, rôles différents : relance par fonction puis réponse", () => {
  const C = nettoyerAnnuaire([
    { id: "v", prenom: "Valérie", nom: "V", fonction: "Responsable de la comptabilité", groupe: "Comptabilité" },
    { id: "b", prenom: "Anaïs", nom: "B", fonction: "Salaires et bulletins de paie", groupe: "Comptabilité" },
    { id: "d", prenom: "Cécile", nom: "D", fonction: "Commandes", groupe: "Comptabilité" },
  ]);
  const r = rechercherAnnuaire("la comptabilité", C);
  assert.deepEqual([...r.ids].sort(), ["b", "d", "v"]);
  assert.match(questionDeRelance("la comptabilité", C), /Pour quoi : « Responsable de la comptabilité », « Salaires et bulletins de paie » ou « Commandes » \?/);
  assert.deepEqual(rechercherAnnuaire("les bulletins de paie", C, r.ids).ids, ["b"]);
  assert.deepEqual(rechercherAnnuaire("pour une commande", C, r.ids).ids, ["d"]);
  assert.deepEqual(rechercherAnnuaire("mon salaire", C).ids, ["b"]);
  // « salaire » ne doit pas attraper « vie scolaire » quand le mot existe tel quel.
  assert.deepEqual(rechercherAnnuaire("mon salaire", [...C, ...A]).ids, ["b"]);
});

test("lieux et services", () => {
  assert.deepEqual(rechercherAnnuaire("infirmerie", A).ids, ["inf"]);
  assert.deepEqual(rechercherAnnuaire("le CDI", A).ids, ["cdi"]);
  assert.deepEqual(rechercherAnnuaire("maintenance informatique", A).ids, ["info"]);
});

test("rien trouvé", () => {
  assert.deepEqual(rechercherAnnuaire("zzzz", A).ids, []);
  assert.deepEqual(rechercherAnnuaire("je voudrais appeler", A).ids, []);
  assert.deepEqual(rechercherAnnuaire("directrice", []).ids, []);
});

test("fiche affichée : numéros, e-mail, urgence", () => {
  const f = versFiche(A.find((e) => e.id === "dir-e")!);
  assert.equal(f.nom, "Élise DURAND");
  assert.deepEqual(f.numeros.map((n) => n.type), ["poste", "portable"]);
  assert.equal(versFiche(A.find((e) => e.id === "samu")!).urgence, true);
  assert.deepEqual(versFiche(A.find((e) => e.id === "dir-c")!).emails, ["s.bernard@exemple.fr"]);
});

test("Excel : export puis import redonne la même liste", () => {
  const retour = lignesVersAnnuaire(annuaireVersLignes(A));
  assert.deepEqual(
    retour.map(({ id: _id, ...r }) => r),
    A.map(({ id: _id, ...r }) => r),
  );
  const imp = lignesVersAnnuaire([{ "Prénom": "Jean", NOM: "Test", "E-mail": "j@t.fr ; jean@autre.fr ; pas-un-mail", "Mots-clés": "a, b" }]);
  assert.deepEqual(imp[0].emails, ["j@t.fr", "jean@autre.fr"]);
  assert.deepEqual(imp[0].motsCles, ["a", "b"]);
});

test("accès : personnel oui, professeur seul non", () => {
  assert.equal(peutUtiliserAnnuaireAppel(["professeur"]), false);
  assert.equal(peutUtiliserAnnuaireAppel(["parent"]), false);
  assert.equal(peutUtiliserAnnuaireAppel(["eleve"]), false);
  assert.equal(peutUtiliserAnnuaireAppel([]), false);
  for (const r of ["direction_lycee", "administratif", "comptabilite", "cpe", "surveillant", "accueil", "admin"]) {
    assert.equal(peutUtiliserAnnuaireAppel([r]), true, r);
  }
  assert.equal(peutUtiliserAnnuaireAppel(["professeur", "cpe"]), true);
});

test("plusieurs e-mails + e-mail du compte lié, sans doublon", () => {
  const [e] = nettoyerAnnuaire([
    { id: "x", prenom: "Anne", nom: "Martin", emails: ["Anne@Ecole.fr", "anne@ecole.fr", "a.martin@lycee.fr"], compteId: "u1" },
  ]);
  assert.deepEqual(e.emails, ["anne@ecole.fr", "a.martin@lycee.fr"]);
  assert.equal(e.compteId, "u1");
  const f = versFiche(e, { email: "a.martin@lycee.fr", photo: "/api/avatars/u1?v=1" });
  assert.deepEqual(f.emails, ["a.martin@lycee.fr", "anne@ecole.fr"]);
  assert.equal(f.photo, "/api/avatars/u1?v=1");
  assert.equal(nettoyerAnnuaire([{ nom: "A", compteId: "../x" }])[0].compteId, "");
});

test("rapprochement avec les comptes ScolIA", () => {
  const comptes: CompteAnnuaire[] = [
    { id: "u-dona", prenom: "Anne-Marie", nom: "Dona", email: "am.dona@x.fr" },
    { id: "u-hm", prenom: "Florian", nom: "Hacqueville-Mathif", email: "f.h@x.fr" },
    { id: "u-bou", prenom: "Anaïs", nom: "Boutigny", email: "a.b@x.fr" },
    { id: "u-p1", prenom: "Pauline", nom: "Leblond", email: "p1@x.fr" },
    { id: "u-p2", prenom: "Pauline", nom: "Leblond", email: "p2@x.fr" },
  ];
  const E = nettoyerAnnuaire([
    { id: "1", prenom: "Anne-Marie", nom: "DONA" },
    { id: "2", prenom: "Florian", nom: "HACQUEVILLE-MATHI" },
    { id: "3", prenom: "Anais", nom: "BOUTIGNY" },
    { id: "4", prenom: "Pauline", nom: "LEBLOND" },
    { id: "5", prenom: "Sarah", nom: "VILLIER" },
    { id: "6", nom: "CDI" },
    { id: "7", prenom: "Anne", nom: "DONA" },
  ]);
  assert.equal(trouverCompte(E[0], comptes)?.id, "u-dona");
  assert.equal(trouverCompte(E[1], comptes)?.id, "u-hm");
  assert.equal(trouverCompte(E[2], comptes)?.id, "u-bou");
  assert.equal(trouverCompte(E[3], comptes), null); // deux comptes possibles : on ne choisit pas
  assert.equal(trouverCompte(E[4], comptes), null);
  assert.equal(trouverCompte(E[6], comptes)?.id, "u-dona"); // prénom partiel, un seul compte possible
  const r = rapprocherComptes(E, comptes);
  assert.equal(r.liees, 4);
  assert.equal(r.sansCompte, 2);
  assert.equal(r.entrees[5].compteId, "");
});
