# Socle 49 (paie) — livraison du lot RH7 : santé et sécurité au travail, sans donnée médicale

Migration **2993** (7 tables, RLS posée dans la migration, +7 au registre des données), dépôt `ent-db/src/paie_rh7.rs`, types `ent-types/src/paie_rh7.rs`, routes `ent-api/src/paie_rh7.rs`, 7 tests `tests_paie_rh7.rs` (+ 3 tests purs). Droit unique `rh.sst.gerer` (existant, aucun par défaut) ; aucune action nouvelle, journal RH inchangé.

**Visites** (RHP-200, 201) : une visite est « à demander », « demandée » puis « réalisée » ; l'**avis** est un code (`apte`, `apte_amenagements`, `inapte`), saisi une seule fois, jamais un motif ni un diagnostic, jamais dans le futur. La liste « à demander » (matricule, motif, date prévue) est ce qu'on transmet au service de santé au travail.

**Aménagements** (RHP-202) : description **fonctionnelle** seulement (3 à 300 caractères) ; un garde-fou refuse les mots d'une cause ou d'un diagnostic médical (garde-fou de bonne foi, la règle reste humaine). Rattaché à une visite, il exige que celle-ci ait conclu à « apte avec aménagements ». Un responsable (`rh.dossier.lire`) ou le salarié (« mes aménagements », sans identifiant) lit la description et les dates, **jamais la visite ni l'avis**.

**Accidents du travail** (RHP-203, 205, 207) : le fait (date, lieu codé), la déclaration à la caisse (échéance : deux jours ouvrés, [NV]) et, avec arrêt, le signalement DSN à J+5 (`ent-dsn`). Un accident bénin va au registre sans signalement. Aucune description de la blessure (aucune colonne pour cela).

**DUERP** (RHP-206) : versions numérotées en ajout seul, document au socle 7, conservation **40 ans** (RR-13, garde SQL : pas de suppression, pas de réécriture, seule la consultation du CSE s'ajoute une fois) ; plan d'actions de prévention par version (à faire, en cours, faite, abandonnée ; une action close ne se rouvre pas).

**Équipements de protection** (RHP-209) remis et restitués ; **affichages obligatoires** (RHP-210) : neuf contrôles en ajout seul, le dernier fait foi, une note est obligatoire si le contrôle n'est pas conforme.

**Règle transverse** : jamais sur son propre dossier (visite, avis, aménagement, accident, équipement), comme RH6b. Un test de schéma vérifie qu'aucune colonne du lot n'a de connotation médicale (R-RH6).

**Routes** : `/rh/sst/visites` (GET, POST), `…/{id}/demandee`, `…/{id}/avis`, `/rh/sst/amenagements` (GET ?salarie_id, POST), `/rh/moi/amenagements`, `/rh/sst/accidents` (GET ?a_traiter, POST), `…/{id}/declaree`, `…/{id}/signalement-dsn`, `/rh/sst/duerp` (GET, POST), `…/{id}/cse`, `…/{id}/actions` (GET, POST), `/rh/sst/actions/{id}/etat`, `/rh/sst/epi` (GET ?salarie_id, POST), `…/{id}/restitution`, `/rh/sst/affichages` (GET, POST).

## Hors lot (honnête)
- Tâches et notifications (socle 8) : « signalement AT avant J+5 » et rappels d'actions de prévention ne sont pas des tâches ; ils se lisent via `GET /rh/sst/accidents?a_traiter=true`. Branchement à l'échéancier RH6b possible ensuite (nature `signalement_dsn`).
- Formations obligatoires et recyclages (RHP-208) : lot RH8. Lien avec les registres de sécurité du socle 44 : non branché.
- Vue du responsable limitée à **son** équipe (R-RH23) : le périmètre d'équipe vient du socle 6 ; ici la lecture d'un aménagement est par droit (`rh.dossier.lire`).
- Écrans web et mobile : RH-W6 (secrétariat RH et responsables).
- [NV] Délais de déclaration d'accident et durée de la visite de reprise : à valider par le juriste (Q-RH5).
