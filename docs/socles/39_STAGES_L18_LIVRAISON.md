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

Migrations 7320 à 7346. Base empilée : paquet 15 (PR 776).

## Écart avec D-052
La PFMP (dispositif `pfmp`, migration 7323) est ajoutée aux dispositifs, **inactive par défaut**. D-052 écartait le
lycée professionnel ; la section 39 des socles l'inclut. Accord du coordinateur le 27 décembre 2026.

## Pas fait
- ST7 : seuls les publics « classe entière » comptent ; pas de salles nommées libérées ni d'emploi du temps de
  remplacement pour l'élève resté au lycée.
- ST1 : offres et candidatures, avenants, reprise des données de l'ancien module.
- Tournées, ordres de mission, hors-ligne mobile ; parcours Avenir ; alerte d'échéance de l'allocation ; RIB ;
  conservation et purges (ST12) ; IA (ST10).
- Applis Android (module `app`) et iOS non compilées.

## Valeurs à vérifier sur les textes officiels
Barème de l'allocation (plusieurs plafonds laissés vides), minimum horaire de gratification.

## Constat hors lot
La construction de développement du WebAssembly (`cargo leptos build`) dépasse la limite d'un million de fonctions
(`wasm-bindgen`). Contournement : `CARGO_PROFILE_DEV_OPT_LEVEL=1`.
