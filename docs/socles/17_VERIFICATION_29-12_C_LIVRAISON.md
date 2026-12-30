# Socle 17 : AN4 (campagnes à attentes) et attentes d'AN10, note de livraison (lot C, 29/12)

Statut : implémenté, **non compilé ni testé** (compilation faite par la session principale). Migration 8620.

## Fait
- Attentes d'une campagne (prise de connaissance, formulaire du 18, pièce du 7, rencontre du 19, paiement du 25) : déclaration en brouillon (6 au plus), suivi par élève et par classe, prolongation et clôture tracées, export « à jour / pas à jour » sans contenu (formules neutralisées, journalisé), coupons papier imprimables, saisie « coupon rendu » (prise de connaissance).
- Demandes de pièces créées pour chaque élève après publication (annulées si la campagne est retirée).
- Relances automatiques J-7, J-3, J-1 aux seuls non-répondants joignables et sollicitables ; une par jour et par attente.
- Rappel J-2 des invitations à un événement.
- « À faire » : natures `pub.attente` et `evt.repondre`.
- `publier_depuis` : `POST /publications/depuis` (voyages, réunions, assiduité, post-bac, restauration), brouillon seulement.
- Écrans web (auteur, famille) ; applis Android et iOS : attentes affichées dans le détail d'une campagne.

## Choix à connaître
- Paiement : le socle 25 n'a pas de « demande de participation » par élève ; l'attente suit le libellé exact d'une ligne de facture (soldée = fait, encaissement partiel = partiel). Aucun montant ne sort. Non facturé = ni relance ni tâche.
- Unité : l'élève. Les formulaires « foyer » ou « personne » ne sont pas proposés.

## Non fait
- Autorisation « en désaccord » entre deux responsables (CP-60) : l'état lu est répondu / non répondu.
- Saisie papier des formulaires : écran du socle 18 ; des pièces : guichet du socle 7.
- Aucun socle n'appelle encore `publier_depuis` (port et route seulement).
- Import de liste d'éligibles, cérémonies (ANN-161, 162) : hors de ce lot.
- Audiences de personnels : pas d'attentes (les notes de service gardent leur prise de connaissance).
- Mobile : lecture des attentes et renvoi au module qui répond ; pas de liste globale hors des informations.
