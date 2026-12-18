# Socle 20, lot C10 : écran web de l'élève « Exercices en ligne » : livraison (2026-12-07)

Serveur : lot C10 (`20_CAHIER_C10_LIVRAISON.md`), inchangé. Écran : `/web/cahier/exercices/:travail`, avec un lien « Faire les exercices » sur la page d'un travail (`/web/cahier/rendu/:id`) **seulement si** le serveur y joint des exercices pour cet élève.

## Ce que fait l'écran
- **Liste des exercices du travail** : titre, consigne, nombre de questions, barème, tentatives faites sur permises, durée accordée (majoration comprise, **sans motif**), moment de la correction, dernier score proposé. Bouton « Commencer », « Recommencer » ou « Reprendre » ; sinon la raison est dite (tentatives épuisées, indisponible).
- **Passation** des huit types de questions (choix unique, choix multiple, vrai/faux, réponse courte, numérique, association, mise en ordre, texte à trous), contrôles natifs et étiquetés. Chaque réponse est **enregistrée au fil de l'eau** (une écriture à la fois par question, la dernière saisie passe en dernier) ; l'état « enregistré » ou l'échec est dit à la question. Une mise en ordre aux positions en double ne part pas.
- **Minuteur** si l'exercice est chronométré : le serveur donne les secondes restantes, l'écran décompte et annonce 10, 5, 1 minute, 30 et 10 secondes (zone `aria-live`, jamais chaque seconde) ; à zéro la tentative est relue (le serveur la clôt « par le temps »).
- **Appareil** : jeton tiré au hasard par le navigateur (jamais stocké) ; « Reprendre » sur un autre appareil prend la main, l'ancien reçoit un refus dit à l'écran.
- **Remise** avec confirmation (nombre de questions sans réponse), puis résultat : score **proposé** (« pas une note », R-C20) et correction **seulement si le serveur la sert** (R-C31) : verdict par question, et corrigé complet seulement quand `complete` est vrai (sinon l'élève peut encore repasser l'exercice).

## Choix
- Types : `ent-types::cahier_c10`, jamais de copie ; client `ent-web-api/src/cahier_c10.rs`.
- Aucune règle de correction ni de droit dans l'écran ; famille et personnels reçoivent le refus du serveur.
- Feature `Crypto` de `web-sys` ajoutée pour le jeton d'appareil.
- Hors périmètre, pour un lot ultérieur : banque, éditeur, versions, statistiques et correction d'un corrigé faux (côté professeur) ; liste des anciennes tentatives (aucune route de lecture n'existe pour l'élève).

## Tests
Modèle d'écran natif (corps de réponse par type, positions, état de départ, verdicts, corrigé complet ou non, minuteur, boutons de la liste). Format, Clippy `-D warnings` (SSR et wasm32) et tests unitaires verts en local ; pas de test contre le backend ni de parcours navigateur (CI et passes ultérieures).
