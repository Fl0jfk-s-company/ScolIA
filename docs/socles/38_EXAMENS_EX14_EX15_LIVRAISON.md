# Socle 38, lots EX14 (certifications) et EX15 (cérémonie de remise) : livraison

Conception : `38_EXAMENS.md` ; EXA-360 à 368 et EXA-440 à 452 ; R-EX29, R-EX30. Empilé sur la PR 365 (EX12 et EX8) : migrations 2773 et 2774.

## EX14, certifications Pix, ASSR, ASNS, PSC1 (migration 2773)
- **Passage** (EXA-360) : un élève, une certification du référentiel EX1 (non archivée), une date, un résultat (réussi, échoué, absent). Hors référentiel : refusé. Une seule réussite vivante par élève et certification.
- **Annulation** (EXA-361) : un passage ne se réécrit jamais ; une erreur s'annule avec un motif obligatoire, puis on saisit un nouveau passage.
- **Attestation** (EXA-363) : référence d'objet du socle 7 et empreinte SHA-256, versions en ajout seul ; **refusée sans réussite enregistrée et non annulée** (service et garde SQL).
- **Lecture famille** (EXA-364) : l'élève et ses titulaires voient les passages non annulés de l'élève, jamais ceux d'un autre (« introuvable »).
- 4 routes : `/examens/certification-passages` (GET, POST), `…/{id}/annulation`, `…/{id}/attestation`, `/examens/eleves/{id}/certifications`.

## EX15, cérémonie de remise (migration 2774)
- **Cérémonie** (EXA-440 à 442) : création, invités (idempotent, 500 au plus), états préparée → convoquée → tenue ; annulée est définitive.
- **Accord du responsable** (EXA-443) pour un mineur ; le majeur décide seul.
- **Opposition** (EXA-445, R-EX29) : déposée par l'élève majeur ou un titulaire du mineur, levée sans effacer l'historique. **La liste imprimable (EXA-446) exclut tout élève opposé et tout mineur sans accord** ; seul le nombre d'exclus est rendu.
- **Aucun lien public** (R-EX30) : ni jeton ni URL ; toutes les routes exigent une session. Depuis, un invité **sans compte** répond par un lien nominatif (EXA-444) : muet avant le code reçu à l'adresse de sa fiche, ni jeton ni code en base.
- 8 routes sous `/examens/ceremonies` et `/examens/eleves/{id}/invitations`.

## Choix par défaut
1. Droit `examens.session_gerer` pour la gestion : pas d'action dédiée `certifications.gerer` dans ce lot (le référentiel reste sous `examens.parametrer`).
2. Pas de score détaillé ni d'envoi à un organisme certificateur ; le PDF d'attestation lui-même (socle 7) n'est pas généré ici.
3. Les invités d'une cérémonie sont choisis par la gestion ; pas d'import automatique depuis les résultats EX13 (lot suivant).
4. Écrans web et mobile : non inclus ici (les écrans web des examens sont dans la PR 517).

## Vérifié en local
`cargo clippy -D warnings` sur ent-db et ent-api ; migrations 2773 et 2774 rejouées deux fois sur PostgreSQL 16 (tables de référence simulées). Les tests `tests_examens_ex14` et `tests_examens_ex15` (feature `labo`) sont écrits mais **non exécutés en local** : leur compilation dépasse la mémoire du conteneur ; la CI est le premier verdict.

## Écrans web (même PR)
Module `ent-web-app/src/modules/examens_certifs/` (logique pure et testée dans `modele.rs`), client `ent-web-api/src/examens_certifs_ceremonie.rs` (types JSON repris du serveur) :
- `/web/examens/certifications-passages` (personnel) : saisie d'un passage (certification du référentiel, élève par recherche, date, résultat, niveau), liste, **annulation avec motif obligatoire** ; aucun passage n'est supprimé.
- `/web/examens/mes-certifications` (élève et responsables, choix de l'enfant) : résultats et date de l'attestation.
- `/web/examens/ceremonies` (personnel) : création (jour et heure de Paris), invitation d'élèves, convocation, tenue, annulation, **liste imprimable** (seul le nombre d'élèves non listés est montré).
- `/web/examens/mes-invitations` (élève et responsables) : présence, accord de publication d'un responsable (mineur), dépôt et levée de l'opposition au droit à l'image. Les boutons suivent la même règle d'âge que le serveur (`modele::actions_invitation`, testée) ; le serveur reste l'autorité.
- **Pas d'entrée de menu** : le menu « Examens » arrive avec la PR 517 (écrans EX-W1 à EX-W3) ; ces quatre adresses y seront rattachées après son versement, pour éviter un conflit sur `navigation.rs`.
- Non fait : dépôt du PDF d'attestation (socle 7 sans écran), invitation en masse par classe, parcours navigateur (Playwright).
- **Mobile** : aucun écran d'examens n'existe dans les applis Android et iOS ; rien n'est ajouté ici.

Vérifié en local : `cargo clippy -D warnings` (ent-web-app, ent-web-api), 1066 tests ent-web-app et 44 tests ent-web-api verts, dont 5 nouveaux. Non vérifié en local : compilation wasm32 (cible absente du conteneur), la CI s'en charge.
