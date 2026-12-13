/**
 * Annuaire téléphonique interne (« Qui voulez-vous appeler ? »).
 *
 * Aucune donnée ici : la liste est saisie dans Paramètres → Annuaire téléphonique
 * (stockée par établissement). Ce module ne contient que le modèle, la validation,
 * l'import Excel et la recherche ; il est sans accès serveur (testable, importable
 * par la page Paramètres).
 */

export type AnnuaireNiveau = "" | "ecole" | "college" | "lycee";

export type AnnuaireEntree = {
  id: string;
  /** Vide pour un lieu ou un service (« CDI », « Cuisine »). */
  prenom: string;
  /** Nom de famille, ou nom du lieu / service. */
  nom: string;
  fonction: string;
  groupe: string;
  niveau: AnnuaireNiveau;
  poste: string;
  portable: string;
  /** Ligne directe, portable externe, numéro d'urgence… */
  autre: string;
  /** E-mails saisis à la main (une personne peut en avoir plusieurs). */
  emails: string[];
  /** Mots qui doivent aussi faire trouver la fiche (surnom, ancien nom, lieu…). */
  motsCles: string[];
  /** Compte ScolIA de la personne (vide si non lié) : e-mail et photo à jour. */
  compteId: string;
};

/** Compte du personnel proposé au rapprochement. */
export type CompteAnnuaire = { id: string; prenom: string; nom: string; email: string };

export type AnnuaireNumero = { type: "poste" | "portable" | "autre"; numero: string };

/** Fiche telle qu'affichée dans la fenêtre « Qui appeler ? ». */
export type AnnuaireFiche = {
  id: string;
  nom: string;
  fonction: string;
  groupe: string;
  urgence: boolean;
  numeros: AnnuaireNumero[];
  emails: string[];
  /** Photo de profil du compte lié, s'il y en a une. */
  photo: string | null;
};

export const NIVEAUX_LIBELLES: Record<Exclude<AnnuaireNiveau, "">, string> = {
  ecole: "École",
  college: "Collège",
  lycee: "Lycée",
};

export const ANNUAIRE_MAX = 500;

/** Minuscules, sans accents ni ponctuation. */
export function normaliser(texte: string): string {
  return texte
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, " ")
    .trim();
}

function texte(v: unknown, max = 120): string {
  if (typeof v === "number" && Number.isFinite(v)) return String(v);
  return typeof v === "string" ? v.replace(/\s+/g, " ").trim().slice(0, max) : "";
}

function numero(v: unknown): string {
  return texte(v, 30).replace(/[^\d+ .()-]/g, "").trim();
}

const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

export function lireNiveau(v: unknown): AnnuaireNiveau {
  const n = normaliser(texte(v));
  if (!n) return "";
  if (n.includes("lycee")) return "lycee";
  if (n.includes("college")) return "college";
  if (n.includes("ecole") || n.includes("primaire") || n.includes("maternelle")) return "ecole";
  return "";
}

export const EMAILS_MAX = 5;

/** Un ou plusieurs e-mails (« a@x.fr ; b@y.fr »), valides et sans doublon. */
export function lireEmails(...valeurs: unknown[]): string[] {
  const out: string[] = [];
  for (const v of valeurs) {
    const brut = Array.isArray(v) ? v : typeof v === "string" ? v.split(/[,;\s]+/) : [];
    for (const m of brut) {
      const e = texte(m, 160).toLowerCase();
      if (EMAIL_RE.test(e) && !out.includes(e)) out.push(e);
      if (out.length >= EMAILS_MAX) return out;
    }
  }
  return out;
}

function lireMotsCles(v: unknown): string[] {
  const brut = Array.isArray(v) ? v : typeof v === "string" ? v.split(/[,;\n]/) : [];
  const out: string[] = [];
  for (const m of brut) {
    const t = texte(m, 60);
    if (t && !out.includes(t)) out.push(t);
    if (out.length >= 20) break;
  }
  return out;
}

