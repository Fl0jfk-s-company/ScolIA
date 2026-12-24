# Socle 41, lot I6 : encadrement de nuit (livraison)

**Conception :** `41_INTERNAT.md` §13, §19.10 ; INT-210 à 214, 252 ; R-IT43. **Migration :** 2836 (plage 2820–2839 ; le numéro 2830 du tableau était pris par I4). **Statut :** implémenté et testé en local (labo PostgreSQL 16).

## Ce qui est fait
- **Besoins d'encadrement** (INT-210) : effectif minimal par bâtiment et jour de semaine, daté ; un nouveau besoin ferme le précédent la veille. Déclaration réservée au responsable (`internat.gerer`), lecture `internat.lire`.
- **Astreinte** (INT-252, R-IT43) : chaîne datée de **deux ou trois personnes distinctes** du personnel (jamais une famille), 31 jours au plus ; une nouvelle chaîne remplace l'ancienne sur la période (retirée, jamais supprimée) ; la chaîne de la nuit est lisible du surveillant. Une nuit **sans chaîne d'au moins deux niveaux** est signalée comme incomplète.
- **Planning de nuit** (INT-212) : qui, quel bâtiment, quelle nuit, quelle fonction (AED, maître d'internat, CPE logé, veilleur) ; pas de doublon ; retrait tant que le service n'a pas commencé ; table sans suppression.
- **Trous** (INT-211) : par nuit, les bâtiments dont l'effectif planifié est inférieur au besoin.
- **Prise de service, fin, transmission** (INT-213) : la personne planifiée seule, dans l'ordre (prise, fin, transmission), horodatées ; chaque étape est définitive et sans effet si répétée.

**Routes :** 8 sous `/internat/encadrement/` (besoins, astreinte, planning, état de la nuit, prise, fin, transmission).

## Choix par défaut (D-069)
1. **Le socle 6 n'expose ni postes `internat_nuit` ni astreinte** : le planning et la chaîne d'astreinte sont tenus ici ; ils seront lus du 6 quand il les publiera (la lecture changera de source, pas de forme).
2. **Alertes** `internat.sans_surveillant` (INT-214), `internat.astreinte_manquante`, `internat.poste_non_pourvu` : non émises dans ce lot (avis du socle 8) ; l'état de la nuit les calcule.
3. **Numéros professionnels** de l'astreinte (socle 6), **honorabilité** facultative (INT-219, S-4111), **faits proposés à la transmission** : à brancher avec leurs socles.
4. **Bascule de l'alerte au niveau suivant après 10 minutes** (R-IT43) : la chaîne est déclarée, la bascule des alertes viendra avec les avis.
