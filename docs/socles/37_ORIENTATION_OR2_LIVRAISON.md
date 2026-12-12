# Socle 37 (orientation), lot OR2 : livraison

Conception : `docs/socles/37_ORIENTATION.md` (branche `claude/project-thread-ojvbza`), §7, §19.1, §19.2, §23. Migrations 2742 et 2743.

## Ce que le lot fournit
| Brique | Contenu | Où |
|---|---|---|
| Plan de l'année | un plan par année ; par niveau, objectifs et demi-journées prévues (0 à 40, préréglage 4) ; publication avec verrou de version ; reprise des niveaux d'une autre année dans un plan encore vide (ORI-101) | `ori_plan`, `ori_plan_niveau`, `…/annees/{a}/plan[/niveaux/{n}\|/reprise\|/publication]` |
| Couverture | demi-journées **planifiées** (activités publiées, tenues ou au bilan, dont le type compte en demi-journée ; 6 h ou plus = 2 demi-journées, sinon 1) comparées au prévu, par niveau ; aucun barème (R-OR13) | `GET …/annees/{a}/couverture` |
| Activités | brouillon → publiée → tenue → bilan, ou annulée avec motif ; jamais effacée une fois publiée (déclencheur) ; modification bornée à l'année scolaire ; version lue obligatoire | `ori_activite`, `…/annees/{a}/activites`, `/orientation/activites/{id}[/publication\|/annulation\|/tenue\|/bilan]` |
| Public visé | niveau, classe ou groupe (un seul par ligne, de l'année de l'activité) ; figé à la publication | `ori_activite_public`, `…/public` |
| Participants (R-OR5) | à la publication d'une activité **imposée**, une participation par élève **affecté à la date de l'activité** (un élève parti avant n'est pas retenu) ; à volontaires : inscription, capacité, liste d'attente qui avance à la désinscription | `ori_participation`, `…/participations` |
| Pointage | présent, absent, excusé, effacé ; par un **encadrant de l'activité** ou un porteur de `orientation.plan_gerer` ; activité commencée ou tenue ; bilan par l'un ou l'autre | `…/participations/{eleve}/pointage`, `…/bilan` |
| Encadrants et intervenants | encadrants = personnes de l'établissement ; intervenants extérieurs sans compte et sans donnée d'élève (R-OR6), confirmés ou à confirmer, archivés jamais supprimés | `ori_activite_encadrant`, `ori_intervenant`, `ori_activite_intervenant` |
| Événements | `orientation.plan_publie`, `orientation.activite_publiee`, `orientation.activite_annulee` dans la transaction (outbox) | `ent-db/src/orientation_or2.rs` |
| Écrans Leptos | `/web/orientation` : sections Plan de l'année, Activités (création, public, équipe, publication, pointage, tenue, bilan, annulation), Intervenants ; heures saisies et affichées à l'heure de Paris | `web/crates/ent-web-app/src/modules/orientation/` |

## Droits
Aucune nouvelle action. Écriture : `orientation.plan_gerer` (direction, administrateur). Lecture du plan et des activités : `orientation.plan_gerer`, `orientation.catalogue_gerer` ou **encadrant** d'au moins une activité (un encadrant ne voit que ses activités, leurs participants, et pointe). Professeur sans lien, famille, élève, comptabilité : refusés (testé).

## Écarts et limites
- **Inscription par l'élève ou la famille** (activités à volontaires) : le serveur sait inscrire, désinscrire et gérer l'attente (secrétariat ou encadrant) ; l'écran web n'offre pas encore la recherche d'élève. À brancher avec le portail élève/famille (OR4, OR11).
- **Réservation de salle (agenda, 19) et sortie (42)** : le lieu est un texte libre ; les rattachements arriveront par une migration d'un lot suivant.
- **Activité sur plusieurs jours** : acceptée par le serveur (14 jours au plus), l'écran n'offre qu'un jour.
- **Appel** : la source `appel` du pointage est prévue au schéma ; le raccordement à l'appel de la vie scolaire n'est pas fait.
- **Mobile** (D-003, une appli par plateforme) : module « Orientation » Android (`core/Orientation.kt`, `ecrans/Orientation.kt`) et iOS (`ScolIACore/Orientation.swift`, `ScolIAUI/Orientation.swift`) : mes activités, participants, pointage présent, absent, excusé. Route `GET /orientation/mes-activites` sans année, alias `POST` du pointage (les clients mobiles n'envoient que GET et POST). Proposé aux enseignants, au secrétariat et à la direction ; le serveur ne rend que les activités dont le compte est encadrant. **Non compilé ici** (Gradle et Xcode indisponibles) : tests unitaires `OrientationTest.kt` et `OrientationTests.swift` écrits, à exécuter en CI mobile.
- Convention de couverture (6 h = 2 demi-journées) proposée, à valider avec la direction.

## Vérifications
Tests unitaires (demi-journées, écart, intervenant, heure de Paris été/hiver, libellés) ; 5 tests `ent-db` sur PostgreSQL local sous RLS stricte (`tests_orientation_or2.rs` : droits, plan et couverture, participants à la date, pointage par encadrant, volontaires et attente) ; registre des données, politiques RLS et séparation des routes.
