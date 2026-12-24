# Socle 38, examens : errata en salle (EXA-422) et cérémonies côté personnel sur mobile — livraison

## Errata (EXA-422)
- **Serveur** (migration 2776, `ent-db/src/examens_errata.rs`, `ent-api/src/examens_errata.rs`) :
  `GET/POST /examens/epreuves/{id}/errata`, `GET /examens/mes-errata`, `POST /examens/errata/{id}/lu` (réponses `no-store`).
  - Publier : la gestion des examens seule (`ExamensSessionGerer`), épreuve prévue, texte borné à 600 caractères, numérotation sérialisée par un verrou de l'épreuve, événement `examens.erratum`.
  - Lire : la gestion (avec le suivi de lecture : nombre de lus sur nombre d'attendus) ou toute personne affectée à une salle de l'épreuve (surveillant ou responsable) ; un tiers reçoit « interdit ».
  - Accuser réception : idempotent, réservé aux personnes affectées.
- **Web** : section « Errata » de l'organisation d'une épreuve (rédiger, relire, suivi de lecture).
- **Android et iOS** : dans « Surveillance » : pastille « non lus » sur la liste des épreuves, section « Errata du sujet », bouton « J'ai lu, à annoncer en salle » (clé d'idempotence par erratum).

## Cérémonies de remise, côté personnel (mobile)
- **Serveur** : `GET /examens/ceremonies/{id}/reponses` : **nombres seulement** (invités, confirmés, déclinés, attendus, accords manquants, oppositions), jamais de nom ni de motif.
- **Mobile (Android, iOS)** : module « Cérémonies » (ordre 270, droit `examens.session_gerer`) : liste, création, réponses, convocations, tenue, annulation ; envoi aux familles et annulation demandent une confirmation. L'invitation des élèves, les accords de publication et les oppositions restent sur le web.

## Voyages : fiche d'appel et appels d'étape hors ligne (VOY-203, CV-41)
- **Serveur** : `GET /voyages/{id}/appel/fiche` (`voyages_appels_repo.rs`, sans migration) : porteur et encadrants de la sortie seulement (sinon « introuvable »), sortie prête ou en cours ; étapes, participants attendus (identifiants), trois contacts d'urgence validés au plus, adultes de la sortie. **Aucune donnée de santé.**
- **Synchronisation** : elle utilise `POST /voyages/{id}/appels-etape` du lot V6a (PR 705, qui remplace la 678 ; cette PR doit être versée après elle). Tant que cette PR n'est pas versée, l'envoi reçoit « introuvable » et les appels restent sur le téléphone.
- **Mobile** : la fiche est prise tant que le réseau est là et gardée chiffrée jusqu'à la fin de la sortie + 1 jour, 14 jours au plus (`EntreeCache.plafondMs` / `plafond`, 24 h par défaut pour tout le reste). Appel sans réseau : clé d'appareil et heure du geste, journal chiffré, envoi par lots de 50 avec une clé d'idempotence neuve par essai (`cle_client` empêche tout doublon), bilan lisible, absents à retrouver tout de suite (noms pris sur la fiche). Le journal de toutes les sorties part à l'ouverture de l'appli, au retour au premier plan et depuis l'écran Voyages ; un appel refusé reste sur le téléphone (renvoyer avec la liste à jour, ou abandonner). Fiche et journal sont effacés à la déconnexion et à la perte de session.

## Limites connues
- Aucune notification n'est envoyée pour un erratum ni pour une cérémonie (convocation ou annulation) : les écrans le disent. Les événements métier sont publiés, sans consommateur.
- Pas d'écoute du retour réseau appli ouverte sur un autre écran : l'envoi repart au prochain retour au premier plan ou sur l'écran Voyages.
- Téléphone perdu (CV-40) : la fiche et le journal s'effacent au prochain contact avec le serveur, pas avant.
- L'appel de départ (V3) n'est pas fait ici ; l'appel d'étape ne se synchronise que pour une sortie en cours ou terminée avant le retour (règle du lot V6a).
- Un élève non pointé est compté absent (le lot V6a ne connaît que les présents).

## Vérifié
- DB (`--features labo`) : `errata_publication_reception_accuse_et_suivi`, `ex15_ceremonie_accord_opposition_liste`, `ex6_emargement_absents_incidents_convocations`, `fiche_d_appel_droits_attendus_et_contacts` verts.
- Android `:core:test` complet vert ; web : test natif, clippy ssr et wasm32, `cargo fmt --check` verts.
- **Non compilés ici** : les écrans Compose et tout le code iOS (la CI mobile en est le premier verdict).
