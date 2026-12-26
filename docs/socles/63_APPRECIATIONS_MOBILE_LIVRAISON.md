# Appréciations de bulletin sur mobile, professeur (livraison)

Module mobile (professeur, Android et iOS), ordre d'affichage 281. Aucune route serveur ajoutée (`ent-api/src/evaluations_v6.rs`, socle 21, lot V6 :
`GET /eva/v6/cours/{id}/serie`, `POST /eva/v6/appreciations`, routes déjà utilisées par le web).

| Étape | État |
|---|---|
| Découvert | oui : aucun client mobile des appréciations (2026-12-26) |
| Implémenté | oui : cœur Kotlin et Swift, écrans Compose et SwiftUI |
| Testé | cœur Kotlin (`AppreciationsTest`) en local ; Swift et Compose en CI |
| Validé / prêt pilote | non |

## Ce que l'appli permet
Choisir un de ses cours et une période (la période du jour par défaut), voir chaque élève avec la moyenne du cours à côté et l'état de son
appréciation (sans, brouillon, validée, brouillon d'un collègue), écrire ou modifier l'appréciation de cours : **brouillon** (lisible par l'auteur
seul) ou **validée** (imprimée au bulletin). Les avertissements de cohérence du serveur (texte identique à un autre élève, éloge sous la moyenne,
mot interdit…) s'affichent tels quels, sans bloquer.

## Règles
Le serveur juge le droit sur le cours, la fenêtre de la période, la longueur et les mots interdits. La saisie porte la version lue : si
l'appréciation a changé entre-temps, le serveur refuse (409) et l'appli demande de relire. Clé d'idempotence par saisie (cours, période, élève,
texte, validation, version). Rien en cache hors ligne : le texte à l'écran est celui de l'instant.

## Reste sur le web
Appréciation générale, de vie scolaire, intermédiaire et de dispositif ; banque de phrases personnelle ; aide à la rédaction par l'IA ;
historique des versions ; relecture et remarques ; mots interdits de l'établissement ; clôture des appréciations.
