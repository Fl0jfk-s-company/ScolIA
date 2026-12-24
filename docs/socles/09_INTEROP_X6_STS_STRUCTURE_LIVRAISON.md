# Socle 9 — lot X6 (part « structure ») : import des divisions, groupes, matières et services depuis STS-web

- **Date :** 2026-12-19. **Conception :** `09_INTEROP.md` FX-03, §25 (lot X6).
- **Statut :** codé ; lecteur testé en unitaire (6 tests) ; scénario base écrit (`tests_imports_sts.rs`, **non exécuté localement : pas de base**, la CI est le premier passage) ; écran compilé. Connecteur **`Experimental`** : lecteur écrit **sans fichier réel** (D-14), schéma tolérant, à valider sur trois établissements avant `Disponible`.
- **Empilé sur** la PR 703 (import SIECLE). La part « personnels » de X6 (agents, fonctions) relève d'un autre fil : ce lot ne lit d'un individu que son identifiant STS et son nom, pour désigner un enseignant à rattacher.

## Ce que fait le lot
Deux appels, même corps (`sts_xml_b64`, encodage d'origine conservé), droit `imports.appliquer` ; la validation exige en plus la gestion du référentiel :
- `POST /imports/sts-structure/apercu` : lit, contrôle, calcule le plan. **Aucune écriture** (transaction abandonnée).
- `POST /imports/sts-structure/valider` : relit le même fichier et crée **ce qui manque**, en une transaction.

1. **Garde-fous d'identité** (identiques au lot X5) : UAI du fichier comparée à celle des sites (étrangère ou illisible → refus), année du fichier comparée à l'année courante (autre année refusée sauf case « préparer une autre année »), année visée inexistante ou clôturée → refus.
2. **Lecture** (`ent-echanges::sts_structure`, logique pure) : divisions, groupes (avec leurs divisions d'appartenance), matières, services (enseignant × matière × division ou groupe, modalité, heures). Deux rangements de services tolérés : sous la division/le groupe, ou sous l'individu. Tout ce qui n'est pas reconnu est signalé, jamais inventé.
3. **Idempotence** : classe retrouvée par code et année, groupe par code et année, matière par code puis par libellé (sans ambiguïté), service par enseignant × cible × matière (tout état : un service annulé n'est pas ressuscité). Rien d'existant n'est modifié ni supprimé ; un second passage ne crée rien (testé).
4. **Enseignants** retrouvés **uniquement** par l'identifiant STS rattaché à un agent (`ent_agent_identifiant`, système `sts`), jamais par le nom. Non rattaché ou compte sans rôle de personnel : le service reste « en attente », listé à l'écran avec le nom du fichier et l'identifiant STS ; après rattachement dans la fiche de l'agent, on rejoue l'import.
5. **Écriture** : classes (niveau déduit du code), groupes (liés à leur division quand il n'y en a qu'une, sinon transverses), matières (`source_nomenclature = 'sts'`), services (`source = 'import_sts'`, heures hebdomadaires si ≤ 40 h, modalité « cours »). Un événement `import.lot_applique` (format `sts_structure`, comptes seulement) trace la validation.

## Sécurité
`roxmltree` : DTD refusée, 2 millions de nœuds au plus ; corps 12 Mo, 6 Mo décodés. **NUMEN et date de naissance jamais lus** (testé, y compris dans le plan renvoyé). Aucun nom dans le rapport ni dans les avertissements ; les noms ne servent qu'à reconnaître un enseignant à rattacher, à l'écran du personnel autorisé. Droit contrôlé avant tout traitement. Aucune nouvelle dépendance externe (`ent-db` dépend maintenant de `ent-echanges`, sans cycle).

## Écran
`/web/imports/sts`, entrée de menu « Importer STS-web » selon le droit `imports.appliquer` : dépôt, rapport (UAI, année, compteurs, avertissements, notes), aperçu (structure à créer, services à traiter d'abord, déjà présents comptés seulement, 150 lignes au plus), validation par case de confirmation, résultat. Modèle d'écran pur testé en natif.

## Hypothèses et limites (à lever sur fichiers réels)
- Balises et rangements reprennent les noms d'exports connus [H] ; le rapport affiche la répartition obtenue.
- Modalités de cours (CG, CI…) non interprétées : tous les services sont créés en modalité « cours ».
- Pas de lecture directe du `.zip`. Pas de professeur principal, pas de rattachement des élèves aux groupes, pas de création d'agent : hors périmètre.
- Un groupe cité sans division d'appartenance est créé transverse (à ranger ensuite dans la structure).
- **Non vérifié** : exécution du test base, parcours navigateur (axe, 375 px).
