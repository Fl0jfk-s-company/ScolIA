# Paie — écran web « Salariés et contrats » et transmission du journal (livraison)

Date : 2026-12-19. Origine : répétition de la démo compta, paie et IA (`/mnt/project-files/demo/REPETITION_2026-12-19_COMPTA_PAIE_IA.md`).

## Livré (web, `/web/rh/salaries`)
- Liste des salariés (matricule, employeur, NIR et IBAN **masqués**, IBAN en attente dit).
- Contrats d'un salarié : type, état (« À signer », signé, en cours…), période, quotité (et quotité en vigueur), durée hebdomadaire, dates de signature.
- Préparer un contrat (`rh.contrat.preparer`) ; attester la signature (`rh.contrat.signer`, contrat « à signer » seulement) ; rémunération de référence : lecture journalisée (`paie.lire_remunerations`) et fixation (`paie.remunerations.gerer`).
- Page « Calculs de paie » : bouton « Transmettre le journal à la comptabilité » sur un calcul validé (`paie.valider`) : écriture en **brouillard**, à valider en comptabilité. (Le bouton existait déjà, plus discret, dans « Arrêts et congés payés ».)
- Aucune règle dans l'écran : le modèle (`paie_contrats/modele.rs`) ne contrôle que la forme des saisies (quotité 1–100 %, durée, montant en centimes sans flottant, dates) ; le serveur juge le fond.

## Limites connues
- Pas d'enrôlement d'un agent comme salarié depuis l'écran (il faut un sélecteur d'agents) ni d'avenants, de fin de contrat ou d'annulation : routes serveur existantes, écrans à faire.
- CDD « remplacement » non proposé (il faut désigner le salarié remplacé).
- Les salariés sont désignés par leur matricule : l'API ne donne pas le nom.

## Vérifications
Tests natifs d'`ent-web-app` (1272) et d'`ent-web-api` verts ; clippy `-D warnings` SSR et wasm (`hydrate`) verts ; fmt appliqué aux crates web. Build wasm complet de release non relancé (la CI ne l'exige pas ici).
