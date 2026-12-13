/**
 * Lecture de la liste « Classe, Nom, Prénom » (Excel ou CSV) pour les masques des boîtes à téléphones.
 * Exécuté dans le navigateur uniquement : données d’élèves mineurs, ni envoi, ni stockage, ni journal.
 */
import * as XLSX from "xlsx";

export type Eleve = { nom: string; prenom: string };
export type Classe = { nom: string; eleves: Eleve[] };
export type Liste = { classes: Classe[]; avertissements: string[] };

type Colonnes = { ligne: number; classe: number; nom: number; prenom: number };

const LIGNES_AVANT_EN_TETE = 15;

const sansAccents = (s: string) => s.normalize("NFD").replace(/[̀-ͯ]/g, "");
const cle = (s: string) => sansAccents(s).toLowerCase().replace(/[^a-z0-9]/g, "");
/** NFC : un « é » décomposé (fichiers venus d’un Mac) s’imprimerait mal. */
const propre = (v: unknown) => String(v ?? "").normalize("NFC").replace(/\s+/g, " ").trim();

const comparer = new Intl.Collator("fr", { sensitivity: "base", numeric: true }).compare;

function trouverColonnes(lignes: unknown[][]): Colonnes | null {
  for (let i = 0; i < Math.min(lignes.length, LIGNES_AVANT_EN_TETE); i++) {
    const titres = Array.from(lignes[i] ?? [], (v) => cle(String(v ?? "")));
    const classe = titres.indexOf("classe");
    const nom = titres.indexOf("nom");
    const prenom = titres.indexOf("prenom");
    if (classe >= 0 && nom >= 0 && prenom >= 0) return { ligne: i, classe, nom, prenom };
  }
  return null;
}

/** « dupont » ou « JEAN-PIERRE » → « Dupont », « Jean-Pierre » ; une casse déjà mixte est conservée. */
function casserPrenom(prenom: string): string {
  const minuscules = prenom.toLocaleLowerCase("fr-FR");
  if (prenom !== minuscules && prenom !== prenom.toLocaleUpperCase("fr-FR")) return prenom;
  return minuscules.replace(/(^|[\s\-'’])(\p{L})/gu, (_, avant: string, lettre: string) => avant + lettre.toLocaleUpperCase("fr-FR"));
}

/** Les CSV d’Excel français sont souvent en Windows-1252 et non en UTF-8. */
function decoderTexte(octets: Uint8Array): string {
  if (octets[0] === 0xff && octets[1] === 0xfe) return new TextDecoder("utf-16le").decode(octets);
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(octets);
  } catch {
    return new TextDecoder("windows-1252").decode(octets);
  }
}

function ouvrir(octets: Uint8Array, nomFichier: string): XLSX.WorkBook {
  if (/\.(csv|txt|tsv)$/i.test(nomFichier)) {
    // raw : sans cela la classe « 3E1 » serait lue comme le nombre 30.
    return XLSX.read(decoderTexte(octets), { type: "string", raw: true });
  }
  return XLSX.read(octets, { type: "array" });
}

export function lireListe(octets: Uint8Array, nomFichier: string): Liste {
  const classeur = ouvrir(octets, nomFichier);
  const feuilles = classeur.SheetNames.map((nom) => {
    const lignes = XLSX.utils.sheet_to_json<unknown[]>(classeur.Sheets[nom]!, {
      header: 1,
      raw: false,
      defval: "",
      blankrows: true,
    });
    return { nom, lignes, colonnes: trouverColonnes(lignes) };
  }).filter((f) => f.colonnes);

  const feuille = feuilles[0];
  if (!feuille?.colonnes) {
    throw new Error("Colonnes introuvables : le fichier doit contenir les en-têtes Classe, Nom et Prénom.");
  }

  const avertissements: string[] = [];
  if (feuilles.length > 1) {
    avertissements.push(
      `Plusieurs onglets contiennent une liste : seul l’onglet « ${feuille.nom} » est utilisé.`,
    );
  }

  const { colonnes, lignes } = feuille;
  // Le tableau commence à la première cellule remplie : on recale les numéros de ligne sur ceux d’Excel.
  const reference = classeur.Sheets[feuille.nom]!["!ref"];
  const premiereLigne = reference ? XLSX.utils.decode_range(reference).s.r : 0;

  const classes = new Map<string, Classe>();
  const incompletes: number[] = [];
  for (let i = colonnes.ligne + 1; i < lignes.length; i++) {
    const ligne = lignes[i] ?? [];
    const classe = propre(ligne[colonnes.classe]);
    const nom = propre(ligne[colonnes.nom]).toLocaleUpperCase("fr-FR");
    const prenom = casserPrenom(propre(ligne[colonnes.prenom]));
    if (!classe && !nom && !prenom) continue;
    if (!classe || !nom || !prenom) {
      incompletes.push(premiereLigne + i + 1);
      continue;
    }
    const identifiant = classe.toLocaleUpperCase("fr-FR");
    let groupe = classes.get(identifiant);
    if (!groupe) classes.set(identifiant, (groupe = { nom: classe, eleves: [] }));
    groupe.eleves.push({ nom, prenom });
  }

  if (incompletes.length) {
    avertissements.push(
      `Lignes ignorées car incomplètes (classe, nom ou prénom manquant) : ${incompletes.join(", ")}.`,
    );
  }
  if (!classes.size) throw new Error("Aucun élève trouvé sous les en-têtes Classe, Nom et Prénom.");

  const triees = [...classes.values()].sort((a, b) => comparer(a.nom, b.nom));
  for (const classe of triees) {
    classe.eleves.sort((a, b) => comparer(a.nom, b.nom) || comparer(a.prenom, b.prenom));
    const doublons = classe.eleves.filter((e, i, tous) => {
      const avant = tous[i - 1];
      return avant && comparer(avant.nom, e.nom) === 0 && comparer(avant.prenom, e.prenom) === 0;
    });
    for (const d of doublons) {
      avertissements.push(
        `Classe ${classe.nom} : ${d.nom} ${d.prenom} apparaît plusieurs fois (doublon ou homonyme ?). Chaque ligne a son encoche.`,
      );
    }
    if (/^\d+([.,]\d+)?E\+\d+$/i.test(classe.nom)) {
      avertissements.push(
        `La classe « ${classe.nom} » ressemble à un nombre : Excel a sans doute converti un nom comme « 3E1 ». Mettez la colonne Classe au format Texte.`,
      );
    }
  }

  return { classes: triees, avertissements };
}
