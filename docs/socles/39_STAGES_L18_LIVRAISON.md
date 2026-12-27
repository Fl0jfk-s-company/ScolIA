# Socle 39, stages (lot L18) : livraison

Branche `claude/project-thread-oqwiiw`, 27 décembre 2026. Conception : socle 39.

## Livré (serveur et web ; mobile quand un écran élève existe)
- ST3 : lien personnel du tuteur, signalements, alerte de l'élève, incidents, interruption, rupture, accident.
- ST3a : mise à l'abri (coupure de tous les accès de l'organisme, message neutre envoyé par un humain, numéro d'urgence).
- ST4, ST5 : visites et accueil, évaluation et positionnements (source `pfmp`), attestation, décompte des semaines.
- ST2 : travaux réglementés, dérogations, aptitude (oui, non, à revoir), gratification, plafond de six mois.
- ST6 : allocation de PFMP en mode suivi (rien n'est transmis à ApLyPro).
- ST8 : suivi de la période de 3e et seconde, conventions importées, immersion.
- ST9, ST11 : mobilité internationale, pilotage, relance des organismes, journal de recherche.
- Le calendrier fait passer un stage signé « en cours » puis « terminé » (tâche `stages.avancement`).

- ST7 : un élève en stage n'a plus de cours à son emploi du temps (web, Android, iOS, agenda exporté) ; l'appel et
  l'emploi du temps lisent la même règle (`ent_eleve_en_stage`). Sur le pilotage, les cours touchés par une période,
  par classe et par intervenant, avec des dates à simuler.
  La même règle vaut pour la vie scolaire (contre-revue) : un élève en stage n'est ni compté en permanence, ni annoncé « en cours »
  par « où est l'élève », ni prévenu (lui et sa famille) d'un changement de cours ce jour-là.

Migrations 7320 à 7347. Base empilée : paquet 15 (PR 776).

## Écart avec D-052
La PFMP (dispositif `pfmp`, migration 7323) est ajoutée aux dispositifs, **inactive par défaut**. D-052 écartait le
lycée professionnel ; la section 39 des socles l'inclut. Accord du coordinateur le 27 décembre 2026.

## Pas fait
- ST7 : la vue jour de l'emploi du temps affiche « aucun cours » sans dire « en stage » ; sa correction n'a pas été
  rejouée au navigateur.
- ST7 : seuls les publics « classe entière » comptent ; pas de salles nommées libérées ni d'emploi du temps de
  remplacement pour l'élève resté au lycée.
- ST1 : offres et candidatures, avenants, reprise des données de l'ancien module.
- Tournées, ordres de mission, hors-ligne mobile ; parcours Avenir ; alerte d'échéance de l'allocation ; RIB ;
  conservation et purges (ST12) ; IA (ST10).
- Applis Android (module `app`) et iOS non compilées.

## Montants légaux (vérifiés le 27 décembre 2026)
Tous sont datés, et l'établissement peut ajouter sa propre version en citant un texte (migration 7346).

| Montant | Valeur | Source |
|---|---|---|
| Allocation de PFMP, 30 niveaux | 10, 15 ou 20 € par jour, plafond par niveau et rentrée | [Arrêté du 11 août 2023, version en vigueur au 11 juillet 2026](https://www.legifrance.gouv.fr/loda/id/JORFTEXT000047963979/), modifié par l'[arrêté du 22 avril 2026](https://www.legifrance.gouv.fr/jorf/id/JORFTEXT000054408010) ; [fiche du ministère](https://eduscol.education.gouv.fr/5478/allocation-de-stage-au-lycee-professionnel) |
| Gratification minimale | 4,35 € de l'heure en 2024 et 2025, 4,50 € en 2026 et en 2027 | [service-public](https://entreprendre.service-public.gouv.fr/vosdroits/F32131) ; [plafond 2027, arrêté du 18 novembre 2026](https://www.legifrance.gouv.fr/jorf/id/JORFTEXT000055159295) |

- **Deux écarts entre sources officielles** : bac pro en un an (arrêté 1 000 €, foire aux questions 800 € à la rentrée
  2026) et BNMA en un an (arrêté 900 €, fiche 800 €). L'arrêté est retenu, l'écart est écrit dans le barème.
- CAP en trois ans : la 2e et la 3e année partagent un seul plafond de 525 €, et le calcul en tient compte.
- Non repris : les formations du ministère de la Mer.
- Lycées agricoles : la gratification n'est due qu'au-delà de trois mois (66 jours). Le seuil appliqué est celui de
  droit commun, 44 jours.

## Constat hors lot
La construction de développement du WebAssembly (`cargo leptos build`) dépasse la limite d'un million de fonctions
(`wasm-bindgen`). Contournement : `CARGO_PROFILE_DEV_OPT_LEVEL=1`.
