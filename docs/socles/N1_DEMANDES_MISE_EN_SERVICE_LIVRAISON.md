# N1 — Module Demandes : mise en service de bout en bout (2026-12-24)

Branche `claude/project-thread-gpvgzb`, sans PR ouverte. Origine : usages bloquants de `audits/COMPARAISON_MAIN_ENT_2026-12-22.md` (partie 3 bis).

## Implémenté

- Ouverture par défaut : au démarrage puis toutes les 10 minutes, chaque établissement reçoit ses services et ses démarches actives pour les publics prévus (`ent-db/src/demandes_service.rs`, `ent-api/src/taches.rs`). Un réglage déjà posé n'est jamais écrasé.
- Réglages (`/web/demandes/reglages`, droit `demandes.parametrer`) : démarche active, publics, service destinataire, membres, nouveau service.
- Dépôt avec les informations typées de la démarche (web, Android, iOS), par le personnel et les familles.
- Page d'une demande (`/web/demandes/{id}`) : prise en charge, échanges, note interne, pièces jointes (stockage objet, lien court après contrôle d'accès), clôture avec issue.
- Avis au service au dépôt, au demandeur à la réponse, à la prise et à la clôture.
- Registre santé et sécurité (`/web/demandes/registre-sst`) : démarche `securite.signalement_rsst`, fiche refusée sans signature, lecture réservée au personnel.
- Après relecture sécurité et RGPD : les mesures du registre sont saisies à part (jamais tirées des échanges) ; avertissement « aucune information médicale » avant le dépôt ; nom de l'agent masqué par défaut pour le reste du personnel (réglable) et durée de conservation d'une fiche (60 mois par défaut) réglables ; une fiche ne se requalifie pas ; la purge de conservation tourne en tâche de fond et efface aussi messages, fichiers, mesures, questions de consultation et personnes visées ; la personne visée n'est jamais prévenue ; message et fichiers écrits ensemble ; les fichiers d'un message masqué ne se téléchargent plus.
- Données de démonstration : `ent-demo/src/charger_vie.rs` (`charger_demandes`).

## Écarts et limites

- Les pièces jointes ont leur propre table (`ent_dem_fichier`, migration 6820) au lieu des références au socle 7 prévues par D-036, ce port n'étant pas branché. Aucun nom de fichier n'est conservé.
- Web : un fichier par réponse dans l'écran (le serveur en accepte 4).
- Mobile : lecture de la page et réponse sans fichier ; les pièces jointes se lisent sur le web.
- « Classe concernée » (santé et sécurité) non ajoutée.
- L'avis passe par les notifications ENT (selon les préférences de chacun) ; aucun envoi d'email ou de SMS spécifique n'a été ajouté.

## Vérification

Voir le compte rendu du fil. Le code Swift n'est compilé que par la CI.
