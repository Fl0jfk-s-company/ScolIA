# Socle 14 — lot AC4 « mise en sûreté » : livraison

**Statut** : implémenté, compilation vérifiée (`cargo check` ent-db et ent-api) ; migration 2282 et scénarios `tests_accueil_ac4` joués par la CI (labo), pas en local (base locale indisponible).

## Ce qui est livré
* **R-AC14** alerte de mise en sûreté (incendie, intrusion, confinement, évacuation, autre ; réelle ou exercice), droit
  `accueil.alerte` (administration, direction, vie scolaire, accueil, secrétariat) ; une seule alerte ouverte par
  établissement (409 sinon) ; levée une seule fois, jamais supprimée (déclencheur, preuve pour la commission de sécurité).
  Événements `accueil.alerte_declenchee` et `accueil.alerte_levee` : identifiants et codes seulement.
* **R-AC15** « qui est là » : élèves présents ou en retard à l'appel du jour, internes (port d'I5 : présents, à chercher,
  infirmerie), visiteurs et accompagnants sur site (AC0, 18 h). Compteurs et identifiants, aucun nom.
* **R-AC16** pointage « en sécurité » ou « manquant » (ajout seul, dernier pointage retenu) ; liste « à chercher ».
* Routes : `GET/POST /accueil/alerte`, `POST /accueil/alerte/{id}/lever`, `GET /accueil/alerte/presents`,
  `POST /accueil/alerte/pointages`. Après l'envoi, `POST /accueil/alerte/{id}/confirmer` (2026-12-27) : l'auteur seul, 30 minutes, facultatif et jamais bloquant ; journal `alerte_confirmee`, une fois.

## Reste (suite du socle 14)
Appel d'urgence par adulte (professeurs qui pointent leur classe), personnels présents, notification aux responsables et
aux autorités, comptes rendus d'exercice (AC5), écran et mobile (AC7).
