# Socle 49 (paie) — livraison du lot RH3a : compteurs et régime de temps

Migration 2986 (+3 tables RLS : `ent_rh_compteur_type`, `ent_rh_compteur_mvt`, `ent_rh_regime_temps`). Code : `paie_rh3.rs` ; tests : `tests_paie_rh3` (4).

- **Types de compteurs** : `cp`, `repos`, `heures_annualisees`, `cet`, un par établissement ; unité cohérente (jours ou heures) ; `rh.temps.gerer` pour déclarer, `rh.dossier.lire` ou `rh.temps.gerer` pour lire.
- **Mouvements** (R-RH31) : quantités en **millièmes entiers**, jamais de flottant ; acquisition, prise, correction (signée, motif obligatoire), reprise ; `recalage_paie` refusé (réservé au retour de paie, RH5). Le serveur donne le signe d'une acquisition ou d'une prise. Table en ajout seul (déclencheurs UPDATE, DELETE, TRUNCATE).
- **Solde** = somme des mouvements ; jamais négatif pour un compteur de congés, de repos ou de CET (conflit) ; le compteur d'heures annualisées peut l'être (heures dues). Les gestes d'un même salarié sont sérialisés (verrou de sa ligne).
- **« Mes soldes »** : le salarié lit les siens sans identifiant (§22.2).
- **Régime de temps** d'un contrat signé : annualisé (avec heures annuelles, 1 à 3 000 h) ou non ; périodes sans chevauchement, la précédente est close la veille ; doit commencer pendant le contrat.
- **Journal RH** : `compteur_declare`, `compteur_mouvement`, `regime_defini`, avec le code du compteur seul, jamais la quantité ni le motif. Garde de rejeu 2986 ajoutée dans `migrate.rs` (règle de RH2B).

Hors lot (RH3b) : acquisition automatique par règle paramétrée, congés posés et validés via le socle 15, heures complémentaires et supplémentaires, régularisation de fin de période. Questions juridiques (Q-RH5) : règles d'acquisition des CP, report, CET.
