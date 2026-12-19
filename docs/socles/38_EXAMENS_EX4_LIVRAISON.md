# Socle 38, lot EX4 (version allégée) : surveillances — livraison

Conception : `38_EXAMENS.md` §20.3 ; R-EX15, CEX-11 à CEX-13.

## Ce qui est fait
**Migration 2763** : `ent_exa_surveillance`, `ent_exa_indisponibilite` (RLS, gardes SQL).
- **Surveillances** (EXA-153, 154, 157) : une personne du personnel (jamais un parent ou un élève) dans une salle d'épreuve, rôle surveillant, secrétaire, lecteur ou appariteur ; une personne ne surveille **jamais deux salles dont les créneaux se recouvrent** (garde SQL) ; retrait et remplacement le jour J.
- **Indisponibilités** (EXA-156) : créneau **sans motif**, déclaré par la personne elle-même ou par un gestionnaire.
- **Proposition équitable** (EXA-151, R-EX15) : parmi une liste de personnes, la moins chargée de la session d'abord, hors indisponibles et hors personnes déjà prises ; lecture seule puis application rejouable ; les salles sous-dotées sont listées.
- **Mes surveillances** (EXA-155) : chacun voit les siennes (épreuve, salle, créneau, rôle), jamais la liste des candidats.
- **Contrôle du plan** : nouveau problème `salle_sans_surveillant`.
- Événement `examens.surveillance_maj`.

**Droits** : `examens.session_gerer` (sauf « mes surveillances » et sa propre indisponibilité). **Routes** : 7.

## Choix par défaut (D-069)
1. Les emplois du temps (socle 10), quotités et absences (6, 15) ne sont pas encore lus : la proposition ne connaît que les surveillances et indisponibilités déclarées. Le calcul de disponibilité par EDT arrive avec ces socles.
2. Les séances de cours des surveillants ne sont pas encore neutralisées ni remplacées (socles 10 et 15).
3. Pas d'échange entre collègues ni de bilan d'heures (EXA-152, 158) : lots suivants.
