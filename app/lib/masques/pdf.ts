/** PDF des masques : 2 pages A4 portrait par classe. Généré dans le navigateur. */
import { jsPDF } from "jspdf";
import type { Classe, Eleve } from "./liste";
import { CAPACITE, DECOUPE, ENCOCHE, PAGE, PAR_FEUILLE, ouverture, positionEncoche } from "./geometrie";

export const TAILLE_MAX_PT = 11;
export const TAILLE_MIN_PT = 6;
export const LARGEUR_MAX_TEXTE = 5.8;
/** Helvetica, intégrée au format PDF, comme les autres PDF de l’application. */
const POLICE = "helvetica";
const CM_PAR_POINT = 2.54 / 72;

export type Etiquette = { lignes: string[]; taille: number; raccourcie: boolean };
export type Retouche = { classe: string; eleve: string; raccourcie: boolean; simplifiee: boolean };

/** Caractères connus d’Helvetica dans un PDF (Windows-1252). */
const IMPRIMABLE = /^[ -~ -ÿ€‚ƒ„…†‡ˆ‰Š‹ŒŽ‘’“”•–—˜™š›œžŸ]$/;
/** Lettres que la décomposition Unicode ne sépare pas de leur signe. */
const REMPLACEMENTS: Record<string, string> = { Ł: "L", ł: "l", Đ: "D", đ: "d", Ħ: "H", ħ: "h", ı: "i", "‐": "-", "‑": "-", ʼ: "’" };

/** Les accents français sont conservés ; « Ł » ou « ć » perdent leur signe au lieu de sortir illisibles. */
export function texteImprimable(texte: string): string {
  return Array.from(texte, (c) => {
    if (IMPRIMABLE.test(c)) return c;
    const base = REMPLACEMENTS[c] ?? c.normalize("NFD").replace(/[̀-ͯ]/g, "");
    return Array.from(base).every((b) => IMPRIMABLE.test(b)) ? base : "?";
  }).join("");
}

type Mesure = (texte: string, taille: number) => number;

/** Coupe en deux après une espace ou un trait d’union, au plus équilibré. */
function couperEnDeux(texte: string, largeur: Mesure): [string, string] | null {
  let meilleur: [string, string] | null = null;
  let score = Infinity;
  for (let i = 1; i < texte.length; i++) {
    if (texte[i - 1] !== " " && texte[i - 1] !== "-") continue;
    const paire: [string, string] = [texte.slice(0, i).trim(), texte.slice(i).trim()];
    const max = Math.max(...paire.map((l) => largeur(l, TAILLE_MIN_PT)));
    if (max < score) [meilleur, score] = [paire, max];
  }
  return meilleur;
}

function tronquer(texte: string, largeur: Mesure): string {
  if (largeur(texte, TAILLE_MIN_PT) <= LARGEUR_MAX_TEXTE) return texte;
  let court = texte;
  while (court.length > 1 && largeur(`${court}…`, TAILLE_MIN_PT) > LARGEUR_MAX_TEXTE) court = court.slice(0, -1);
  return `${court.trimEnd()}…`;
}

/**
 * Une ligne de 11 à 6 pt ; au-delà, deux lignes à 6 pt (elles tiennent dans le cm disponible),
 * et en tout dernier recours une coupure signalée par « … ».
 */
export function ajusterEtiquette({ nom, prenom }: Eleve, largeur: Mesure): Etiquette {
  const texte = `${nom} ${prenom}`;
  for (let taille = TAILLE_MAX_PT; taille >= TAILLE_MIN_PT; taille -= 0.25) {
    if (largeur(texte, taille) <= LARGEUR_MAX_TEXTE) return { lignes: [texte], taille, raccourcie: false };
  }
  const brutes = couperEnDeux(texte, largeur) ?? [texte];
  const lignes = brutes.map((l) => tronquer(l, largeur));
  return { lignes, taille: TAILLE_MIN_PT, raccourcie: lignes.some((l, i) => l !== brutes[i]) };
}

/** Flèche ↓ tracée (indépendante des caractères présents dans la police). */
function fleche(doc: jsPDF, x: number, milieu: number) {
  const haut = milieu - 0.17;
  const bas = milieu + 0.17;
  doc.setLineWidth(0.03);
  doc.line(x, haut, x, bas - 0.08);
  doc.triangle(x - 0.09, bas - 0.13, x + 0.09, bas - 0.13, x, bas, "F");
}

