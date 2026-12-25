# Socle 10 — lot T9 (abonnements iCal à jeton) — rapport de code

Empilé sur T13 (branche `claude/project-thread-75i3xb`). Conception : `docs/socles/10_EMPLOI_DU_TEMPS.md` §13.4, EDT-116, D14, CL-25, CL-54.
**Niveau : implémenté + testé en local (PostgreSQL 16) ; CI GitHub non lancée ; non validé par Florian ; test manuel Apple/Google/Outlook non fait ; pas prêt pilote.**

| Élément | Détail |
|---|---|
| Migration | `458_edt_t9_abonnements` : `ent_edt_abonnement` (cible `moi`/`eleve`, empreinte SHA-256 du jeton seule, `expire_le`, `revoque_le`, `dernier_acces_le`), RLS dans le même fichier. Numéro 458 pris sur la plage réservée à T11 (459 reste libre pour T11). |
| Droit | `edt.abonner` : direction, secrétariat, vie scolaire, professeurs, personnels. Familles et élèves n'ont pas de modèle de droits : le contrôle est l'accès à l'EDT de l'élève visé (D-022), à la création **et à chaque lecture du flux**. |
| Routes | `GET/POST /edt/abonnements`, `DELETE /edt/abonnements/{id}`, **publique** `GET /edt/abonnements/flux/{jeton}.ics` (liste des routes publiques de la matrice de séparation mise à jour). |
| Jeton | 244 bits, montré une fois, haché en base ; 5 abonnements actifs par compte ; validité 400 jours (on en crée un autre ; pas de renouvellement silencieux). |
| Flux | rôle du compte relu, droits relus, fuseau du site (`Europe/Paris` à défaut) ; fenêtre veille → 8 semaines ; instants calculés par PostgreSQL, rendus en UTC avec `X-WR-TIMEZONE` (pas d'heure Europe/Paris en dur : CL-24, CL-25) ; `UID` stable par séance d'origine (une séance déplacée garde son `UID`) ; `STATUS:CANCELLED` pour une annulée ; `SEQUENCE` 1 pour une séance modifiée ; lignes pliées à 75 octets ; `no-store`, `noindex`. |
| Minimisation | matière, classe, lieu, état. Ni motif, ni liste d'élèves, ni nom d'intervenant (Q-EDT8 à décider). |
| Introuvable | jeton inconnu, mal formé, révoqué, expiré, droits retirés ou rôle perdu : 404 identique. Élève sorti : plus de séance, flux vide. |

**Tests** : 2 scénarios Postgres (flux du professeur, heure UTC, séance annulée gardant son `UID`, motif interne absent, jeton absent en clair de la base, révocation immédiate, révocation d'autrui introuvable ; responsable : enfant d'une autre famille refusé, droits relus après perte de rôle, expiration, plafond), 2 tests purs (jeton, empreinte), 1 test de rendu (`edt_t9::tests`), test des droits par défaut, spécifications de séparation.

**Limites** : `TZID` du §13.4 remplacé par UTC + `X-WR-TIMEZONE` (évite d'émettre un `VTIMEZONE` par fuseau) ; le flux lit l'état d'`edt_semaine` (créneaux, déplacements, exceptions) et suivra la bascule T11 vers les séances du socle 10 ; anciennes routes `.ics` sous session **non retirées** (retrait avec T11) ; pas de limitation de débit propre ; pas de choix du nom d'intervenant ; pas de coupure à la majorité (CL-69, socle 4) ; aucun écran de gestion des abonnements (T12) ; une seule fenêtre de 8 semaines, la rétention historique n'est pas servie ; revue sécurité (`security-review`) à faire par un autre fil.

**Complément du 2026-12-24 (audit de sécurité)** : le flux se tait aussi quand l'accès du compte est suspendu par son engagement (`ent_agent_acces_suspendu`), comme la connexion ; même règle, plus l'état et la date de fin de l'accès, pour l'agenda du travail à faire (`cahier_c3`).
