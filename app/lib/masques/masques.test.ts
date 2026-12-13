import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import * as XLSX from "xlsx";
import { lireListe } from "@/app/lib/masques/liste";
import { DECOUPE, ENCOCHE, ouverture, positionEncoche } from "@/app/lib/masques/geometrie";
import { ajusterEtiquette, genererMasques, texteImprimable, LARGEUR_MAX_TEXTE } from "@/app/lib/masques/pdf";
import { canAccessIntranetPath } from "@/app/lib/intranet-modules";

const csv = (texte: string) => new TextEncoder().encode(texte);
const proche = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-9, `${a} ≠ ${b}`);

test("CSV : en-têtes sans casse ni accents, tri, classe « 3E1 » conservée", () => {
  const liste = lireListe(csv("﻿CLASSE;nom;PRENOM\n3E1;zola;émile\n3E1;Élan;ZOÉ\n3A;De La Tour;jean-pierre\n"), "l.csv");
  assert.deepEqual(liste.classes.map((c) => c.nom), ["3A", "3E1"]);
  assert.deepEqual(liste.classes[1]!.eleves, [{ nom: "ÉLAN", prenom: "Zoé" }, { nom: "ZOLA", prenom: "Émile" }]);
  assert.deepEqual(liste.classes[0]!.eleves, [{ nom: "DE LA TOUR", prenom: "Jean-Pierre" }]);
  assert.deepEqual(liste.avertissements, []);
});

test("CSV Windows-1252 à virgules et accents décomposés", () => {
  const octets = Uint8Array.from(Buffer.from("Classe,Nom,Prénom\n4B,Lefèvre,Chloé\n", "latin1"));
  assert.deepEqual(lireListe(octets, "l.csv").classes[0]!.eleves, [{ nom: "LEFÈVRE", prenom: "Chloé" }]);
  const mac = lireListe(csv("Classe;Nom;Prénom\n4B;Noël;Anaïs\n".normalize("NFD")), "l.csv");
  assert.deepEqual(mac.classes[0]!.eleves, [{ nom: "NOËL", prenom: "Anaïs" }]);
});

test("Excel : titre au-dessus du tableau, lignes incomplètes et doublons signalés", () => {
  const feuille = XLSX.utils.aoa_to_sheet(
    [["Liste des élèves"], [], ["Prénom", "Classe", "Nom"], ["Léa", "6C", "Martin"], ["", "6C", "Petit"], ["Léa", "6c", "Martin"]],
  );
  const classeur = XLSX.utils.book_new();
  XLSX.utils.book_append_sheet(classeur, feuille, "Eleves");
  const liste = lireListe(new Uint8Array(XLSX.write(classeur, { type: "array", bookType: "xlsx" })), "l.xlsx");
  assert.equal(liste.classes.length, 1);
  assert.equal(liste.classes[0]!.eleves.length, 2);
  assert.match(liste.avertissements[0]!, /incomplètes.*: 5\./);
  assert.match(liste.avertissements[1]!, /plusieurs fois/);
});

test("en-têtes absents : message clair", () => {
  assert.throws(() => lireListe(csv("a;b\n1;2\n"), "l.csv"), /Colonnes introuvables/);
});

test("géométrie : 48 encoches aux cotes du bac", () => {
  proche(DECOUPE.x, 1.5);
  proche(DECOUPE.y, 1.85);
  // Coordonnées relatives à la zone découpée.
  const rel = (rang: number) => {
    const p = positionEncoche(rang);
    return { feuille: p.feuille, x: p.x - DECOUPE.x, y: p.y - DECOUPE.y };
  };
  for (const [rang, feuille, x, y] of [[0, 0, 0.8, 1.5], [11, 0, 0.8, 23.5], [12, 0, 9.6, 1.5], [24, 1, 0.4, 1.5], [47, 1, 9.2, 23.5]] as const) {
    const p = rel(rang);
    assert.equal(p.feuille, feuille);
    proche(p.x, x);
    proche(p.y, y);
  }
  proche(DECOUPE.hauteur - (rel(47).y + ENCOCHE.hauteur), 1.5);
  proche(DECOUPE.largeur - (rel(47).x + ENCOCHE.largeur), 0.8);
  assert.throws(() => positionEncoche(48), RangeError);
});

