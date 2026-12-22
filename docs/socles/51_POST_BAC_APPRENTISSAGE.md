
## Réglages proposés (22 décembre 2026)

**VO45, durée du contrat d'apprentissage (proposé).**
- Règle : 6 mois à **36 mois** ; **48 mois** au plus avec la case « durée dérogatoire légale » (source : service-public.gouv.fr F2918, travailleur handicapé ou sportif de haut niveau). La raison n'est **ni demandée ni enregistrée** (donnée de santé possible).
- Ce n'est pas un réglage d'établissement : c'est la loi. La case est portée par le contrat (`ent_apprentissage_contrat.duree_derogatoire`, défaut non), posée à l'enregistrement (API) ou par avenant (écran « Contrats d'apprentissage »), jamais retirée par un avenant. Les contrats existants ne changent pas. Migration 6461.
- Limite : l'import d'un fichier CFA n'a pas cette case ; un contrat de plus de 36 mois importé est refusé et s'enregistre à la main.
