# Socle 36, lot SO5 : psychologue, coordination (livraison)

Conception : `36_SUIVI_SOCIAL.md` §14.5 (SOC-170 à SOC-175), R-SOC6, R-SOC17, R-SOC18 ; DSOC-02, DSOC-03, DSOC-12. Niveau 1 : **toute opération exige l'attestation du DPO** (niveau `n1` actif). Sans elle, le serveur refuse tout ; l'activation reste impossible sans attestation.

## Livré (serveur, web)
| Point | Contenu |
|---|---|
| Migration 2726 | `ent_sui_entretien`, `ent_sui_suivi`, `ent_sui_consentement`, `ent_sui_opposition_eleve`, `ent_sui_communication`, `ent_sui_acces_majeur` ; RLS ; entretiens et communications en ajout seul ; une colonne de fin posée une fois (`ent_trg_sui_so5_fin_unique`) |
| Droits | `suivi.psy.saisir` (psychologue), `suivi.communication.lire` (parent), `suivi.acces_majeur.gerer` (élève) |
| Entretien | jour (pas dans le futur, 60 jours au plus), durée 5 à 480 min, nature neutre ; **aucune note** (le cabinet N-2 viendra avec l'HDS) |
| Suivi | un seul suivi vivant par élève ; clôture une fois |
| Consentement | accord d'un titulaire à autorité parentale active (bilan, suivi) ; retrait une fois |
| Opposition | l'élève s'oppose à une communication à ses parents ; refus de l'envoi, sauf décision expresse du professionnel, enregistrée (`malgre_opposition`) |
| Communication | dans l'ENT, texte scellé, **aucun courriel** ; destinataire : titulaire à autorité parentale active ; pour un élève qui décide seul, seulement un titulaire que l'élève a autorisé ; lue en clair par le seul destinataire encore habilité |
| Accès majeur | l'élève qui décide seul ouvre et retire l'accès d'un de ses responsables |
| Routes | `/suivi/psy/{entretiens,suivis,consentements,oppositions,communications}`, `/suivi/communications/recues`, `/suivi/acces-majeur` |
| Web | `/web/suivi/psy` (entretiens, suivis), `/web/suivi/communications` (messages du psychologue au titulaire) |
| Journal | chaque acte est tracé (R-SOC17) ; lecture des consentements, oppositions et communications comprise |

## Hors du lot (à venir)
Formulaires web des consentements, de l'opposition et de l'envoi d'une communication (le choix d'un titulaire demande l'écran de liens familiaux) ; écran de l'élève majeur ; notes héritées (SOC-182, 183) ; rapport annuel anonyme (SOC-181) ; cabinet N-2 (SO8) ; mobile (SO10, côté personnel).

## Vérifications
Migration rejouée deux fois en PG16 ; ent-auth, registres, fusion, séparation de routes ; clippy `-D warnings` ; scénario labo `tests_suivi_so5.rs` (joué en CI de cluster).
