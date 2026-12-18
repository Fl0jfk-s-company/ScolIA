# Socle 33 (visio), lot VI1e : fermeture de la salle d'un rendez-vous annulé

**Statut : implémenté ; test de base de données écrit (exécuté par le CI, labo), non validé en conditions réelles.**

- `ent-db` : `visio_fermer_rdv_annule_a(etab, creneau, serveur, maintenant)`. Si la salle du rendez-vous a une session ouverte,
  la session est fermée avec la cause `contexte_annule` (sorties de tous), puis `ServeurMedia::fermer` coupe la salle (R-VI3).
  Sans salle ni session ouverte : `false`, aucun effet. Idempotent. Une panne du serveur média ne défait pas la fermeture en base
  (les jetons expirent en 2 minutes).
- `ent-api` : `POST /rencontres/creneaux/{id}/annuler` ferme la salle après l'annulation réussie. Sans serveur média configuré, rien
  à faire. Une erreur de fermeture est journalisée sans faire échouer l'annulation.
- Test : `tests_visio_vi1::rdv::rdv_annule_ferme_la_session_et_la_salle_media`.

## Reste
Déplacement et blocage de créneau (même fermeture), exclusion par l'hôte (route), page d'entrée Leptos, puis VI2.
