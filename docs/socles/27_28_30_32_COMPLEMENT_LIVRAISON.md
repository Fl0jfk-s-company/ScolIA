# Compléments des fiches 27, 28, 30 et 32 (29 décembre 2026)

Comblement partiel des manques relevés par `VERIFICATION_LOTS_F18-34_2026-12-29`. Migrations 8601 à 8603 et 8605 (8600 pris par 2viqxg).

## Fait
- **27 G2 (RGP-217)** : « Vos données » est lisible par tout compte connecté, sur « Mes données » (`GET /rgpd/vos-donnees`).
- **27 G1 (RGP-138)** : bouton « Pourquoi la garde-t-on ? » sur chaque durée (`GET /rgpd/pourquoi/{cible}`).
- **27 G9 (RGP-237, 239)** : écran `/web/rgpd/revue-annuelle`, revue (`conformite.valider`, une par année) et rapport.
- **28 MS6 (MSE-247, 249)** : page publique `/web/aide-activation`, liée dans chaque message d'activation ou de mot de passe.
- **28 MS6 (S-564)** : délais des deux relances d'activation réglables par établissement (3 et 10 jours par défaut).
- **28 MS7 (§6.5)** : le comparateur de l'année de doublon compare aussi les retards par élève.
- **30 CH10 (AST-208)** : « utile / pas utile » sur les réponses du modèle (reformulation, tâches métier, résumé d'un fil).
- **30 CH11 (AST-257)** : avis aux détenteurs de `ia.parametrer` à 80 % du plafond, une fois par mois.
- **32 ET9 (ETR-264)** : avis à la personne dont le dépôt fait franchir 80 % puis 95 % d'un espace.

## Deuxième passe (30 décembre 2026)
- **27 G4 et G5 sur mobile** : « Qui a consulté le dossier » (famille, élève) et violations ouvertes avec l'horloge de 72 h
  (détenteurs de `violations.gerer`), lecture seule.
- **32 ET4** : liens et pages dans un espace (migration 8602), web ; lecture sur mobile. Texte simple, adresses `http(s)` seulement.
- **32 ET3** : espaces de service (famille de fonctions), d'instance et de délégués (migration 8603), membres calculés,
  créateur animateur ; conseil de discipline et commission éducative sans espace.
- **28 MS5 (MSE-166)** : modèle de tableur à remplir et dictionnaire des colonnes pour chaque domaine de reprise.
- **30 CH6a** : « Demandez à l'assistant » (écrans, questions fréquentes, listes) sans modèle ni envoi.
- **30 CH7** : sur un texte collé, corriger, simplifier, raccourcir ou expliquer ; rien n'est gardé.
- **28 MS10 (MSE-238)** : visite guidée par rôle, à partir des fiches de prise en main (web).

Vérifié en local le 30 décembre : tests ciblés `ent-db` et `ent-api`, `ent-types`, les tests web de la CI et le cœur
Android. Non vérifié : module `app` Android et code Swift (ni SDK Android ni Swift dans le conteneur), suites serveur complètes,
rustfmt et clippy.

## Reste (non codé)
- 27 : catégories d'IBAN et `doublon.copie` (durées à confirmer), demandes éclatées (G10), versements en lecture
  restreinte (G12), IA conformité (G11), reste de G9 (mesures, chartes, export, remplacement).
- 28 : comparateur : sanctions, responsables, coordonnées et périmètre par classe (MS7), « vue telle que la voit X » (MS8),
  orchestration SIECLE/STS (MSE-165), visite guidée sur mobile, actions opérateur (MS1).
- 30 : budget par personne (AST-285), retour « utile » sur mobile, filtre de liste exécuté (CH6b : la demande reconnue
  ouvre seulement l'écran), questions de précision, `document.expliquer` sur un fichier et pièces éphémères (CH7).
- 32 : ressources GAR, notices CDI, épingles, plein texte (ET4), portfolio (ET10), lots de casier (ET7), branchements (ET8),
  reconduction avec contenu (ET2), photo vers PDF (ET13), archives ZIP (ET9).
