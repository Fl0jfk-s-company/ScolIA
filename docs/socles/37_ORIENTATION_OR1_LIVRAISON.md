# Socle 37, lot OR1 : paramètres, calendrier daté, types d'activité, catalogue, référentiels annuels — livraison

Conception : `37_ORIENTATION.md` §19.1, §23, §24.1 ; RG-O13, D-023.

## Ce qui est fait
**Migration 2740** : 6 tables `ent_ori_*` (RLS, gardes SQL, aucune colonne JSON).
- **Paramètres de l'année** (ORI-100) : demi-journées prévues par défaut (4, de 0 à 40), date de contrôle des élèves sans solution, date de clôture du suivi (jamais avant le contrôle) ; version optimiste ; sans ligne, le préréglage est rendu (version 0).
- **Calendrier** (ORI-101) : 18 natures (Affelnet famille et établissement, résultats, tour 2, inscription au lycée d'accueil, Parcoursup vœux, confirmation, admission, complémentaire, fiche Avenir limite et consultable, rencontres obligatoires). Toute date cite sa **source** ; **une seule date en vigueur** par nature et par année (index unique) ; la date corrigée **retire** l'ancienne dans la même transaction, rien n'est écrasé (garde SQL : seul le retrait s'écrit).
- **Types d'activité** (ORI-102) : neuf préréglages chargés une fois (idempotent), types libres, compte ou non comme demi-journée.
- **Catalogue des formations** (ORI-103) : libellé, établissement d'accueil, statut, code BCN, UAI (7 chiffres et une lettre), voie, recrutement particulier ; archivage.
- **Fiche Avenir et avis du chef** (RG-O13) : champs et valeurs d'avis **chargés par la direction, par année**, rien codé de mémoire ; copie d'une année vers l'autre sans rien écraser (rejouable).
- **Archivage** : un référentiel s'archive et se rétablit, jamais supprimé, code figé (garde SQL).
- Événements `orientation.calendrier_maj`, `.parametres_maj`, `.referentiel_maj` (identifiants seulement).

**Droits** : `orientation.gerer` (direction, secrétariat : calendrier, types, catalogue), `orientation.parametrer` (direction : réglages, fiche Avenir, avis du chef). **Routes** : 11 sous `/orientation/…`.

## Choix par défaut (D-069)
1. Pas de préréglage pour les champs de la fiche Avenir ni pour les valeurs d'avis : le contenu officiel n'est pas vérifié ici, la direction le charge (ou le copie de l'année précédente).
2. Les dates Affelnet et Parcoursup de l'académie sont saisies par l'établissement (F37-3) ; aucune date nationale n'est codée.
3. Lien avec la destination du socle 23 (`orn_destination`) du catalogue : colonne à ajouter avec le lot OR5, quand le port du 23 existe.
4. Préfixe `ent_ori_` au lieu de `ori_` (convention du dépôt).
