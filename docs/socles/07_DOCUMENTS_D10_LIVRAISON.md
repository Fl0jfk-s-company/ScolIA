# Socle 7, lot D10 « registre du courrier » — livraison (2026-12-06)

Conception : `07_DOCUMENTS.md` §8.11, §14.10 (DCT-115 à DCT-120), cas D62 et D70. Migration **3708**. Aucune route ni écran (lot D12, comme D4 à D6) : service `ent-db/src/documents_courrier.rs`.

## Livré
- Numérotation « A-2026-0001 » / « D-2026-0001 » par établissement, sens et année, sans trou sous concurrence.
- Arrivée (DCT-115), départ (DCT-117), recommandé avec numéro (DCT-118) et avis de réception joint une fois, scan joint après coup.
- Affectation à une personne du personnel et/ou un service tant que le courrier est « à traiter » ; suite à traiter → traité → classé (jamais de retour) par la personne affectée ou le secrétariat ; « mon courrier » ; rappel au-delà de 8 jours (DCT-116, DCT-120) ; recherche bornée à 200 lignes (DCT-119).
- Droit `documents.courrier.gerer` : secrétariat, vie scolaire, accueil, direction.
- D62 : un courrier C3 n'est affecté qu'à qui lit les documents restreints (direction) et reste invisible aux autres ; un courrier n'est jamais moins sensible que le document qu'il rattache ; document C4 refusé.
- Base : courrier non supprimable ni réécrivable, compteur monotone, suivi en ajout seul, RLS forcée.
- Événements `documents.courrier_enregistre`, `_affecte`, `_suite` : sens, sensibilité, codes, jamais de nom ni d'objet.

## Reste (suites de D10)
- Capture d'un e-mail entrant (DCT-151, attend Q-D42), réquisitions d'autorités (DCT-165, DCT-166), routes et écran E14 (D12).
- Rappel automatique envoyé (aujourd'hui : liste à demander) ; journal de lecture des courriers C2/C3.

## Vérifications
`cargo check -p ent-db --features labo --tests` passe en local ; la compilation complète des tests dépasse la mémoire du poste de travail, l'exécution des tests `tests_documents_d10` se fait en CI.
