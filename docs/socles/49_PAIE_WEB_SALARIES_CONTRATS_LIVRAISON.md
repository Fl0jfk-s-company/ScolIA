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

## Documents RH et pièces attendues (2026-12-19, PR suivante, lot RH1c)
- **Serveur** : `GET /rh/salaries/{id}/documents` (`rh.dossier.lire`, lecture journalisée) liste les documents RH de l'agent (titre, état, date, nature de la pièce active qui s'y appuie), sans contenu ni nom de fichier. `POST /rh/salaries/{id}/documents` (`rh.dossier.gerer`) téléverse un fichier (base64) comme document du socle 7 : domaine « rh », sensibilité C3, état « déposé », version 1 portée par un objet immuable du registre. Type réel contrôlé par signature binaire, 10 Mo au plus, intitulé de 1 à 200 caractères, 300 documents par agent au plus. Geste `document_televerse` au journal RH (migration 3077, qui ne fait qu'étendre la liste des gestes). Code : `ent-db/src/paie_rh1c.rs`, route dans `ent-api/src/paie_rh.rs`.
- **Web** (`/web/rh/salaries`) : le rattachement d'une pièce se fait en **choisissant le document** dans la liste (ceux déjà rattachés n'y figurent plus) ; un formulaire « Téléverser un document RH » (intitulé + fichier) l'alimente. Nouvelle section « Pièces attendues par type de contrat » (`rh.parametrer`) : pour chaque nature, non demandée, facultative ou obligatoire ; l'enregistrement remplace la liste du type et reste tracé. La page s'ouvre aussi pour qui n'a que `rh.parametrer`.
- Tests : modèle d'écran (intitulé, documents à rattacher, pièces depuis les choix) ; ent-db, scénarios `labo` `televersement_controles_et_liste` et `document_televerse_rattachable_une_fois` (exécutés en CI, base requise).

## Limites connues
- Le **contenu** d'un document RH téléversé ne se rouvre pas encore depuis cet écran (pas de lien pré-signé ni de lecture d'un document RH par le gestionnaire) : à concevoir avec la lecture journalisée du socle 7.
- Pas de téléversement par le salarié lui-même ni côté mobile (le web du gestionnaire seulement).

## Vérifications
Tests natifs d'`ent-web-app` (1278) et d'`ent-web-api` verts ; clippy `-D warnings` SSR et wasm (`hydrate`) verts ; fmt appliqué aux crates web. Build wasm complet de release non relancé (la CI ne l'exige pas ici).
