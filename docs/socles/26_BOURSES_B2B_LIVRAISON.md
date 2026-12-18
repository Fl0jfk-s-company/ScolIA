# Socle 26, lot B2b : barème, cycle de l'accord, relances (livraison)

**Contenu** (migration 2523, plage 2520–2539 du socle 26, fin de `migrate.rs`) :

- **Barème par campagne** (`brs_bareme`) : montant annuel et plafond de ressources indicatif par cycle (collège 1 à 3, lycée 1 à 6) et échelon. Modifiable tant que la campagne est ouverte, jamais supprimé (gardes de la base). Routes `GET` et `POST /bourses/campagnes/{id}/bareme`.
- **Cycle à l'accord** (`brs_dossier.cycle`) : `POST /bourses/dossiers/{id}/accord` accepte un champ `cycle` facultatif. Avec un cycle, l'échelon est borné et, si le barème porte la ligne, le montant doit être celui du barème. Sans cycle, comportement inchangé. Un accord garde son montant : changer le barème ne touche aucun accord passé.
- **Relances** (`brs_relance`, ajout seul) : un dossier en demande ou en instruction sans avis d'imposition est « incomplet » (`GET .../incomplets`). `POST .../relances` prévient les responsables et l'élève majeur, au plus une fois par dossier et par semaine, avec un texte qui ne dit ni la pièce ni un motif. Jamais de relance sur un profil, seulement sur un dossier.
- **Web** (`/web/bourses`) : section barème, formulaire d'accord avec cycle et montant du barème repris en un clic, section « Dossiers incomplets » avec bouton de relance (comptes seulement, aucun nom).

**Droits** : `bourses.gerer` (aucun nouveau droit). Routes dans `ent-api/src/bourses_b0.rs`.

**Vérifié** : migration jouée deux fois et gardes éprouvées sur PostgreSQL 16 (barème, cycle, journal des relances, campagne close) ; clippy `-D warnings` sur `ent-db`, `ent-api`, `domain-eleve` ; clippy et tests du modèle du web (ssr et wasm). Tests de base du lot : `tests_bourses_b2b.rs` (voir le compte rendu de la PR pour leur résultat local).

**Hors lot** : mobile (aucun écran de personnel sur mobile ; l'avis de relance arrive par la notification existante) ; cycle déduit du niveau de l'élève (le niveau reste un texte libre) ; autres pièces requises (RIB pour le mode famille) ; versement bancaire et rapprochement (socle 25, P7) ; membres externes de la commission du fonds social (droit propre à décider) ; IA (BA12) et EPLE public (BA13).
