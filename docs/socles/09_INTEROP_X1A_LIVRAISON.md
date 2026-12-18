# Socle 9 — lot X1, première part (X1a) : livraison

- **Date :** 2026-12-06. **Conception :** `09_INTEROP.md` §6.2, §6.3, §25 (lot X1).
- **Statut :** codé et testé en unitaire (14 tests, `cargo test -p ent-echanges`). **Logique pure uniquement** : aucune migration, aucun droit, aucune route.

## Contenu
Nouveau crate `ent-echanges` (brique `echanges`), sans base ni réseau ni horloge :
- `catalogue` : déclaration de connecteur (`ConnecteurDecl` : code, famille, sens, versions comprises, profils, canaux, garde-fous, plafond de taille, statut `Disponible | Experimental | Bloque{raison}`) et `Catalogue` validé (codes uniques, version obligatoire hors `Bloque`, raison de blocage lisible, canal déclaré). Un connecteur `Bloque` figure au catalogue mais n'est pas activable.
- `garde_fous` : `evaluer_fichier` applique R-X5 et R-X6 à l'identification d'un fichier : taille, version non déclarée refusée, UAI absente / mal formée / **étrangère** (refus définitif), année différente (refus sauf choix explicite), date d'extraction plus ancienne que le dernier lot appliqué (blocage **levable** par confirmation renforcée), fichier déjà reçu (avertissement, jamais un refus). Empreinte SHA-256. Forme de l'UAI contrôlée seulement (la lettre de contrôle reste NV, §2.2 point 9).

## Reste du lot X1 (X1b)
Migrations 3900-3902 (profil, connecteurs par établissement, canaux, réception, lots, étapes, enregistrements, rejets) avec RLS et registre ; droits D-017 ; branchement à l'analyse du socle 7 ; trait `Lecteur` et lot factice rejouable ; cible de fuzzing. Non fait ici : ces éléments touchent le registre des tables et le compte RLS, à valider contre une base.
