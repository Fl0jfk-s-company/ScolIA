# Socle 48 — lot CG3b : achats récurrents, relances du valideur, regroupement

**Niveau : implémenté (serveur, API, tâche planifiée, client et écran web) et testé en local sur PostgreSQL 16 (tests `ent-db` et `ent-api`, tests unitaires de l'écran). Non validé par Florian, pas prêt pilote.**

## Livré
- **Migration 3102** : `ent_cg_demande_recurrente` (+ `_ligne` : le modèle), `ent_cg_demande_occurrence` (ajout seul, clé = récurrence + échéance), `ent_cg_demande_relance` (ajout seul), `ent_cg_achat_relance_parametre`. RLS posée, registre des données complété, gestes ajoutés au journal.
- **Achats récurrents** (`comptabilite_recurrences.rs`) : hebdomadaires (jour de la semaine) ou mensuels (jour 1 à 28, jamais de fin de mois ambiguë), date de début et de fin. À chaque échéance un **brouillon** de demande est préparé au nom du propriétaire (`achats.demander`) : il n'est **jamais soumis** automatiquement, donc les contrôles d'enveloppe, de devis et de doublon jouent à la soumission comme pour toute demande. Les lignes du modèle sont résolues de nouveau à chaque échéance (prix du catalogue du jour). Échéance en échec (fournisseur bloqué, article désactivé…) : tracée avec sa cause, **sans brouillon**, propriétaire prévenu. Échéance plus ancienne que `rattrapage_max_jours` (7) : ignorée et tracée. Suspension et terminaison motivées, reprise sans rattrapage de la période suspendue, récurrence terminée à la date de fin.
- **Idempotence** : une échéance a au plus une issue (clé primaire) ; la tâche horaire et le geste « Préparer maintenant » peuvent se croiser sans second brouillon.
- **Relances du valideur** : une demande soumise sans décision depuis `relance_apres_jours` (3) prévient ceux qui peuvent encore décider (`achats.valider` à l'étape du responsable, `budget.voter` à l'étape de la direction), puis tous les `relance_intervalle_jours` (2), au plus `relance_max` (4) fois. **Jamais le demandeur** (R-CG23), ni à l'étape direction celui qui vient de valider. Le demandeur relance aussi à la main (une fois par jour). Chaque relance est consignée. Réglable par `comptabilite.parametrer`.
- **Regroupement** : lecture seule (`achats.commander`) des demandes validées d'un même fournisseur, non commandées, à partir de deux demandes ; la création du bon reste `cg_creer_commande_a` (CG4a), qui accepte déjà plusieurs demandes.
- **Tâche planifiée** (`cg_achats_tache`, toutes les heures, contexte système `JobPlanifie`) : une transaction par récurrence et par relance, l'échec de l'une n'arrête pas les autres.
- API `/comptabilite/recurrences/*`, `/comptabilite/achats/relances/*`, `/comptabilite/achats/regroupables` ; client `ent-web-api` ; écran `/web/comptabilite/recurrences` ; entrée de navigation.
- Notifications du socle 8 : `achats.recurrence` (brouillon prêt ou échéance non préparée), `achats.relance`.

## Décisions
- Aucun nouveau droit : `achats.demander` (ses récurrences et ses relances), `achats.valider`, `budget.voter`, `achats.commander`, `comptabilite.parametrer`. Visibilité : une récurrence est celle de son propriétaire ; les valideurs la lisent ; un autre agent ne sait pas qu'elle existe.
- Les gestes du journal n'acceptent qu'un code court (`^[a-z0-9_.:-]{1,60}$`) : les motifs libres sont dans les tables, pas dans le journal.

## Hors lot
- **Carte mobile (lot CG-M1, à concevoir)** : les applis iOS et Android n'ont aujourd'hui aucun écran de comptabilité ni d'achats ; une carte « mes achats récurrents, mes demandes en attente, relancer » (et les notes de frais du lot CG6b) se conçoit d'abord, puis se code et se vérifie sur les deux plateformes dans un lot dédié.
- **Écran des réglages de relance** : livré (section « Réglages des relances » de l’écran, droit `comptabilite.parametrer`).
- Les destinataires de relance sont ceux du droit par rôle de base ou attribution de rôle ; **les délégations datées ne sont pas consultées** (limite connue, comme pour les inscriptions).
- Commande automatique depuis une récurrence : volontairement absente (un humain relit et soumet).

## Contre-revue indépendante
Corrigé après revue : une erreur technique ne grave plus une échéance en échec (la transaction est annulée, reprise à l'heure suivante ; seul un refus métier est une issue définitive) ; la modification d'une récurrence n'exige plus une date de début récente ; les relances ne comptent que depuis la soumission en cours ; la relance revérifie délai, plafond et état sous le verrou de la demande (deux instances ou un geste manuel ne la doublent pas) et sa clé de dédoublonnage est déterministe ; une relance sans destinataire n'est pas consignée ; la reprise respecte la date de début ; le plafond de 50 récurrences est protégé par un verrou.

Restent **connus** : une échéance en échec métier se refait à la main (brouillon manuel) car l'issue est en ajout seul ; les relances et brouillons automatiques sont journalisés au nom du demandeur (le détail `auto` les distingue, le journal exige un acteur) ; une récurrence dont le propriétaire a perdu son droit continue de préparer des brouillons jusqu'à terminaison ; les destinataires de relance ne couvrent que les droits sur l'établissement entier.
