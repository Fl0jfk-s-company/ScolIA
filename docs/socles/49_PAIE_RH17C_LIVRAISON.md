# Socle 49 (paie) — livraison des lots RH17c et RH18c : persistance des DSN

Migration **2997**, module `ent-db::paie_dsn`, types `ent-types::paie_rh`, droits `paie.dsn.generer` et `paie.dsn.deposer` (aucun profil historique ne les détient, D-017).

- `dsn_enregistrer_a` : enregistre les métadonnées d'une DSN générée par `ent-dsn` (empreinte du fichier chiffré, normes, anomalies sans valeur) ; sans anomalie bloquante elle est `controlee`, sinon `generee`. **R-RH61** : un annule et remplace vise le même mois, la même nature, la même norme d'environnement et le rang précédent ; unicité par mois, nature, rang, environnement, employeur (mensuelle) et salarié (signalement) ; une DSN fautive jamais déposée est « abandonnee » quand on la régénère.
- `dsn_deposer_a` : seule une DSN `controlee` se dépose (**R-RH55**, doublé par une contrainte SQL) ; chaque anomalie non bloquante est motivée (motif et auteur gardés).
- `dsn_retour_a` : rattachement par empreinte, application par `ent_dsn::retour::appliquer` (états acceptée ou rejetée, tâches datées sans donnée personnelle), taux de prélèvement reçus enregistrés en ajout seul.
- Gardes SQL : machine d'états sans saut, contenu figé, aucune suppression, retours et taux en ajout seul.

Tests : `tests_paie_dsn` (5 scénarios, feature `labo`). **Non exécutés en local** : la compilation des tests d'`ent-db` dépasse la mémoire de l'environnement de développement ; la migration a été rejouée deux fois et ses gardes éprouvées sur un schéma réduit (PostgreSQL 16), `cargo check -p ent-db` est vert. La CI d'ENT exécute les tests sur base.

**Limite connue (contre-revue du 22/12)** : `POST /paie/dsn` fait confiance aux anomalies et à l'empreinte envoyées par l'appelant, le serveur n'ayant pas le fichier. Tant que la génération et le contrôle `ent-dsn` ne sont pas exécutés côté serveur (avec le stockage de l'objet), R-RH55 peut être contournée par un appelant qui a le droit `paie.dsn.generer`.

Hors lot : routes HTTP et écrans, lecture des fichiers de retour (RH18d), calcul de la paie avec le taux reçu, stockage de l'objet chiffré, tâches de la gestionnaire.
