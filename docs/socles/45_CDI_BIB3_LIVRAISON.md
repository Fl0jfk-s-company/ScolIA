# Socle 45 (CDI), lot BIB3 — première tranche : mes prêts, réservations, vue famille (livraison)

Statut : **implémenté, testé par scénarios Postgres (CI)**, non validé en pilote. Migration **2913**. Dépend de la PR 574 (BIB0 à BIB2).

## Ce que la tranche livre

| Action | Livré |
|---|---|
| CDI-163 « mes prêts » | `GET /cdi/moi/prets` : mes prêts en cours (avec titres : ce sont les miens), mes réservations et mon rang. L'emprunteur est **toujours déduit de la session** (`ent_personne.user_id`) : aucune route ne reçoit un identifiant de personne. |
| CDI-153 réserver | `POST /cdi/moi/reservations` : exige le module ouvert, une carte d'emprunteur dont la catégorie ouvre la réservation, un fonds entièrement sorti (un exemplaire disponible s'emprunte), pas de prêt en cours du même titre, une réservation active par notice et personne ; file sérialisée par notice. |
| CDI-154 annuler | `POST /cdi/moi/reservations/{id}/annulation` ; une mise de côté annulée repart vers la réservation suivante. |
| CDI-155 mise de côté | au retour, l'exemplaire (statut `reserve`, 7 jours) est proposé à la première réservation en attente ; seul le réservataire peut l'emprunter au comptoir. |
| CDI-156 expiration | `cdi_reservations_expirer` (et `POST /cdi/reservations/expiration`, droit `cdi.parametrer`) : la mise de côté non retirée expire, l'exemplaire passe à la suivante. |
| CDI-151, 152 prolonger | refus si une réservation attend la notice (comptoir et libre-service) ; `POST /cdi/moi/prets/{id}/prolongation` : le prêt d'un autre est introuvable (même réponse qu'un prêt inconnu). |
| CDI-164 famille | `GET /cdi/enfants/{eleve_id}/prets` : nombre, retards, prochaine échéance, **jamais un titre** (R-CDI3) ; lien actif du compte sur l'élève exigé. |
| R-CDI1 | une réservation close (retirée, annulée, expirée) perd sa personne dans la même instruction (contrainte en base) : aucun historique de lecture ; une réservation close ne se modifie ni ne se supprime. |

Tests : `tests_cdi_bib3.rs` (3 scénarios : file, mise de côté et retrait ; expiration, annulation et passage à la suivante ; vue de la famille sans titre).

## Limites connues (à ne pas masquer)

1. **Pas d'avis ni de relances** : « ta réservation est disponible » (CDI-261) et les relances graduées (CDI-171 à CDI-173) exigent des natures déclarées au socle 8 ; elles suivent avec le lot N11 de ce socle.
2. **Échéances non reportées** pendant les vacances et fermetures (R-CDI8) : lien avec le calendrier du socle 5.
3. **`cdi_reservations_expirer` n'est pas planifiée** : lancée à la demande ou par la planification du serveur (à brancher).
4. **Un exemplaire qui redevient disponible autrement qu'au retour** (retour de réparation, nouvel exemplaire) n'est pas encore proposé à la file : il le sera au prochain retour ou à l'expiration.
5. Pas d'écran ; CDI-165 (demande des titres au documentaliste), CDI-167, CDI-168, CDI-242 (bilan au départ), tuiles du socle 29 : suite de BIB3.
