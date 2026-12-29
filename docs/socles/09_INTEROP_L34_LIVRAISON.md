# Socle 9 : lot L34, imports et exports à l'écran (première part)

- **Date :** 2026-12-27.
- **Statut :** codé et essayé en local ; non validé sur de vraies plateformes ni avec de vrais fichiers.

## Livré
- `/web/imports/eleves` (droit `imports.appliquer`) : dépôt d'un CSV UTF-8, aperçu, lignes rejetées à écarter, validation, abandon d'un lot non validé, reprise d'un lot en attente, historique (lots X2c et X3, en partie).
- `/web/exports/officiels` (droit `exports.officiels`) : LSL, LSU, brevet, Parcoursup et ONDE **marqués « fichiers de travail, non homologués »**, contrôle des données manquantes avant export, registre des exports (migration 7650) (lot X7, en partie).
- Annuaire **OneRoster 1.1 CSV** (élèves présents, enseignants, classes ; aucun responsable, aucun élève protégé), expérimental (lot X17, en partie ; droits `exports.officiels` et `eleves.exporter`).

## Livré dans la seconde part
- **Défaire un lot validé** : les élèves créés qui n'ont pas servi depuis sont retirés, les autres sont gardés et nommés. Deux gestes à l'écran (lot X2c).
- **Mémoire de la source** (lot X2b, pour le tableur des élèves) : empreinte de la dernière valeur reçue (migration 7652) ; au nouveau dépôt, les écarts avec les fiches sont montrés et classés ; aucune fiche n'est modifiée ; « Noter comme vus » mémorise la valeur du fichier.
- **Annuaire Microsoft SDS v2.1** (migration 7651). Apple School Manager accepte les fichiers OneRoster (documentation Apple) ; ses propres modèles n'ont pas été vérifiés.
- **Agenda .ics** (lot X15) : `/web/imports/agenda`, aperçu puis événements en brouillon ; événements répétés signalés, pas repris.
- **pain.002** (lot X18, en partie) : depuis la page des prélèvements, chaque refus devient un rejet ; références inconnues listées.
- **Flux et réversibilité** (lot X19, en partie) : liste des flux à l'écran et `docs/conformite/`.

## Limites connues
- Rien de tout cela n'a été essayé avec de vrais fichiers ni sur de vraies plateformes.
- Un élève n'est reconnu que si nom, prénom et date de naissance concordent : les écarts portent donc surtout sur le sexe et l'orthographe des noms.
- Les écarts ne s'appliquent pas d'eux-mêmes (pas de port `proposer` des domaines) ; SIECLE n'est pas couvert par la mémoire.
- OneRoster et SDS : pas de répartition par matière, nom des enseignants déduit du nom affiché du compte.
- camt.053/054 ne sont pas lus par ce lot : ils le sont par le socle 25 (lot P5a, page de rapprochement), vérifié le 2026-12-28.

## Non fait
- X8 (connexion par un service externe) : envoi séparé, éteint par défaut, relecture de sécurité dédiée.
- X11 (ScolIA fournisseur d'identité) : **non codé**. Un serveur d'identité est une pièce de sécurité, et sa raison d'être (GAR) dépend du contrat D-6 non obtenu. À faire à part, avec relecture de sécurité.
- X19 (complété le 2026-12-28) : matrice **partielle**, d'après des sources secondaires ; paquet de réversibilité des données métier (voir `docs/conformite/`).
