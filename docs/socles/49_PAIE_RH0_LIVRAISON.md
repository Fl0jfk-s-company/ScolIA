# Socle 49 — lot RH0 « garde-fous » : livraison

**Statut** : implémenté ; garde statique et tests d'actions joués en local (verts) ; scénarios `tests_paie_rh0` joués par la CI (labo). **Aucune migration** (la plage 2980–2999 reste réservée, §27.2).

Ce lot apporte aussi à `ENT` la conception du socle (`49_PAIE.md`, `PERSONAS_49.md`), jusque-là sur la seule branche `claude/project-thread-ojvbza`. Faisant foi : §34 à §37 de `49_PAIE.md` (révisions D-047, D-048, D-055).

## Ce qui est livré
* **Droits RH et paie (§22.1, D-017)** : 27 actions au catalogue (`rh.parametrer`, `rh.recruter`, `rh.dossier.lire/gerer`, `rh.contrat.preparer/signer`, `rh.disciplinaire`, `rh.temps.gerer/valider`, `rh.echeances.lire`, `rh.sst.gerer`, `rh.entretiens.gerer`, `rh.formation.gerer`, `rh.registre.lire`, `rh.rapports`, `rh.etats.exporter`, `paie.remunerations.gerer`, `paie.lire_remunerations`, `paie.variables.gerer/decider`, `paie.arreter`, `paie.exporter`, `paie.retour.importer`, `paie.bulletins.lire`, `paie.iban.valider`, `paie.payer`, `paie.lire_agrege`). Portée établissement seulement. **Aucun profil historique, administrateur compris, ne les détient par défaut** : un rôle paramétré (D-017) les ouvre, accordé par l'administrateur (exempté d'anti-escalade) ; hors administrateur, on ne les donne qu'en les détenant. Seules inclusions : gérer un dossier inclut le lire ; gérer la rémunération de référence inclut la comparer. Arrêté, décision de prime, IBAN, bulletin, signature, sanction : jamais par un droit voisin.
* **RHP-255 garde de schéma** (`garde_paie_rh0.rs`, statique, sans base) : aucune colonne de rémunération, de NIR ou d'IBAN de salarié hors `ent_rh_*` / `ent_paie_*` / `ent_dsn_*`. Les tables du socle 6 et des absences (socle 15) n'ont **aucune** exception. Seuls IBAN hors brique : ceux des familles et de l'émetteur de factures, listés et motivés ; une exception inutilisée fait échouer le test. Même règle rejouée sur la base migrée (`tests_paie_rh0`, `information_schema`).
* **RHP-256 / HD-04** : la nature d'absence est codée (`ent_absp_absence.nature_id`, lot A0 du socle 15), sans colonne de motif ; aucune migration depuis A0 ne réécrit `ent_absence_rh.motif` autrement que par « Absence » ; en base, la projection d'une absence codée ne porte jamais d'autre motif.
* La garde des migrations 2980–2999 (ni JSON ni tableau, D-036) s'applique d'elle-même dès l'arrivée de RH1.

## Signalement à Florian (HD-01 à HD-03, Next.js intouchable : rien n'est modifié)
1. **HD-01 (critique)** : `app/lib/absences-paie-sync.ts:60` recopie le libellé d'absence (qui peut contenir un motif médical) dans `paie_element.libelle` ; purge côté Next.js à décider par Florian (Q-RH4).
2. **HD-02** : `ensurePersonnelDemo` (`paie-etablissement-db.ts:228-247`) crée un agent fictif « Alice DEMO » dans la table `personnel` réelle ; la reprise ignorera les identifiants `paie-demo-*`.
3. **HD-03** : l'accès à la paie et à la compta est contrôlé au module (`requireModule`), pas à l'action ; remplacé ici par les droits fins ci-dessus.

## Suite
RH1 (employeur, salariés, dossier, IBAN chiffré, migrations 2981, 2982, 2994) ; questions encore ouvertes pour le moteur : Q-RH5 (juriste) avant RH12, Q-RH50 (chef du premier degré).
