# Socle 14, AS2, AS3 et AS5 : options de sortie, suivi des sorties, contrôle par carte

## Ce qui manquait (constat vérifié dans le code)
La route de choix des sorties n'était appelée par aucun client, seules la demande et la décision existaient, et le
contrôle au portail se faisait par le nom seulement.

## Livré
- **AS2** : la famille (ou l'élève majeur) choisit les sorties autorisées dans les limites des règles (web, Android,
  iOS) ; par classe, la vie scolaire voit qui n'a pas choisi, saisit les coupons, relance les familles et exporte la
  liste (CSV sans coordonnées) ; réglage du changement de site.
- **AS3** : annulation d'une demande ; départ et retour pointés ; restrictions datées (accueil : 48 h à confirmer) qui
  l'emportent au portail ; nécessité impérieuse par la direction avec l'appel noté ; avis neutres à la famille
  (décision, restriction, impérieuse).
- **AS5** : contrôle par le numéro de carte (web et mobile) ; départ sans autorisation signalé par tout personnel, vie
  scolaire et famille prévenues.
- Migration `2284`.

## Non fait (volontairement)
- Versions de règles approuvées et simulation, désaccord entre responsables (la saisie reste sur la fiche), textes
  d'option par langue, options dans la fiche de rentrée.
- Alerte automatique de non-retour, sortie anticipée calculée depuis l'emploi du temps.
- QR dynamique, contrôle hors ligne, enregistrement des appareils de portail, liste négative par portail.

## Vérifié
Recette HTTP `recette_sorties_as3`, tests Android du cœur, `cargo check` du web. iOS non compilé localement.
