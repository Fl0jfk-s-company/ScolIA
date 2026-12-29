# Socle 36, lot SO12 — reprise des signalements de l'application actuelle : livraison

**Date :** 2026-12-28. **Migration :** 2731. Les données d'essai sont inventées ; aucun export réel n'a été vu.

## Livré
* `/web/suivi/reprise` (SOC-329) : le psychologue choisit les fichiers `be-….json`. Ils sont lus **sur le poste** et ne sont pas
  envoyés. Pour chaque signalement : transmettre en préoccupation (SO3, texte **rédigé par le psychologue**, élève choisi à la
  main, pour lui-même ou la cellule protection) ou classer sans suite (motif codé). Le résumé produit par l'IA est affiché comme
  tel et n'est jamais recopié.
* Destruction (SOC-330) : procès-verbal (nombre, date, décideur), sans contenu. La destruction elle-même se fait hors de ScolIA.
* Droits : `suivi.psy.saisir` **et** membre actuel du cercle « psy ». Ouverture, décision, bilan et procès-verbal tracés dans
  `ent_sui_acces`, dans la même transaction. Identifiant d'origine conservé haché.
* Routes `/reprise/suivi-social/…` (sans cache) : fermées en écriture tant que les données réelles ne sont pas ouvertes.

## À faire avec Florian
* Fournir l'export des signalements **au seul psychologue** (jamais dans le dépôt, ni par courriel). La structure lue est celle
  qu'écrit l'application actuelle (`id`, `createdAt`, `prenom`, `classe`, `complement`, `summary`, `categories`, `severity`,
  `status`, `referentNote`) ; à confirmer sur les fichiers réels.
* Risque de production de l'ancien module (Q-SOC1) : toujours ouvert, hors de ce lot.

## Limites
* Pas de mobile. L'événement `suivi.reprise_close` de la conception n'est pas émis : le procès-verbal fait foi.
