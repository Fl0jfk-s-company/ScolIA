# Socle 18 — lots FO4 (sondages anonymes) et FO6 (résultats, suivi, exports) : livraison

Conception suivie : `docs/socles/18_FORMULAIRES.md` (branche `ent-mc0hoe`) §12, §15, §21.5, §21.7, §27, §29 ; lots précédents : `18_FORMULAIRES_FO2_FO3_LIVRAISON.md`.
Branche : `claude/lot-base-nbh0h1`, partie d'`origin/ENT` (ad696d71). Migration **2368** (plage 2360–2379 ; **2369–2379 libres**). `MIGRATION_TAG` inchangé.
Code : `ent-db/src/frm_anonyme.rs` (sondage anonyme : contrôles, file, lots, texte libre, notice), `frm_resultats.rs` (agrégats, ventilation, suivi, export CSV, publication) ; retouches de `frm_service.rs` (création anonyme, contrôle à la publication, écriture du dernier lot à la clôture), `frm_reponse.rs` (`anonyme` dans « à répondre », route nominative refusée pour un sondage anonyme) ; `ent-api/src/formulaires_s18.rs` (12 routes, aucune nouvelle source de routes) ; `ent-types/src/frm.rs` et `web/.../ent-web-api/src/frm.rs` (types et client) ; web : `modules/frm/resultats.rs` ; mobile : `Formulaires.kt` et `Formulaires.swift` (participation anonyme).
Tests : `tests_formulaires_fo4.rs` (2 tests de base), tests unitaires de `frm_anonyme.rs` (3) et `frm_resultats.rs` (2), tests du web (3) et du mobile (Kotlin et Swift, 1 chacun).

**Niveau** : implémenté, testé en local là où indiqué ci-dessous, **non validé par Florian**, pas de revue de sécurité indépendante.

## Ce qui est livré

| Action | Livré |
|---|---|
| FRM-126, 225 | création d'un sondage `anonyme` (collecte, unité `personne` ou `eleve_lui_meme`, jamais de destinataire confidentiel) ; un nominatif ne devient pas anonyme, ni l'inverse (garde en base) |
| FRM-225, 232 | contrôle à la publication : pas de question « accord », de date, d'heure, de nombre libre, de donnée sensible, d'identification (classe, âge, nom, sexe…) ; notice d'anonymat (`/frm/{id}/anonymat`, retournée à la participation) |
| FRM-227 | participation (`ent_frm_participation`) : personne, formulaire, **jour** ; une participation par personne, aucune correction |
| FRM-226, 231 | réponses en file **en mémoire du service**, écrites par lot d'au moins 10, **ordre aléatoire**, identifiants aléatoires, jour d'écriture ; dernier lot écrit à la clôture ; ni journal de réponse, ni événement (ils porteraient acteur et heure) |
| FRM-228 | seuil de 5 répondants : rien sous le seuil (total compris), cellules à 1–4 masquées avec suppression complémentaire |
| FRM-229 | texte libre désactivé par défaut, activable avant la publication seulement, mélangé et jamais montré sous le seuil |
| FRM-195 | résultats par question (choix, échelle, grille, classement, nombre, prise de connaissance, texte) |
| FRM-196 | ventilation par classe ou niveau (nominatif) ; refusée pour un anonyme (aucune classe n'est conservée) |
| FRM-190, 202 | suivi par cible (qui a répondu, quand, canal ; jamais le contenu) : nominatif pour l'auteur et les habilités, confidentiel pour le seul destinataire, refusé pour un anonyme |
| FRM-197 | export CSV journalisé (`ent_frm_export`, colonnes et nombre de lignes, jamais une valeur), formules neutralisées, colonnes C2 exclues sauf direction ; anonyme : agrégats seulement, refusé sous le seuil |
| FRM-198, 173 | publication des agrégats aux répondants (formulaire clos, jamais un confidentiel, seuil de 5 pour tous, sans texte libre) et lecture par les familles et élèves destinataires |
| Web | page de résultats (barres, ventilation, suivi, export, publication), participation anonyme, « résultats publiés » ; option « sondage anonyme » à la création |
| Mobile | Android et iOS : un sondage anonyme apparaît une fois dans « à remplir », se remplit sans élève ni clé d'intention |

## Compteurs (règle 28)
`Action::TOUTES` inchangé (aucun droit nouveau : auteur, co-auteur, `formulaires.gerer`, destinataire confidentiel). Sources de routes inchangées (routes dans `formulaires_s18.rs`). RLS : +4 tables. Registre des données : +4 tables. `TABLES_ELEVE` : inchangé (aucune des quatre n'a de colonne `eleve_id`). Colonnes JSON : 0. Dépendances : aucune.

## Hors lot (à faire)
- Relance des seuls non-participants (FRM-230) : le nombre de participants et de destinataires est exposé, l'envoi attend le socle 8.
- Comparaison avec l'an dernier (FRM-203), liste d'émargement (FRM-204), indicateurs de pilotage (FRM-207), synthèse IA du texte libre (FO11), « climat scolaire » et « pouls des personnels » comme modèles prêts (FRM-233, 234), sondage des personnels (cible personnel).
- Publication des résultats par une publication du socle 17 (AN1 non versé) : un indicateur sur le formulaire tient lieu de publication.
- Rôle `formulaires.reponses.lire` du §23.1 : non ajouté (compteur d'actions) ; la portée de lecture est celle du formulaire.
- Les réponses en file sont **perdues** si le processus redémarre avant l'écriture du lot (la participation reste) ; la file ne couvre qu'**un** processus (déploiement à plusieurs instances : à traiter avant la production). La file n'est pas chiffrée en mémoire.
