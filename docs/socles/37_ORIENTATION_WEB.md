# Socle 37 (orientation) : écrans web

Le serveur OR1 à OR10 est dans ENT (migrations 2740 à 2752). Cette livraison ajoute la première interface : page `/web/orientation` (entrée de menu avec le droit `orientation.gerer`), client `ent-web-api/src/orientation.rs`.

| Section | Contenu | Routes serveur |
|---|---|---|
| Plan de l'année | objectifs et demi-journées prévues par niveau, couverture planifiée et tenue, niveau « à combler » | `GET/POST /orientation/plan` |
| Activités | création (type, horaires de Paris, public imposé ou sur inscription), niveau visé, publication, clôture, annulation, participants et pointage | `/orientation/activites…`, `/orientation/types` |
| Rencontres obligatoires | campagnes par niveau avec synthèse, tableau limité au périmètre, proposition de rendez-vous, clôture (faite, refusée, impossible avec motif) | `/orientation/rencontres/…` |
| Entretiens | entretiens à traiter, demande pour un élève (recherche), planification avec choix du responsable, compte rendu minimal, partage des suites, annulation | `/orientation/entretiens/…` |
| Suivi des élèves | élèves du périmètre à relancer (rencontre, Affelnet, admission, fiche Avenir, sans solution), vue de direction par niveau | `/orientation/tableau/…` |
| Parcours d'un élève | fil de parcours et entrées partagées du carnet | `/orientation/fil`, `/orientation/carnet` |
| Parcoursup (OR7) | avancement des fiches Avenir et figeage ; dossier d'un élève : vœux (retrait), fiche (saisie par champ, alertes de termes à reprendre, validation, report, correction motivée), avis du chef d'établissement (proposition, validation avec relecture, validation en lot) | `/orientation/parcoursup/…`, `/orientation/avis-chef/valeurs` |
| Devenir des anciens (OR9) | indicateurs par situation (effectifs inférieurs à 5 masqués), déduction depuis affectations et admissions, déclaration par le secrétariat, liste des consentants par nature | `/orientation/devenir…`, `/orientation/anciens/consentants` |
| Admissions (OR8) | état d'admission déclaré par chaque élève du périmètre, vœux confirmés | `GET /orientation/admissions` |
| Paramétrage (OR1) | réglages de l'année, calendrier national (date, heure, source obligatoire, retrait), types d'activité (catalogue de départ, création, archivage), champs de la fiche Avenir, échelle des avis | `/orientation/{parametres,calendrier,types,fiche-avenir/champs,avis-chef/valeurs,referentiels/…}` |
| Affelnet (OR5) | campagne et synthèse, liste de saisie du secrétariat (vœux, ce qui manque, coche « saisi »), résultats par tour, affectés non inscrits | `/orientation/affectation/…` |
| Sans solution et réorientation (OR8) | suivis ouverts ou clos, recalcul, responsable, actions, clôture motivée ; demandes de réorientation (avis, décision) | `/orientation/suivis…`, `/orientation/reorientations…` |

## Limites connues
- Copie du plan d'une année à l'autre, retrait d'un encadrant ou d'un public : routes serveur prêtes, écrans à venir.
- Écriture du carnet (réservée à l'élève et sa famille) : sera sur le portail élève et famille.
- Consentements et effacement du devenir : réservés à l'ancien élève (portail), non faits ici. Saisie des vœux Affelnet et inscription effective (OR5) : portail famille.
- **Mobile** : module Orientation en lecture (élève, famille) versé ; écritures mobiles (réponse à une rencontre, vœux, carnet) à venir.

## Vérifications
Clippy `-D warnings` et 1 104 tests des crates web (dont les tests de libellés et de l'heure de Paris, été et hiver).
