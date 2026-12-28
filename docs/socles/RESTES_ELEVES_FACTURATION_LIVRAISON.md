# Restes élèves, facturation et inclusion (2026-12-28)

Statut : implémenté et testé en local ; non validé par Florian, non prêt pilote, non prêt production.

## Fait dans ce lot
- **Fichiers Apple School Manager** (socle 9) : les six fichiers CSV (lieux, élèves, personnels, cours, classes, inscriptions). Aucun compte Apple n'est nécessaire pour les produire ; leur envoi reste à faire par l'établissement.
- **Périodes comptables** (socle 24, F9) : contrôles (numérotation, totaux, empreinte des exports), clôture d'un mois terminé dans l'ordre (la première ferme aussi les mois d'avant), réouverture du dernier mois clos par la direction avec motif, produits constatés d'avance. Une écriture datée dans un mois clos est datée du jour.
- **Adresses et communes** (socle 9, X4 bis) : propositions dans les formulaires du personnel, tirées du référentiel chargé chez nous. Sans référentiel chargé, la saisie est inchangée.
- **Pièces de bourse** (socle 26, B1b) : qui gère les bourses (comptabilité comprise) dépose le scan, le rouvre et peut le retirer, sans accès aux autres documents de l'élève.

## Déjà en place (vérifié, rien refait)
Listes aux mairies (3, I9) : livrées par le lot des obligations légales (migrations 7930 et 7931), pas par ce lot.
Règle élève protégé des listes (35, IN5 et IN7, paquet 17), envoi des relances d'accords (18, FO8), export SDS (9, X17), scan du mandat papier (25, P2).

## Limites
- Pas de contrôle d'intégrité comptable de nuit (FAC-200) : les contrôles sont calculés à l'ouverture de l'écran et à la clôture.
- Pas de propositions d'adresse dans les formulaires publics sans session (préinscription).
- La famille ne dépose pas elle-même ses pièces de bourse (route réservée au personnel).