export function nouvelIdAnnuaire(): string {
  return `a${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;
}

/** Valide une fiche venue du navigateur ou d'un fichier. Renvoie null si inutilisable. */
export function nettoyerEntree(v: unknown): AnnuaireEntree | null {
  if (!v || typeof v !== "object") return null;
  const o = v as Record<string, unknown>;
  const id = typeof o.id === "string" && /^[\w-]{1,64}$/.test(o.id) ? o.id : nouvelIdAnnuaire();
  const entree: AnnuaireEntree = {
    id,
    prenom: texte(o.prenom),
    nom: texte(o.nom),
    fonction: texte(o.fonction),
    groupe: texte(o.groupe),
    niveau: lireNiveau(o.niveau),
    poste: numero(o.poste),
    portable: numero(o.portable),
    autre: numero(o.autre),
    emails: lireEmails(o.emails, o.email),
    motsCles: lireMotsCles(o.motsCles),
    compteId: typeof o.compteId === "string" && /^[\w-]{1,80}$/.test(o.compteId) ? o.compteId : "",
  };
  if (!entree.nom && !entree.prenom) return null;
  return entree;
}

/** Liste complète : fiches valides, ids uniques, plafonnée. */
export function nettoyerAnnuaire(v: unknown): AnnuaireEntree[] {
  const brut = Array.isArray(v)
    ? v
    : v && typeof v === "object" && Array.isArray((v as { entrees?: unknown }).entrees)
      ? (v as { entrees: unknown[] }).entrees
      : [];
  const vus = new Set<string>();
  const out: AnnuaireEntree[] = [];
  for (const item of brut) {
    const e = nettoyerEntree(item);
    if (!e) continue;
    if (vus.has(e.id)) e.id = nouvelIdAnnuaire();
    vus.add(e.id);
    out.push(e);
    if (out.length >= ANNUAIRE_MAX) break;
  }
  return out;
}

/** Colonnes du fichier Excel (import / export). */
export const COLONNES_EXCEL = [
  "Prénom",
  "Nom",
  "Fonction",
  "Groupe",
  "Niveau",
  "Poste",
  "Portable",
  "Autre numéro",
  "E-mail",
  "Mots-clés",
] as const;

const CHAMP_PAR_COLONNE: Record<string, keyof AnnuaireEntree> = {
  prenom: "prenom",
  nom: "nom",
  service: "nom",
  fonction: "fonction",
  groupe: "groupe",
  niveau: "niveau",
  poste: "poste",
  portable: "portable",
  "autre numero": "autre",
  autre: "autre",
  telephone: "autre",
  "e mail": "emails",
  "e mails": "emails",
  email: "emails",
  emails: "emails",
  mail: "emails",
  mails: "emails",
  "mots cles": "motsCles",
};

/** Lignes d'un tableur (objets « en-tête → valeur ») vers des fiches. */
export function lignesVersAnnuaire(lignes: Array<Record<string, unknown>>): AnnuaireEntree[] {
  const entrees = lignes.map((ligne) => {
    const o: Record<string, unknown> = {};
    for (const [entete, valeur] of Object.entries(ligne)) {
      const champ = CHAMP_PAR_COLONNE[normaliser(entete)];
      if (champ) o[champ] = valeur;
    }
    return o;
  });
  return nettoyerAnnuaire(entrees);
}

export function annuaireVersLignes(entrees: AnnuaireEntree[]): Array<Record<string, string>> {
  return entrees.map((e) => ({
    "Prénom": e.prenom,
    Nom: e.nom,
    Fonction: e.fonction,
    Groupe: e.groupe,
    Niveau: e.niveau ? NIVEAUX_LIBELLES[e.niveau] : "",
    Poste: e.poste,
    Portable: e.portable,
    "Autre numéro": e.autre,
    "E-mail": e.emails.join("; "),
    "Mots-clés": e.motsCles.join(", "),
  }));
}

export function nomAffiche(e: AnnuaireEntree): string {
  return e.prenom ? `${e.prenom} ${e.nom.toUpperCase()}`.trim() : e.nom;
}

/** Fiche affichée ; `compte` = compte ScolIA lié (son e-mail s'ajoute, sa photo s'affiche). */
export function versFiche(
  e: AnnuaireEntree,
  compte?: { email: string; photo: string | null } | null,
): AnnuaireFiche {
  const numeros: AnnuaireNumero[] = [];
  if (e.poste) numeros.push({ type: "poste", numero: e.poste });
  if (e.portable) numeros.push({ type: "portable", numero: e.portable });
  if (e.autre) numeros.push({ type: "autre", numero: e.autre });
  const ajouterNiveau = e.niveau && !normaliser(e.fonction).includes(e.niveau);
  const fonction = [e.fonction, ajouterNiveau ? NIVEAUX_LIBELLES[e.niveau as Exclude<AnnuaireNiveau, "">] : ""]
    .filter(Boolean)
    .join(" · ");
  return {
    id: e.id,
    nom: nomAffiche(e),
    fonction,
    groupe: e.groupe,
    urgence: normaliser(e.groupe).startsWith("urgence"),
    numeros,
    emails: lireEmails(compte?.email ? [compte.email] : [], e.emails),
    photo: compte?.photo ?? null,
  };
}

// ——— Rapprochement avec les comptes ScolIA ———

function motsPersonne(...parts: string[]): string[] {
  return normaliser(parts.join(" ")).split(" ").filter((w) => w.length >= 2);
}

function memeMot(a: string, b: string): boolean {
  if (a === b) return true;
  return a.length >= 5 && b.length >= 5 && distance(a, b) <= 1;
}

/**
 * Compte correspondant à une fiche : même prénom et même nom (accents, tirets et
 * petites fautes tolérés ; nom composé : un mot du nom suffit s'il est long).
 * Renvoie null si aucun compte ou plusieurs comptes possibles.
 */
export function trouverCompte(e: AnnuaireEntree, comptes: CompteAnnuaire[]): CompteAnnuaire | null {
  if (!e.prenom || !e.nom) return null;
  const prenomFiche = motsPersonne(e.prenom);
  const nomFiche = motsPersonne(e.nom);
  const candidats = comptes.filter((c) => {
    const prenomC = motsPersonne(c.prenom);
    const nomC = motsPersonne(c.nom);
    if (prenomC.length === 0 || nomC.length === 0) return false;
    const prenomOk = prenomFiche.every((w) => prenomC.some((x) => memeMot(w, x)));
    const nomOk =
      nomFiche.every((w) => nomC.some((x) => memeMot(w, x))) ||
      nomFiche.some((w) => w.length >= 5 && nomC.some((x) => memeMot(w, x)));
    return prenomOk && nomOk;
  });
  return candidats.length === 1 ? candidats[0] : null;
}

/** Lie automatiquement les fiches non liées dont le compte est sans ambiguïté. */
export function rapprocherComptes(
  entrees: AnnuaireEntree[],
  comptes: CompteAnnuaire[],
): { entrees: AnnuaireEntree[]; liees: number; sansCompte: number } {
  let liees = 0;
  let sansCompte = 0;
  const out = entrees.map((e) => {
    if (e.compteId || !e.prenom) return e;
    const c = trouverCompte(e, comptes);
    if (!c) {
      sansCompte += 1;
      return e;
    }
    liees += 1;
    return { ...e, compteId: c.id };
  });
  return { entrees: out, liees, sansCompte };
}

// ——— Recherche ———

const MOTS_VIDES = new Set([
  "je", "voudrais", "veux", "souhaite", "aimerais", "appeler", "appelle", "joindre", "contacter",
  "parler", "a", "au", "aux", "avec", "le", "la", "les", "l", "de", "du", "des", "d", "un", "une",
  "madame", "monsieur", "mme", "mr", "m", "mademoiselle", "s", "il", "te", "plait", "vous", "svp",
  "et", "ou", "en", "qui", "est", "c", "moi", "mon", "ma", "mes", "numero", "telephone", "poste",
  "donc", "alors", "euh", "bonjour", "merci", "bien", "sur", "faut", "dois", "peux", "pour", "quel",
  "quelle", "celle", "celui", "ci", "mail", "email", "adresse",
]);

/** Variantes ramenées à un même mot (masculin/féminin, métier/service). */
const SYNONYMES: Record<string, string> = {
  directeur: "direction", directrice: "direction", directeurs: "direction", directrices: "direction",
  dirlo: "direction", chef: "direction",
  secretaire: "secretariat", secretaires: "secretariat",
  infirmier: "infirmerie", infirmiere: "infirmerie",
  comptable: "comptabilite", comptables: "comptabilite", compta: "comptabilite",
  surveillante: "surveillant", surveillants: "surveillant", surveillantes: "surveillant", pion: "surveillant",
  psy: "psychologue",
  primaire: "ecole",
  cantine: "restauration", self: "restauration",
  labo: "laboratoire",
  profs: "professeurs", prof: "professeurs",
  gymnase: "sport", sports: "sport",
  informaticien: "informatique",
};

/** Pluriel ramené au singulier (« salaires » = « salaire »). */
function singulier(w: string): string {
  return w.length > 3 && /[sx]$/.test(w) ? w.slice(0, -1) : w;
}

function canonique(w: string): string {
  const s = singulier(w);
  return singulier(SYNONYMES[w] ?? SYNONYMES[s] ?? s);
}

function mots(question: string): string[] {
  return normaliser(question)
    .split(" ")
    .filter((w) => w && !MOTS_VIDES.has(w))
    .map(canonique);
}

function distance(a: string, b: string): number {
  if (a === b) return 0;
  const prev = Array.from({ length: b.length + 1 }, (_, i) => i);
  for (let i = 1; i <= a.length; i += 1) {
    let diag = prev[0];
    prev[0] = i;
    for (let j = 1; j <= b.length; j += 1) {
      const tmp = prev[j];
      prev[j] = Math.min(prev[j] + 1, prev[j - 1] + 1, diag + (a[i - 1] === b[j - 1] ? 0 : 1));
      diag = tmp;
    }
  }
  return prev[b.length];
}

/** Mot proche (tolère une faute de dictée : « lakièvre » / « laquièvre »). */
function motProche(mot: string, cible: string): boolean {
  if (mot === cible) return true;
  if (mot.length < 4 || cible.length < 4) return false;
  const tolerance = cible.length >= 7 ? 2 : 1;
  return distance(mot, cible) <= tolerance;
}

function motsNom(e: AnnuaireEntree): string[] {
  if (!e.prenom) return [];
  return normaliser(`${e.prenom} ${e.nom}`)
    .split(" ")
    .filter((w) => w.length >= 3)
    .map(singulier);
}

function motsDescription(e: AnnuaireEntree): { mots: Set<string>; phrases: string[] } {
  const sources = [e.fonction, e.groupe, ...e.motsCles];
  if (!e.prenom) sources.push(e.nom);
  if (e.niveau) sources.push(e.niveau);
  const set = new Set<string>();
  const phrases: string[] = [];
  for (const s of sources) {
    const toks = mots(s);
    toks.forEach((t) => set.add(t));
    if (toks.length > 1) phrases.push(toks.join(" "));
  }
  return { mots: set, phrases };
}

export type ResultatRecherche = {
  /** Fiches retenues, meilleure d'abord. */
  ids: string[];
  /** Vrai si un nom de personne a été reconnu. */
  parNom: boolean;
};

/**
 * Recherche sans IA : nom ou prénom d'abord, sinon fonction, groupe, niveau, mots-clés.
 * Si `parmi` est donné (réponse à « quelle directrice ? »), cherche seulement dans ces fiches.
 */
export function rechercherAnnuaire(
  question: string,
  entrees: AnnuaireEntree[],
  parmi?: string[],
): ResultatRecherche {
  const q = mots(question);
  if (q.length === 0) return { ids: [], parNom: false };
  const pool = parmi?.length ? entrees.filter((e) => parmi.includes(e.id)) : entrees;

  // 1. Prénoms et noms des personnes
  const scoresNom = new Map<string, number>();
  for (const e of pool) {
    const n = motsNom(e);
    if (n.length === 0) continue;
    let score = 0;
    for (const w of q) {
      if (n.includes(w)) score += 2;
      else if (n.some((x) => motProche(w, x))) score += 1;
    }
    if (score > 0) scoresNom.set(e.id, score);
  }
  if (scoresNom.size > 0) {
    const max = Math.max(...scoresNom.values());
    return { ids: [...scoresNom].filter(([, s]) => s === max).map(([id]) => id), parNom: true };
  }

  // 2. Fonction, groupe, niveau, mots-clés
  const phraseQ = ` ${q.join(" ")} `;
  const descriptions = new Map(pool.map((e) => [e.id, motsDescription(e)]));
  // Un mot présent tel quel quelque part n'est pas rapproché d'autres mots (« salaire » ≠ « scolaire »).
  const exacts = new Set(q.filter((w) => [...descriptions.values()].some((d) => d.mots.has(w))));
  const scores = new Map<string, number>();
  for (const e of pool) {
    const d = descriptions.get(e.id)!;
    let score = 0;
    for (const w of q) {
      if (d.mots.has(w)) score += 2;
      else if (!exacts.has(w) && w.length >= 4 && [...d.mots].some((x) => motProche(w, x))) score += 1;
    }
    for (const p of d.phrases) if (phraseQ.includes(` ${p} `)) score += 1;
    if (score > 0) scores.set(e.id, score);
  }
  if (scores.size === 0) return { ids: [], parNom: false };
  const max = Math.max(...scores.values());
  return { ids: [...scores].filter(([, s]) => s === max).map(([id]) => id), parNom: false };
}

/** Question de relance quand plusieurs fiches correspondent. */
export function questionDeRelance(question: string, candidats: AnnuaireEntree[]): string {
  const niveaux = candidats.map((c) => c.niveau).filter(Boolean) as Exclude<AnnuaireNiveau, "">[];
  const uniques = [...new Set(niveaux)];
  const quoi = normaliser(question)
    .split(" ")
    .filter((w) => w && !MOTS_VIDES.has(w))
    .join(" ");
  const debut = `J'ai ${candidats.length} réponses${quoi ? ` pour « ${quoi} »` : ""}.`;
  if (uniques.length === candidats.length && uniques.length > 1) {
    const libelles = uniques.map((n) => NIVEAUX_LIBELLES[n].toLowerCase());
    const fin = `${libelles.slice(0, -1).join(", ")} ou ${libelles[libelles.length - 1]}`;
    return `${debut} Laquelle : ${fin} ?`;
  }
  // Même service, rôles différents (comptabilité : responsable / paie / commandes ; accueil matin / après-midi).
  const fonctions = candidats.map((c) => c.fonction.trim());
  const fonctionsUniques = new Set(fonctions.map(normaliser));
  if (candidats.length <= 6 && fonctions.every(Boolean) && fonctionsUniques.size === candidats.length) {
    const libelles = fonctions.map((f) => `« ${f} »`);
    const fin = `${libelles.slice(0, -1).join(", ")} ou ${libelles[libelles.length - 1]}`;
    return `${debut} Pour quoi : ${fin} ?`;
  }
  return `${debut} Laquelle voulez-vous ?`;
}

/** Annuaire réduit envoyé à Mistral : ni numéros ni e-mails. */
export function annuairePourIa(entrees: AnnuaireEntree[]): string {
  return entrees
    .map((e) =>
      [e.id, [e.prenom, e.nom].filter(Boolean).join(" "), e.fonction, e.groupe, e.niveau, e.motsCles.join(", ")].join(
        " | ",
      ),
    )
    .join("\n");
}

export { peutUtiliserAnnuaireAppel } from "@/app/lib/annuaire-appel-acces";
