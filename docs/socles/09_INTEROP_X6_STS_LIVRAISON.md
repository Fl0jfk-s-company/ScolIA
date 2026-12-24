# Socle 9 — lot X6 (agents) : import des individus de STS-web

- **Date :** 2026-12-19, repris le 2026-12-23. **Conception :** `09_INTEROP.md` FX-03, §25 (lot X6). Bâti sur le cadre du lot X5 (`09_INTEROP_X5_SIECLE_LIVRAISON.md`).
- **Statut :** codé, testé en unitaire (4 tests du lecteur, 4 de l'écran) ; test HTTP dans `tests_inscriptions.rs`, exécuté sur une base locale. Connecteur **`Experimental`** : lecteur écrit sans fichier réel (D-14).

## Ce que fait le lot
`POST /imports/sts-agents/apercu` puis `POST /imports/sts-agents/appliquer` (droit `personnels.gerer` : direction et administrateur, pas le secrétariat par défaut), et l'écran `/web/imports/sts-agents` (entrée de menu « Importer les agents (STS-web) »).
1. **Garde-fous du fichier** (comme X5) : UAI étrangère ou illisible refusée, année différente refusée sauf choix explicite (cet import ne crée que des fiches d'agents, rien n'est rattaché à une année). Comme X5 : profondeur, attributs et espaces de noms bornés avant l'analyse, lecture hors des fils du serveur.
2. **Lecture** (`ent-echanges::sts`) : individus (`INDIVIDU` : ID STS, type, civilité, nom d'usage puis patronymique, prénom), doublons d'ID ignorés, individus sans nom ignorés, homonymes **dans le fichier** repérés. **Jamais lus** : NUMEN, date de naissance, grade (testé).
3. **Aperçu sans écriture** : pour chaque individu, les personnes de l'établissement de même identité (e-mail masqué, `est_agent`) ; statut `nouveau` ou `a_trancher`.
4. **Application sans état** : le fichier est relu et chaque individu **réévalué** au moment d'écrire ; seuls ceux sans correspondance et sans homonyme sont créés, par `creer_agent_for_actor` (commande du socle 6, qui réutilise ou crée la personne du socle 4). Aucun individu à trancher n'est créé ni fusionné. Relancer l'import ne crée aucun doublon (les agents créés deviennent des correspondances).

## Limites et hypothèses
- Balises `INDIVIDU` / `ID` / `TYPE` / `NOM_USAGE` / `NOM_PATRONYMIQUE` / `PRENOM` / `CIVILITE` [H] ; civilité 1 → M., 2 et 3 → Mme [H], le reste non repris et signalé.
- **Services, divisions, groupes, fonctions, matières non lus** (suite du lot X6 : cibles socles 5 et 6). Pas d'e-mail dans STS : les agents sont créés sans compte ; l'invitation passe par l'écran des personnels.
- UAI (`UAJ` ou `UAI`) et année lus en texte ou en attribut (`CODE`, `ANNEE`) par le même lecteur que la structure [H] ; introuvables, ils sont signalés à l'aperçu.
- Correspondance par nom (d'usage et de naissance) et prénom seulement : tout individu ayant une correspondance reste « à trancher » (prudence plutôt que doublon).
- La source de l'agent est enregistrée « saisie » (la commande du socle 6 ne connaît pas encore `import_sts`).
- Pas de lot persistant : aucune migration, pas d'historique d'import (reprise avec le moteur X1b).
- Non vérifié : parcours navigateur (axe, 375 px).
