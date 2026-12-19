# Paie — écran web « Salariés et contrats » et transmission du journal (livraison)

Date : 2026-12-19. Origine : répétition de la démo compta, paie et IA (`/mnt/project-files/demo/REPETITION_2026-12-19_COMPTA_PAIE_IA.md`).

## Livré (web, `/web/rh/salaries`)
- Liste des salariés (matricule, employeur, NIR et IBAN **masqués**, IBAN en attente dit).
- Contrats d'un salarié : type, état (« À signer », signé, en cours…), période, quotité (et quotité en vigueur), durée hebdomadaire, dates de signature.
- Préparer un contrat (`rh.contrat.preparer`) ; attester la signature (`rh.contrat.signer`, contrat « à signer » seulement) ; rémunération de référence : lecture journalisée (`paie.lire_remunerations`) et fixation (`paie.remunerations.gerer`).
- Page « Calculs de paie » : bouton « Transmettre le journal à la comptabilité » sur un calcul validé (`paie.valider`) : écriture en **brouillard**, à valider en comptabilité. (Le bouton existait déjà, plus discret, dans « Arrêts et congés payés ».)
- Aucune règle dans l'écran : le modèle (`paie_contrats/modele.rs`) ne contrôle que la forme des saisies (quotité 1–100 %, durée, montant en centimes sans flottant, dates) ; le serveur juge le fond.

## Complété (2026-12-19, même PR)
- **Enrôlement** d'un agent de l'annuaire comme salarié (`rh.dossier.gerer`) : employeur, matricule, NIR saisi dans un champ masqué, scellé par le serveur et jamais réaffiché. Les salariés s'affichent par leur nom quand l'annuaire est lisible, sinon par le matricule.
- **Avenants** : préparation (quotité, poste, classification, rémunération, durée, autre ; quotité seulement pour un avenant de quotité, terme seulement pour un avenant de durée), liste sous le contrat, attestation de signature par la direction.
- **Fin de contrat** : date et motif (liste fermée du serveur), sur un contrat signé ou en cours.

- **CDD de remplacement** : le salarié remplacé se choisit dans la liste des salariés.
- **Renouvellement d'essai** (contrat signé dont l'essai est en cours, pas déjà renouvelé) et **annulation** d'un contrat encore « à signer ».
- **Dossier d'embauche** : complétude (manquantes, échues, dites en clair), pièces actives avec validité, retrait (tracé) et rattachement d'une pièce ; la lecture est journalisée par le serveur.

## Limites connues
- Le rattachement d'une pièce demande la **référence du document RH** de l'agent : il n'existe pas encore de route qui liste les documents RH d'un agent ni de téléversement dans le client web (socle 7). Tant qu'elles manquent, l'écran ne peut pas proposer un choix dans une liste.
- Les pièces attendues par type de contrat (`PUT /rh/pieces-attendues`, `rh.parametrer`) ne se règlent pas encore à l'écran.

## Vérifications
Tests natifs d'`ent-web-app` (1278) et d'`ent-web-api` verts ; clippy `-D warnings` SSR et wasm (`hydrate`) verts ; fmt appliqué aux crates web. Build wasm complet de release non relancé (la CI ne l'exige pas ici).
