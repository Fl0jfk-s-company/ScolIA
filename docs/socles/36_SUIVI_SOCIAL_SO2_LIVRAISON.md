# Socle 36 (suivi social), lot SO2 — information préoccupante et signalement : livraison

**Date :** 2026-12-13. **Branche :** `claude/project-thread-2qenw1-so36-so2`, partie de la 542 (SO0, SO1), à rebaser sur ENT dès l'entrée de la 542. **Migrations :** **2722** et **2723**, en fin de `migrate.rs` (règle 38). Serveur seulement, pas prêt pilote. **Conception :** `36_SUIVI_SOCIAL.md` §10.2, §10.3, §14 (SOC-130 à SOC-146) ; R-SOC6, R-SOC9, R-SOC12, R-SOC17, R-SOC18, R-SOC19, R-SOC38.

## Livré
* **Dossier** (IP à la CRIP ou signalement au parquet) : ouverture par un rédacteur ou par la cellule, co-rédacteurs (membres du personnel), pièces du coffre, clôture à motif codé. États tenus par déclencheur : l'état ne recule jamais, un dossier clos ne bouge plus.
* **Versions en ajout seul**, texte **scellé** (clé applicative, AAD par ligne), **empreinte SHA-256** du clair. Corriger = ajouter ; après transmission, une nouvelle version est un **complément** (SOC-142) et ne part qu'après sa propre validation.
* **Validation** (SOC-134) de la dernière version : décideur de la cellule (titulaire ou délégué, **non empêché**) et **session ouverte avec une passkey** (le serveur lit l'assurance de la session ; seul l'identifiant de session est conservé).
* **Information des titulaires** (SOC-135) : décision humaine, une seule, motif codé obligatoire si non informés ; **aucun envoi** (R-SOC6). Obligatoire avant la transmission d'une IP, tenu aussi par déclencheur.
* **Transmission** (SOC-136, SOC-141) : CRIP pour une IP, parquet pour un signalement (copie CRIP en option, deux lignes) ; canal, date, empreinte de la version transmise ; le signalement exige une session passkey. **Accusé** déposé une fois, **retours** (SOC-138), **relances** à l'échéance de l'établissement (SOC-139, `relance_ip_jours`).
* **Accès** : la cellule (membre actif, `suivi.ip.lire`) voit tout ; un rédacteur voit **son** dossier et son statut, **jamais les suites** (R-SOC12) ; tout autre reçoit « introuvable ». Un membre empêché comme **auteur présumé** n'a plus aucun accès (CSOC-02) et la cellule décide sans lui. Chaque lecture et chaque geste est tracé dans `ent_sui_acces`, dans la même transaction, sans contenu.
* **Droits** (sans rôle par défaut) : `suivi.ip.rediger|valider|transmettre|lire`, `suivi.signalement.rediger|transmettre`. Routes `/suivi/protection/...` (sans cache).

## Écrans web (SO1 et SO2)
* `/web/suivi/protection` : **les numéros d'urgence (17, 15, 119) s'affichent avant tout formulaire** (R-SOC8) ; ouverture d'un dossier (démarche, élève), liste, détail avec versions (texte déchiffré par le serveur), nouvelle version, validation (session passkey), décision sur l'information des titulaires, transmission (moyen, copie CRIP pour un signalement), retours, clôture. Les gestes proposés suivent l'état (`modele::gestes`, testé) ; le serveur refuse tout geste hors droit, hors rôle ou sans passkey.
* `/web/suivi/configuration` : niveaux d'activation (lecture) et cellule protection, déclaration d'un empêchement.
* Pas d'entrée de menu (point chaud `navigation.rs`) : elle viendra avec le lot de navigation, après le versement des examens. Pas de mobile : la conception place le mobile du suivi en SO10 (préoccupation hors ligne chiffrée, écran sécurisé), après SO4.
* Complément après transmission : une nouvelle version se valide puis repart, le dossier reste « transmis » (corrigé pendant l'écriture des écrans).

## Vérifié, non vérifié
Vérifié : clippy `-D warnings` (ent-db, ent-api), tests `migrat` (10), `registre_donnees` (15) et `ent-auth` (70), migrations rejouées deux fois sur PostgreSQL 16 ; web : clippy `-D warnings` (ent-web-app, ent-web-api), tests de logique (3). La compilation wasm32 n'est pas vérifiée localement (cible absente) : première vérification en CI. **Non exécuté localement** : les quatre scénarios labo de `tests_suivi_so2.rs` (mémoire du conteneur) ; ils tournent dans la CI de grappe.

## Hors du lot
Génération du PDF signé et de l'impression filigranée (SOC-145, avec le coffre C4), modèles départementaux d'IP (`ent_sui_modele_ip`), événements muets, aide à la rédaction et rappel des textes, écrans web et mobile (lot suivant), préoccupations entrantes (SO3).
