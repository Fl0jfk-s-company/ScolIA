# Socle 12 — lot AS9a (code) : dossier annuel d'assiduité et trace de transmission

**Date :** 2026-12-12 — **Niveau :** implémenté + testé (tests de base en CI) ; **non validé par Florian, pas prêt pilote.**
**Conception :** `12_ASSIDUITE.md` §13.3, §13.6, §22.6 (RA-10, R-AS16, R-AS26). **Migration 2291** (plage 2240–2259 ; numéro sous 6429).

## Livré
- **Dossier annuel (R131-6)** : un par élève et par année scolaire (rentrée au 1er août), ouvert au premier geste (idempotent), un **référent** désigné (membre du personnel, tracé dans la chronologie), **clos** en fin d'année (plus d'événement ensuite).
- **Chronologie en ajout seul** : entretien, commission éducative, engagement (avec échéance), suite donnée, référent, note interne. Un libellé de 500 caractères au plus, **sans information de santé** (rappelé à l'écran). Une erreur s'**annule avec un motif** : la ligne reste (déclencheur de base). Le nombre de contacts avec la famille de l'année (AS5) est rappelé ; leur détail reste dans l'onglet « Contacts et courriers ».
- **Famille (RA-10)** : `GET /moi/eleves/{id}/dossier-assiduite` rend les seules lignes **ouvertes à la famille** par la vie scolaire : ni auteur, ni note interne, ni ligne annulée. Responsable avec autorité parentale ou payeur, ou élève majeur ; même réponse « interdit » pour un inconnu.
- **Transmission d'un signalement** : la direction (`discipline.gerer`) note « transmis le …, outil ADESCO / MIMOSA / courrier / courriel / autre, référence » sur un signalement **émis** ; une seule fois, immuable, lisible de la vie scolaire (`assiduite.suivre`). ScolIA n'appelle aucun outil académique (R-AS26).
- **API** (`assiduite_verification.rs`) : `GET/POST /assiduite/eleves/{id}/dossier-annuel`, `POST …/evenements`, `POST …/referent`, `POST …/cloture`, `POST /assiduite/dossier-annuel/evenements/{id}/annulation`, `GET /moi/eleves/{id}/dossier-assiduite`, `GET/POST /vs/signalements/{id}/transmission`.
- **Web** : onglet « Dossier annuel » du dossier d'assiduité de l'élève (chronologie, noter un événement, annuler, clore) ; trace et formulaire de transmission sous chaque signalement émis. La liste « Ce que ScolIA ne fait pas encore » est réduite aux trois manques restants.

## Limites (à ne pas masquer)
1. Le **référent** se désigne par l'API ; l'écran web n'a pas encore le sélecteur de personnel.
2. Pas d'**alertes automatiques** du §13.4 (absences répétées, persistance, tendance) ni de profils académiques ; pas d'**export PDF/CSV** du signalement ni de validation par passkey (reste du lot AS9).
3. Pas d'écran famille ni mobile du dossier (lecture serveur seulement) ; les tâches complexes restent sur le web (D-003).
4. Un dossier clos ne se rouvre pas (aucune réouverture dans ce lot).