function habillerPage(doc: jsPDF, classe: string, feuille: 0 | 1, nonPlaces: number) {
  // Contour de découpe
  doc.setDrawColor(0);
  doc.setLineWidth(0.02);
  doc.setLineDashPattern([0.25, 0.15], 0);
  doc.rect(DECOUPE.x, DECOUPE.y, DECOUPE.largeur, DECOUPE.hauteur);
  doc.setLineDashPattern([], 0);

  // Marge haute : classe et numéro de feuille
  doc.setFontSize(13);
  const cote = feuille === 0 ? "gauche" : "droite";
  doc.text(`Classe ${classe} — Feuille ${feuille + 1}/2 (${cote})`, PAGE.largeur / 2, 1.05, {
    align: "center",
    maxWidth: DECOUPE.largeur,
  });
  if (nonPlaces > 0) {
    doc.setFontSize(9);
    doc.setTextColor(180, 0, 0);
    doc.text(
      `ATTENTION : classe de plus de ${CAPACITE} élèves, ${nonPlaces} sans encoche sur ce masque.`,
      PAGE.largeur / 2,
      1.55,
      { align: "center" },
    );
    doc.setTextColor(0);
  }

  // Dans la zone découpée, au-dessus des premiers noms : chaque feuille reste identifiable après découpe.
  doc.setFontSize(10);
  doc.text(`Classe ${classe} — ${cote} (${feuille + 1}/2)`, PAGE.largeur / 2, DECOUPE.y + 0.32, {
    align: "center",
    baseline: "middle",
    maxWidth: DECOUPE.largeur - 1,
  });

  // Marge basse : témoin d’échelle
  const debut = (PAGE.largeur - 10) / 2;
  const y = DECOUPE.y + DECOUPE.hauteur + 0.55;
  doc.setLineWidth(0.02);
  doc.line(debut, y, debut + 10, y);
  doc.line(debut, y - 0.15, debut, y + 0.15);
  doc.line(debut + 10, y - 0.15, debut + 10, y + 0.15);
  doc.setFontSize(8);
  doc.text("Imprimer à 100 % (taille réelle). Ce trait doit mesurer exactement 10 cm.", PAGE.largeur / 2, y + 0.5, {
    align: "center",
  });
}

export function genererMasques(classes: Classe[]): { doc: jsPDF; retouches: Retouche[] } {
  const doc = new jsPDF({ unit: "cm", format: "a4", orientation: "portrait", compress: true });
  doc.setFont(POLICE, "bold");
  doc.viewerPreferences({ PrintScaling: "None" });

  const largeur: Mesure = (texte, taille) => {
    doc.setFontSize(taille);
    // jsPDF compte « Œ » et « œ » 0,56 em au lieu de leur chasse réelle : on ajoute l’écart.
    const manque = Array.from(texte).reduce((total, c) => total + (c === "Œ" ? 0.44 : c === "œ" ? 0.384 : 0), 0);
    return doc.getTextWidth(texte) + manque * taille * CM_PAR_POINT;
  };

  const retouches: Retouche[] = [];
  classes.forEach((classe, indice) => {
    const titre = texteImprimable(classe.nom);
    const places = classe.eleves.slice(0, CAPACITE);
    for (const feuille of [0, 1] as const) {
      if (indice > 0 || feuille > 0) doc.addPage("a4", "portrait");
      habillerPage(doc, titre, feuille, classe.eleves.length - places.length);

      // Encoche attribuée : pointillés, à évider. Encoche libre : trait gris continu, à laisser fermée.
      for (let rang = feuille * PAR_FEUILLE; rang < (feuille + 1) * PAR_FEUILLE; rang++) {
        const { x, y } = positionEncoche(rang);
        const eleve = places[rang];
        doc.setLineWidth(0.02);
        doc.setDrawColor(eleve ? 0 : 190);
        doc.setLineDashPattern(eleve ? [0.2, 0.12] : [], 0);
        const trou = ouverture(rang);
        doc.rect(trou.x, trou.y, trou.largeur, trou.hauteur);
        doc.setLineDashPattern([], 0);
        doc.setDrawColor(0);
        if (!eleve) continue;
        const imprime = { nom: texteImprimable(eleve.nom), prenom: texteImprimable(eleve.prenom) };
        const simplifiee = imprime.nom !== eleve.nom || imprime.prenom !== eleve.prenom;
        const etiquette = ajusterEtiquette(imprime, largeur);
        if (etiquette.lignes.length > 1 || etiquette.raccourcie || simplifiee) {
          retouches.push({
            classe: classe.nom,
            eleve: `${eleve.nom} ${eleve.prenom}`,
            raccourcie: etiquette.raccourcie,
            simplifiee,
          });
        }

        const centre = x + ENCOCHE.largeur / 2;
        const milieu = y - 0.5;
        const largeurs = etiquette.lignes.map((l) => largeur(l, etiquette.taille));
        const largeurTexte = Math.max(...largeurs);
        const interligne = etiquette.taille * CM_PAR_POINT * 1.15;
        doc.setFontSize(etiquette.taille);
        etiquette.lignes.forEach((ligne, i) => {
          const decalage = (i - (etiquette.lignes.length - 1) / 2) * interligne;
          // Centrage calculé ici : celui de jsPDF repose sur la mesure non corrigée.
          doc.text(ligne, centre - largeurs[i]! / 2, milieu + decalage, { baseline: "middle" });
        });
        fleche(doc, centre - largeurTexte / 2 - 0.3, milieu);
        fleche(doc, centre + largeurTexte / 2 + 0.3, milieu);
      }
    }
  });

  return { doc, retouches };
}
