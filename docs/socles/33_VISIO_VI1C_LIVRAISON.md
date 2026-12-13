# Socle 33 (visio), lot VI1c : entrer dans la salle d'un rendez-vous (livraison)

**Date :** 2026-12-07. **Branche :** `claude/project-thread-gb2pp3`. **Migration :** aucune (schéma 2660).

## Contenu
- **Droits** (`ent-auth`) : `visio.entrer` (tout le personnel ; le contexte de la salle décide, R-VI1 ; les familles n'ont aucun droit de catalogue, la réservation du rendez-vous fait foi), `visio.animer` (administration, direction, administratif, vie scolaire, professeurs, infirmerie, psychologues), `visio.parametrer` (administration, direction). Portée établissement ; `Action::TOUTES` passe à 339.
- **Dépôt** (`ent-db/src/visio_rdv.rs`) : `visio_rejoindre_rdv_a` et `visio_admettre_rdv_a`. Les participants attendus sont **lus dans le rendez-vous** (R-VI4) : l'enseignant du créneau est l'hôte, le parent qui a réservé est le participant, toute autre personne reçoit « introuvable ». La salle d'un rendez-vous a toujours une **salle d'attente** : l'hôte ouvre la session, le parent attend l'admission, aucun jeton avant (R-VI2, R-VI8) ; le parent arrivé avant l'hôte est refusé. L'horaire (ouverture 10 min avant, fermeture 15 min après) est contrôlé par `ent_visio::regles::controler_entree`. Nom affiché : nom d'usage du compte, jamais l'adresse électronique (R-VI9).
- **Routes** (`ent-api/src/visio.rs`) : `POST /visio/rdv/{creneau_id}/rejoindre` (réponse `attente` ou `admis` avec adresse du serveur, nom opaque de la salle, jeton de 2 min, rôle ; `Cache-Control: no-store`), `POST /visio/rdv/{creneau_id}/admettre`. Le serveur média se configure par `ENT_LIVEKIT_URL`, `ENT_LIVEKIT_CLE_API`, `ENT_LIVEKIT_SECRET_API` ; sans eux : 503. Ces routes sont ajoutées à la liste « aucune route sans session ».

## Vérifications
`cargo test -p ent-auth` vert ; `cargo check` propre sur `ent-db` et `ent-api` ; tests de base `tests_visio_vi1::rdv` (hôte, attente, admission, tiers, horaire) en CI.

## Suite
Transport HTTP réel (retrait et fermeture côté LiveKit), page d'entrée Leptos, annulation et déplacement du rendez-vous qui ferment la salle (R-VI3), puis VI2 (classe virtuelle).
