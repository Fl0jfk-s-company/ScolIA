# Socle 16 — vérification du 29-12, lot A (M2, M3, M4, M6, M9) : livraison

État : **implémenté, non compilé, non testé** (compilation et essais faits ensuite par la session principale).

## Fait

| Lot | Gestes | Serveur | Web | Mobile |
|---|---|---|---|---|
| M2 | ajouter et retirer un participant, passer la main, fil sensible C3, historique par famille | oui | oui | — |
| M3 | écrire à un service (famille, élève) avec bandeau d'urgence ; réglages d'une boîte (délai, réponse automatique, horaires, mission, astreinte, étiquettes, échéance) ; message téléphonique ; délais par boîte | oui | oui | écrire à un service existait déjà |
| M3 | silence de crise (R-M52) pendant une intrusion ou un confinement réels | avis poussés aux familles, au personnel et aux boîtes | alerte à la rédaction | — |
| M4 | modèles (écran de gestion, retrait), envois différés annulables, envoi urgent, passer la main, clore | oui | oui | clore |
| M6 | lecture, non-lecteurs, relance unique, « c'est réglé » | oui | oui | Android et iOS |
| M9 | redirection pendant une absence, résumé au retour | oui | oui | redirection affichée sous la conversation |

Migration : `8600_msg_suivi_fil.sql` (relances, passages de main, redirections).
Essais ajoutés : `ent-db/src/tests_msg_suite_a.rs` (`suite_a_fil_confidentiel_reserve_aux_participants`,
`suite_a_relance_unique_et_cloture_apres_reponse`, `suite_a_redirection_refuse_une_famille_et_soi_meme`).
Aucun essai écrit pour le silence de crise ni pour les écrans.

## Changements de comportement à relire

- Un fil marqué C3, même hors boîte, n'est plus lisible que par ses participants.
- Un message système (ajout, passage de main, clôture) ne compte plus comme une réponse à la famille.
- Aucun avis de messagerie n'est poussé pendant une intrusion ou un confinement réels, urgents et astreinte compris.

## Non fait

- Interprète sans compte (MSG-334) : demande un accès public par jeton à un fil famille et un texte d'engagement de confidentialité.
- Redistribution automatique au départ d'un personnel (socle 6) : il faut le successeur choisi par la direction.
- Non-lecteurs regroupés pour un envoi en lot.
- Mode crise complet : boîte « cellule de crise » et bandeau automatique sur mobile. Le silence ne couvre pas le courriel
  de secours ni les avis déjà programmés.
- Redirection d'absence : le formulaire web propose les services seulement (le serveur accepte aussi un collègue) ;
  le socle 15 ne l'affiche pas encore.
- Mobile : ajout de participant, passage de main, réglages et modèles restent sur le web.
