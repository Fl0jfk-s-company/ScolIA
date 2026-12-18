# Socle 17, lot AN1a : publications, socle de données et service (livraison)

**Date :** 2026-12-05. **Conception :** `docs/socles/17_ANNONCES.md` (§27 modèle, §29 lots). **Statut :** implémenté et testé en local (labo PostgreSQL 16) ; non validé par un utilisateur, pas prêt pilote. **Migration :** 2342 (voir `MIGRATIONS.md`). **Empilé sur AN0** (PR des lots AN0 et AN0 suite).

## Ce que le lot apporte

Une brique `publications` à côté de l'ancien module `/annonces` (qui reste en service jusqu'à la reprise, AN1c). Aucun écran dans ce lot (Leptos : AN1b).

- **Modèle** : rubriques de l'établissement (liste courte, 20 au plus), trames fournies par ScolIA (référence globale), publications avec état, versions en ajout seul (ce qui a été dit, tel que dit), critères d'audience en lignes typées (établissement, niveau, classe, groupe ; inclure ou exclure), destinataires résolus à la publication, lectures (un jour, jamais une heure), journal des actes en ajout seul.
- **Domaine** (`domain-eleve::publication`, sans base) : natures, états et transitions permises, public visé, validation des critères, assainissement du texte (aucun balisage HTML), empreinte de version et de diffusion.
- **Service** (`ent-db::publications`) : créer un brouillon, le modifier (nouvelle version), aperçu chiffré, publication confirmée, retrait avec motif, fil du destinataire, marquage lu, rubriques.
- **API** (`/publications`) : `GET/POST /publications`, `GET/PUT /publications/{id}`, `POST …/apercu`, `…/publier`, `…/retirer`, `…/lue`, `GET /publications/fil`, `GET/POST /publications/rubriques`.

## Règles tenues

- **Droit et portée** : `annonces.publier` avec sa portée (PD-05). Un auteur limité ne vise que des classes ou groupes ; tout public hors périmètre est **refusé**, jamais réduit en silence. Seul un auteur « établissement » crée des rubriques.
- **Deux temps** (D8) : l'aperçu résout l'audience et rend une empreinte ; la publication **recalcule** et refuse tout écart (texte, critères ou destinataires changés). Zéro destinataire : refusé dès l'aperçu.
- **Brouillons privés** (PD-04) : visibles de leur seul auteur ; seul l'auteur publie son brouillon.
- **Destinataires** : responsables ayant l'autorité parentale via les liens *sollicitables* (interdiction de communication et « ne pas solliciter » respectées) ; comptes d'élèves quand le public les vise ; un élève majeur reçoit en son nom (PD-07). Les élèves sans destinataire sont comptés dans l'aperçu.
- **Fil du destinataire** : ne rend que ce qui lui a été adressé et reste publié ; pour un responsable, le lien doit rester *communicant* au moment de la lecture (PD-03). L'important d'abord.
- **Notification** : e-mail et push **neutres** (aucun texte, D27), un seul avis par compte, mis en file dans la transaction de la publication.
- **Retrait** : motif obligatoire ; envois en attente annulés, avis non lus retirés ; ce qui est déjà parti reste parti. Un auteur limité ne retire que les siennes.
- **Ajout seul** : versions et journal ne se réécrivent ni ne s'effacent (déclencheur) ; une publication retirée ne change plus d'état.
- Les FK vers les comptes sont `RESTRICT` (PD-11).

## Hors lot (lots suivants)

Écrans Leptos (AN1b) ; reprise des tables 086 et 191 avec double écriture (AN1c) ; critères avancés (régime, transport, niveau de vie scolaire ; D-022) ; validation à quatre yeux, programmation, prise de connaissance obligatoire, corrections de fond (AN2) ; public « personnels » ; natures note de service, représentants, partenaires. La « personne » D-020 remplace le compte comme auteur avec la validation quatre yeux.

## Tests

`ent-db/src/tests_publications_an1a.rs` (4 parcours : cycle complet, refus de forme et de cible, portée de l'auteur, interdiction de communication et compte élève) et 6 tests de domaine.
