# 7000 : les dossiers de stage retirent les repas

Remplace la vue `ent_repas_non_repas_v` (2810) pour qu'elle lise aussi `ent_stage` : un stage signé, en cours, terminé, évalué ou clos retire les repas des jours travaillés (exception du jour, sinon semaine type, sinon toute la période) ; rompu ou interrompu, seulement les jours d'avant l'arrêt. L'interne garde son dîner. Aucune table, aucune reprise de données, rejouable.
