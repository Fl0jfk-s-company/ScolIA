# Socle 30 — lot CH3a : brouillons d'action (tables, états, empreinte)

**Fiche :** `LOTS_IA_FICHES_CODE.md` §CH3a. **Migration :** 2602 (fin de tableau, règle 38 ; `MIGRATION_TAG` inchangé).

**Livré**
- `domain_eleve::brouillon` (pur, sans base) : états `propose`, `confirme`, `execute`, `abandonne`, `expire`, `refuse_reverification`, `echec` ; fonction `transition` exhaustive (aucun `_ =>`), testée par table de vérité sur les 7 × 6 couples ; `empreinte` = SHA-256 de `(commande, paramètres triés par nom, état simulé)` avec préfixes de longueur (aucune ambiguïté de concaténation), décimaux en forme canonique.
- Migration 2602 : `ent_brouillon_action`, `_parametre` (une seule colonne de valeur remplie, selon le type), `_element` (rang 1 à 50), `_evenement` (ajout seul, déclencheur). Gardes par déclencheur : un brouillon ne change que d'état, selon la table du domaine ; un état final ne repart pas. Aucune colonne JSON, tableau ni BYTEA ; textes de contenu scellés (aperçu, commentaire, ligne d'aperçu, texte court).
- `ent-db/src/brouillons.rs` : `brouillon_creer` (une transaction : brouillon, paramètres, éléments, événement), `brouillon_lire_pour_acteur`, `brouillon_appliquer` (seule porte de changement d'état ; une confirmation après le délai fait passer le brouillon à `expire` et est refusée), `brouillon_expirer_echus`.
- Restauration (E9) : déclarée au registre des données ; `propose` → `expire`, `confirme` → `echec`, `execute` inchangé.

**Écarts assumés avec la fiche**
- Destinataire « mission » : `destinataire_mission_type_id` (la file d'un **type** de mission : les agents qui ont une mission active de ce type), et non une mission individuelle, qui est celle d'une seule personne.
- RLS : isolation d'établissement par `ent_rls_poser` ; le filtre « auteur, destinataire ou mission active » est posé par le dépôt (une seule porte de lecture, « introuvable » sinon), comme les autres dépôts à droit de lecture par personne. Pas de variable de session supplémentaire.
- Pas de colonne `cle_idempotence` : la clé est l'identifiant du brouillon (fiche CH3b, étape 8).
- Transition `confirme → echec` ajoutée (exécution qui échoue après confirmation) ; la fiche ne listait que `propose → echec`.
- Neutralisation par le registre déclaratif plutôt que par une fonction `neutraliser_brouillons_ouverts()` propre : la routine de restauration existante l'applique, avec test dédié.

**Hors lot (CH3b)** : routes, actions `ia.*`, confirmation, re-vérification, carte web. Ce lot est indépendant de la PR 451 (CH1) : il n'utilise ni `ent-ia` ni les actions `ia.*`.
