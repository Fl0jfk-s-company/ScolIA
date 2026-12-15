# Socle 36 (suivi social), lot SO3 — préoccupations entrantes : livraison

**Date :** 2026-12-13. **Branche :** `claude/project-thread-2qenw1-so36-so2`, partie de la 542, à rebaser sur ENT dès l'entrée de la 542. **Migrations :** **2724** et **2732**, en fin de `migrate.rs` (règle 38).

## Livré
* **Signaler** (SOC-120, SOC-121) : tout le personnel (droit `suivi.preoccupation.signaler`, accordé par défaut à tout le personnel) signale une préoccupation sur un élève : origine (direct, appel, message, main courante, discipline, infirmerie, inclusion, internat), destinataire (cellule protection, psychologue, assistant social), indicateur de danger immédiat, texte **scellé**. Rien n'est notifié (R-SOC6).
* **L'émetteur ne voit que le statut** (R-SOC11) : « transmise », puis « prise en compte » et sa date. Jamais le texte relu par un tiers, ni l'orientation, ni les suites.
* **File du destinataire** : la cellule protection voit ce qui lui est adressé et tout ce qui est escaladé ; un professionnel (psychologue, assistant social) voit ce qui est adressé à son cercle. Un membre empêché (auteur présumé) n'a aucun accès. Les autres reçoivent « introuvable ». Lecture du texte **tracée** au journal d'accès (R-SOC17).
* **Prise en charge** (une seule) puis **orientation** (SOC-124), décision humaine : information préoccupante ou signalement (le dossier SO2 s'ouvre, le texte est repris en version 1, la préoccupation y est liée), psychologue, assistant social, veille, ou sans suite avec **motif codé**. IP, signalement et veille sont réservés à la cellule.
* **Ajouts** (SOC-125, SOC-126), jamais de modification : complément (émetteur ou destinataire), élève corrigé, regroupement de plusieurs préoccupations (destinataire).
* **Escalade** (R-SOC35, SOC-127) : le worker appelle `preoccupations_escalader` ; sans prise ni orientation, palier « délégué » après le délai de l'établissement (`delai_prise_heures`, 24 h par défaut), palier « chef » après le double ; la préoccupation devient visible de la cellule. Idempotent.
* **Droits** : `suivi.preoccupation.signaler` (tout le personnel), `suivi.preoccupation.traiter` (psychologue, infirmerie ; la cellule l'obtient par attribution). Routes `/suivi/preoccupations/...` (sans cache).

## Écrans web
* `/web/suivi/preoccupations` : numéros d'urgence (17, 15, 119) **avant** le formulaire, consigne d'écoute (écouter, noter les mots exacts, ne rien promettre, ne pas confronter), formulaire, « mes transmissions » avec le seul statut.
* `/web/suivi/file` : file du destinataire (élève, origine, badges danger, escalade, état), texte, prise en charge, orientation, complément.
* Pas d'entrée de menu (point chaud `navigation.rs`). Pas de mobile : la conception place le mobile du suivi en SO10.

## Vérifié, non vérifié
Vérifié : clippy `-D warnings` (ent-db, ent-api, ent-web-app, ent-web-api), tests `migrat`, `registre_donnees`, `ent-auth`, 4 tests web du module, migrations rejouées deux fois sur PostgreSQL 16, `cargo fmt` du frontend.
Non vérifié localement : les 3 scénarios labo (`tests_suivi_so3.rs`, compilation `labo` tuée par manque de mémoire) ; ils tournent en CI du cluster. Escalade chronométrée (vieillissement d'une préoccupation) non testée : l'horodatage est en ajout seul.

## Hors du lot
Demande de rendez-vous et rendez-vous (SO4), notification de l'émetteur par un humain, préoccupation hors ligne (mobile, SO10).
