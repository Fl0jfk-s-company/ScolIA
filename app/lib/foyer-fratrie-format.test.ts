import assert from "node:assert/strict";
import test from "node:test";
import {
  formatFratrieAgendaLine,
  FRATRIE_AGENDA_MAX,
  isFoyerDoublonCouvert,
  type DoublonResponsable,
} from "@/app/lib/foyer-fratrie-format";

const s = (id: string, prenom: string, nom: string, classe: string | null, status = "inscrit") => ({
  id,
  prenom,
  nom,
  classe,
  status,
});

test("formatFratrieAgendaLine — vide sans fratrie", () => {
  assert.equal(formatFratrieAgendaLine([]), "");
});

test("formatFratrieAgendaLine — triée, classe et préinscrit", () => {
  assert.equal(
    formatFratrieAgendaLine([
      s("2", "Tom", "Dupont", "6e", "preinscrit"),
      s("1", "Léa", "Dupont", "4B"),
      s("3", "Zoé", "Dupont", null),
    ]),
    "Fratrie chez nous : Léa DUPONT (4B), Tom DUPONT (préinscrit 6e), Zoé DUPONT",
  );
});

test("formatFratrieAgendaLine — limite les familles nombreuses", () => {
  const list = Array.from({ length: FRATRIE_AGENDA_MAX + 2 }, (_, i) =>
    s(String(i), `P${String(i).padStart(2, "0")}`, "Martin", null),
  );
  const line = formatFratrieAgendaLine(list);
  assert.ok(line.endsWith("et 2 autres"));
  assert.equal(line.split(", ").length, FRATRIE_AGENDA_MAX + 1);
});


const resp = (o: Partial<DoublonResponsable> = {}): DoublonResponsable => ({
  email: "mere@ex.fr",
  telephone: "06 12 34 56 78",
  userId: null,
  autoriteParentale: true,
  contactUrgence: true,
  peutRecuperer: false,
  payeur: false,
  ...o,
});
const old = (o: Partial<Parameters<typeof isFoyerDoublonCouvert>[0]> = {}) => ({
  nbEnfants: 1,
  adresse: "",
  hasAttachedData: false,
  responsables: [resp()],
  ...o,
});
const target = [resp({ email: "Mere@Ex.fr", telephone: "+33612345678" }), resp({ email: "pere@ex.fr" })];

test("doublon — préinscription couverte par le foyer cible", () => {
  assert.equal(isFoyerDoublonCouvert(old(), target), true);
});

test("doublon — refusé si compte famille, autre enfant, adresse ou données", () => {
  assert.equal(isFoyerDoublonCouvert(old({ responsables: [resp({ userId: "u1" })] }), target), false);
  assert.equal(isFoyerDoublonCouvert(old({ nbEnfants: 2 }), target), false);
  assert.equal(isFoyerDoublonCouvert(old({ adresse: "1 rue X" }), target), false);
  assert.equal(isFoyerDoublonCouvert(old({ hasAttachedData: true }), target), false);
});

test("doublon — refusé si e-mail, téléphone ou coche non couverts", () => {
  assert.equal(isFoyerDoublonCouvert(old({ responsables: [resp({ email: null })] }), target), false);
  assert.equal(isFoyerDoublonCouvert(old({ responsables: [resp({ email: "autre@ex.fr" })] }), target), false);
  assert.equal(isFoyerDoublonCouvert(old({ responsables: [resp({ telephone: "0700000000" })] }), target), false);
  assert.equal(isFoyerDoublonCouvert(old({ responsables: [resp({ peutRecuperer: true })] }), target), false);
  assert.equal(isFoyerDoublonCouvert(old({ responsables: [resp({ telephone: null })] }), target), true);
});