test("découpes un peu plus grandes que la mousse, mêmes centres, dans la feuille", () => {
  for (let rang = 0; rang < 48; rang++) {
    const mousse = positionEncoche(rang);
    const trou = ouverture(rang);
    proche(trou.largeur, 8.2);
    proche(trou.hauteur, 1.3);
    proche(trou.x + trou.largeur / 2, mousse.x + ENCOCHE.largeur / 2);
    proche(trou.y + trou.hauteur / 2, mousse.y + ENCOCHE.hauteur / 2);
    assert.ok(trou.x > DECOUPE.x && trou.x + trou.largeur < DECOUPE.x + DECOUPE.largeur);
  }
});

test("étiquettes : rétrécissement, deux lignes, puis coupure signalée", () => {
  // Mesure factice : 0,02 cm par caractère et par point.
  const mesure = (t: string, taille: number) => t.length * taille * 0.02;
  assert.equal(ajusterEtiquette({ nom: "ROY", prenom: "Ana" }, mesure).taille, 11);
  const moyen = ajusterEtiquette({ nom: "A".repeat(25), prenom: "Bob" }, mesure);
  assert.ok(moyen.taille < 11 && moyen.taille >= 6 && moyen.lignes.length === 1);
  const long = ajusterEtiquette({ nom: "A".repeat(40), prenom: "B".repeat(20) }, mesure);
  assert.deepEqual([long.lignes.length, long.taille, long.raccourcie], [2, 6, false]);
  const enorme = ajusterEtiquette({ nom: "A".repeat(90), prenom: "Bob" }, mesure);
  assert.equal(enorme.raccourcie, true);
  for (const l of enorme.lignes) assert.ok(mesure(l, 6) <= LARGEUR_MAX_TEXTE);
});

test("PDF : 2 pages A4 par classe, même au-delà de 48 élèves", () => {
  const eleves = Array.from({ length: 50 }, (_, i) => ({ nom: `NOM${i}`, prenom: "Zoé" }));
  const { doc } = genererMasques([{ nom: "3A", eleves }, { nom: "3B", eleves: eleves.slice(0, 3) }]);
  assert.equal(doc.getNumberOfPages(), 4);
  proche(Math.round(doc.internal.pageSize.getWidth()), 21);
});

test("caractères hors Helvetica : accents gardés, autres signes retirés et signalés", () => {
  assert.equal(texteImprimable("ÉLOÏSE Œuvrard Ÿ’"), "ÉLOÏSE Œuvrard Ÿ’");
  assert.equal(texteImprimable("ŁUKASIEWICZ Şahin Đorđe"), "LUKASIEWICZ Sahin Dorde");
  const { retouches } = genererMasques([{ nom: "3A", eleves: [{ nom: "WIŚNIEWSKI", prenom: "Paweł" }] }]);
  assert.equal(retouches[0]!.simplifiee, true);
});

test("accès : personnel autorisé même avec des droits personnalisés, familles et élèves refusés", () => {
  const droits = { byRole: { professeur: { modules: [] } } };
  for (const role of ["professeur", "surveillant", "cpe", "accueil", "administratif", "direction_college"]) {
    assert.equal(canAccessIntranetPath("/masques", [role], false, droits), true, role);
  }
  for (const role of ["parent", "eleve"]) {
    assert.equal(canAccessIntranetPath("/masques", [role], false, null), false, role);
  }
});

test("la liste ne quitte pas le navigateur", () => {
  for (const f of ["app/(admin)/masques/page.tsx", "app/lib/masques/liste.ts", "app/lib/masques/pdf.ts"]) {
    assert.doesNotMatch(readFileSync(f, "utf8"), /\bfetch\(|sendBeacon|XMLHttpRequest|localStorage|sessionStorage|indexedDB|console\.\w+\(/, f);
  }
});
