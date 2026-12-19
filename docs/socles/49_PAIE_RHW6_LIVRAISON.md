# Socle 49 — RH-W6 : régimes d'engagement et états payeurs (écran web)

**Livré :** `/web/rh/regimes-etats` (entrée « Régimes et états payeurs », droits `rh.regime.confirmer`, `rh.etats.exporter` ou `rh.etat.arreter`). Trois sections : engagements à revoir (confirmation du régime proposé, RH23), effectifs par régime (masqués sous le seuil de diffusion, R-RH25), états du mois (navigation par mois, contrôle RHP-345, arrêt et signature, note de remise, RH24). Client `ent-web-api/src/paie_rh_regimes.rs` sur les routes de la PR 627, sans route neuve.

**Choix :** aucun montant ni donnée médicale ; un effectif sous le seuil reste masqué même si une valeur arrivait ; le serveur reste l'autorité des droits ; la route est dans le groupe de routes sans mise en page (limite de 256 enfants directs).

**Tests :** `rh_regimes_etats::modele` (mois, effectifs masqués, libellés, tons).

**Hors lot :** saisie de lignes d'un état, rectificatif, contestations et déclaration d'un payeur (routes présentes, écrans à venir) ; compteurs d'équipe ; recette navigateur.
