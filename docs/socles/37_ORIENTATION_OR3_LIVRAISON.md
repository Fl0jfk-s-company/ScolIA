# Socle 37 (orientation), lot OR3 : livraison

Conception : `docs/socles/37_ORIENTATION.md` (branche `claude/project-thread-ojvbza`), entretiens, rencontres obligatoires, faits partagés par la psychologue (R-OR9, R-OR20, R-OR21). Migration 2744.

## Ce que le lot fournit
| Brique | Contenu | Où |
|---|---|---|
| Entretiens | demandé, fixé (rendez-vous à l'heure de Paris), tenu (compte rendu minimal, auteur = la personne de l'acteur), annulé avec motif ; verrou de version ; suites publiées séparément à la famille et à l'élève | `ori_entretien`, `/orientation/entretiens[/{id}/rendez-vous\|/tenue\|/suites\|/annulation]`, `/orientation/eleves/{e}/entretiens` |
| Compte rendu masqué | seuls les porteurs de `orientation.entretien_tenir` sur cet élève voient points abordés et suites ; les autres lecteurs du parcours ne voient que le fait | `compte_rendu_masque` |
| Rencontres obligatoires | ouverture par niveau (idempotente) pour les élèves affectés aujourd'hui ; tableau limité au périmètre de l'acteur (D-022), synthèse, filtre « à relancer » ; un entretien « rencontre obligatoire » tenu marque la rencontre faite ; refus ou impossibilité avec motif | `ori_rencontre_attendue`, `/orientation/rencontres[/ouverture\|/eleves/{e}]` |
| Faits partagés par la psychologue | un fait daté (120 caractères, sans contenu clinique), partagé ou retiré par la seule psychologue ; rien n'est partagé par défaut | `ori_fait_psy_partage`, `/orientation/eleves/{e}/faits-psy`, `/orientation/faits-psy/{id}/retrait` |
| Fil de parcours | entretiens tenus, faits partagés, rencontre, activités suivies, du plus récent au plus ancien, sans compte rendu | `GET /orientation/eleves/{e}/fil` |
| Événements | `orientation.entretien_demande`, `orientation.entretien_tenu`, `orientation.rencontres_ouvertes`, `orientation.rencontre_proposee`, `orientation.rencontre_faite` | `ent-db/src/orientation_or3.rs` |
| Écran Leptos | `/web/orientation`, section « Rencontres et entretiens » : tableau, campagne, entretiens par élève, fil | `web/crates/ent-web-app/src/modules/orientation/rencontres.rs` |

## Droits
`orientation.entretien_tenir` (administrateur, direction, CPE, portée par élève), `orientation.parcours_lire` (idem ; professeurs : leurs classes), `orientation.fait_psy_partager` (psychologue, établissement). L'ouverture de la campagne reste `orientation.plan_gerer`. Parent, comptabilité : refusés (testé).

## Écarts et limites
- **Visibilité famille et élève** des suites publiées : le portail famille arrive avec OR4 et OR11 ; le champ `suites_publiees_le` est prêt.
- **Mobile** : aucun écran dans ce lot (tâches de bureau : entretiens, tableau) ; à voir avec OR4.
- **Participants** d'un entretien : le serveur les gère, l'écran n'offre pas encore leur choix.
- Prise de rendez-vous dans l'agenda (`rendez_vous_id`) : colonne prévue sans lien, à brancher.

## Vérifications
Tests unitaires et tests `ent-db` sur PostgreSQL local sous RLS stricte (`tests_orientation_or3.rs`) ; droits ent-auth ; registre des données, politiques RLS, séparation des routes.
