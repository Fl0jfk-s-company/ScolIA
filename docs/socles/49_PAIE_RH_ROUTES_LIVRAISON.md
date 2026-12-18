# Socle 49 — routes HTTP `/rh/*` (RH1a, RH1b, RH2a, RH2b, RH3a, RH11)

**Livré :** `ent-api/src/paie_rh.rs` (38 routes) qui expose les dépôts `PgEnt::rh_*_a` déjà versés. Aucune règle dans la route : droits, NIR/IBAN, double validation de l'IBAN, immuabilité des contrats et cloisonnement restent dans `ent-db`.

| Famille | Routes |
|---|---|
| Employeurs, salariés | `GET/POST /rh/employeurs`, `GET/POST /rh/salaries`, `GET /rh/salaries/{id}` |
| NIR, IBAN | `POST /rh/salaries/{id}/nir/lecture`, `POST …/iban`, `POST …/iban/lecture`, `GET /rh/iban-demandes`, `POST /rh/iban-demandes/{id}/decision` |
| Dossier | `GET/PUT /rh/pieces-attendues`, `POST/DELETE /rh/salaries/{id}/pieces[/{piece}]`, `GET /rh/salaries/{id}/dossier`, `GET /rh/mon-dossier` |
| Contrats | `GET/POST /rh/salaries/{id}/contrats`, `GET /rh/mes-contrats`, `POST /rh/contrats/{id}/{signature,annulation,avenants,essai-renouvele,fin}`, `POST /rh/avenants/{id}/signature`, `GET/POST /rh/contrats/{id}/remunerations`, `GET /rh/echeances`, `POST /rh/contrats/actualiser` |
| Temps | `GET/POST /rh/compteurs/types`, `GET /rh/compteurs/moi`, `GET /rh/salaries/{id}/compteurs`, `POST …/compteurs/{code}/mouvements`, `GET/PUT /rh/contrats/{id}/regime-temps` |
| Référentiels | `GET /rh/parametres[/{code}]`, `POST /rh/parametres-employeur`, `POST …/{id}/validation`, `DELETE …/{id}`, `GET /rh/employeurs/{id}/{parametres,versions-referentiels}` |

**Choix :** le NIR et l'IBAN en clair ne sortent que par `POST …/lecture` (journalisé en base), avec `Cache-Control: no-store`. La date de référence est le jour UTC, ou `?date=` pour les lectures datées.

**Tests :** `tests_paie_rh.rs` : chaque route répond 401 sans session et 403 à un professeur et à la comptabilité (aucun droit RH par défaut) ; les trois routes « moi » ne renvoient jamais 401/403 à un compte authentifié. Les règles métier sont testées dans `ent-db` (`tests_paie_rh*.rs`).

**Hors lot :** routes de RH12b (PR 427), RH12c et suivants ; écrans web (RH-W1 à RH-W5).
