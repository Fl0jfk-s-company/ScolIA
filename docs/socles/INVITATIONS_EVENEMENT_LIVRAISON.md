# Invitations à un événement : livraison (2026-12-24)

Reprise de l'usage de `main` (remise de diplômes, soirées) avec réponse sans compte.

## Fait (implémenté et testé sauf mention)
- Page publique `/web/evenement/{nom}` : identification par prénom et nom (la date de naissance départage les
  homonymes ; plus strict que `main`, pour qu'elle ne se devine pas), oui/non,
  nombre de personnes, limite de places, courriel de confirmation avec fichier d'agenda, adresses d'équipe prévenues.
- Équipe `/web/invitations-evenements` (`agenda.evenements.publier` ou `inscriptions.gerer`) : réglages par événement,
  publier / clore / retirer, liste par classes ou saisie, réponses reçues autrement, export CSV, effacement confirmé.
- Purge à l'issue de la durée de conservation (6 mois par défaut, réglable), avec la purge des portes ouvertes.
- Mobile (Android, iPhone) : suivi des réponses, publier / clore. **Android et SwiftUI non compilés en local.**

## Choix
- Élève protégé : la page publique le traite comme un inconnu (sa réponse se saisit par l'équipe habilitée) ; les
  comptes tiers voient seulement « N élève(s) non affiché(s) ».
- Aucun lien secret : une réponse déjà donnée ne se modifie qu'avec la même adresse ; sinon l'établissement efface.
- Le courriel de confirmation ne reprend aucun nom (l'adresse saisie n'est pas vérifiée).

## Limites connues
- Sans liste obligatoire, les places se prennent sans confirmation de l'adresse ; chaque réponse écrit aux adresses
  d'équipe (pas de récapitulatif).

## Écarts avec `main`, volontaires
- Pas de rattachement aux cérémonies d'examens (aucun lien public, R-EX30), pas de question libre sur la situation de
  l'ancien élève, pas de relance des non-répondants (la liste ne porte pas d'adresse), pas de logo propre à l'événement.

## Dépendance
Repose sur la base de `claude/rdv-inscription-portes-ouvertes` (file d'envoi, limites de débit) : à verser après elle.
Migration 6821.
