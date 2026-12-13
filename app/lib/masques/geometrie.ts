/** Géométrie des masques, en centimètres (impression à 100 %). */

export const PAGE = { largeur: 21, hauteur: 29.7 } as const;
export const BLOC = { largeur: 36, hauteur: 26 } as const;
export const ENCOCHE = { largeur: 8, hauteur: 1 } as const;
export const ECART = { horizontal: 0.8, vertical: 1 } as const;
/** Ce qu’on découpe dans le carton : un peu plus grand que l’encoche de mousse, pour passer le téléphone sans gêne. */
export const OUVERTURE = { largeur: 8.2, hauteur: 1.3 } as const;
export const COLONNES = 4;
export const RANGEES = 12;
export const CAPACITE = COLONNES * RANGEES;
export const PAR_FEUILLE = CAPACITE / 2;

/** Zone découpée de chaque feuille A4 : la moitié du bloc, centrée sur la page. */
export const DECOUPE = {
  x: (PAGE.largeur - BLOC.largeur / 2) / 2,
  y: (PAGE.hauteur - BLOC.hauteur) / 2,
  largeur: BLOC.largeur / 2,
  hauteur: BLOC.hauteur,
} as const;

/** 1,5 cm : le bord de 1,4 cm plus la moitié des 0,2 cm de jeu vertical. */
const MARGE_HAUTE = (BLOC.hauteur - RANGEES * ENCOCHE.hauteur - (RANGEES - 1) * ECART.vertical) / 2;
/** 0,8 cm de chaque côté du bloc. */
const MARGE_COTE = (BLOC.largeur - COLONNES * ENCOCHE.largeur - (COLONNES - 1) * ECART.horizontal) / 2;

export type Position = {
  /** 0 = feuille gauche, 1 = feuille droite. */
  feuille: 0 | 1;
  /** Coin haut gauche de l’encoche sur la page A4. */
  x: number;
  y: number;
};

/** Encoche d’un rang (0 à 47) : on remplit chaque colonne de haut en bas, puis la suivante. */
export function positionEncoche(rang: number): Position {
  if (!Number.isInteger(rang) || rang < 0 || rang >= CAPACITE) throw new RangeError(`Encoche inexistante : ${rang}`);
  const colonne = Math.floor(rang / RANGEES);
  const rangee = rang % RANGEES;
  const feuille = colonne < COLONNES / 2 ? 0 : 1;
  const xBloc = MARGE_COTE + colonne * (ENCOCHE.largeur + ECART.horizontal);
  return {
    feuille,
    x: DECOUPE.x + xBloc - feuille * DECOUPE.largeur,
    y: DECOUPE.y + MARGE_HAUTE + rangee * (ENCOCHE.hauteur + ECART.vertical),
  };
}

/** Rectangle à découper, centré sur l’encoche de mousse : les centres ne bougent pas. */
export function ouverture(rang: number): Position & { largeur: number; hauteur: number } {
  const { feuille, x, y } = positionEncoche(rang);
  return {
    feuille,
    x: x - (OUVERTURE.largeur - ENCOCHE.largeur) / 2,
    y: y - (OUVERTURE.hauteur - ENCOCHE.hauteur) / 2,
    ...OUVERTURE,
  };
}
