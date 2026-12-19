# Socle 40, lot R2 (self), première tranche : badges de restauration et appareils (livraison)

**Date :** 2026-12-05. **Conception :** `docs/socles/40_RESTAURATION.md` §10.1, RES-108, RES-160, RES-161. **Migration :** 2805. Dépend de R0 et R1. Aucun écran.

| Élément | Livré |
|---|---|
| Badge | code **aléatoire** de 16 caractères (80 bits, alphabet lisible), propre à la restauration (ni INE ni numéro d'élève) ; rendu en clair **une seule fois**, à l'émission ; la base garde l'empreinte (`h1:` + SHA-256 salé par l'établissement) et les 4 derniers caractères (R-RS13). |
| Règles | un seul badge actif par élève (index unique) ; perte ou remplacement : l'ancien est clos avec une cause codée (perdu, remplacé, départ, autre) et le nouveau émis dans la même transaction ; jamais supprimé ni réécrit (déclencheur) ; lecture tolérante (minuscules, tirets, blancs). |
| Résolution | `badge_resoudre(code)` : l'élève du badge actif, `None` si malformé, inconnu ou clos. |
| Appareils | tablettes et lecteurs du self rattachés à un point de service : enregistrer, activer ou désactiver, lister. |
| Droit | `repas.gerer` existant. |

## Reste du lot R2 (non fait)
Branchement du scan au self sur `badge_resoudre` (le scan R0 lit encore l'identifiant `BADGE` du socle 2), carte verte ou orange, bandeau consigne, QR tournant de l'application, recherche par nom, re-passages, liste de secours, empreinte HMAC avec clé à l'inventaire (E11, remplace le SHA-256 salé).

## Tests
`domain-eleve` `repas_badge` (5) ; `ent-db` `tests_restauration_r2` (2, base locale).

## Compteurs (règle 28)
Tables avec RLS **+ 2**, registre des données **+ 2**, registre de fusion **+ 1**, liste de `migrate.rs` **+ 1**.
