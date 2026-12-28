# IA des métiers, morceau 1 — livraison

**Lots visés :** 7:D14, 12:AS13, 13:D12, 14:AS13, 15:A13, 16:M13, 17:AN11, 18:FO11 (documents, assiduité, discipline, sûreté, absences des personnels, messagerie, annonces, formulaires et autorisations). Cadre : `IA_COEUR.md`.

## Ce qui est implémenté
- Un catalogue statique de 20 fonctions « métier » (`ent-rust/crates/ent-ia/src/metiers.rs`), branché sur le registre des capacités et sur les tâches : droits du métier **et** `ia.utiliser`, tâche ouverte par établissement, quota, journal sans contenu.
- Lectures déterministes (sans modèle), ouvertes par défaut au personnel : elles appellent le service métier avec le compte de la personne (`ent-db/src/ia_metiers.rs`), 40 lignes au plus. Un élève « hors IA » choisi seul n'est pas lu (dit seulement à qui peut voir l'élève, tracé au journal) ; il reste dans les listes de l'écran, comme dans le module (KC-17). Un élève protégé n'apparaît ni dans la recherche ni dans la vérification d'un texte pour qui n'est pas habilité.
- Brouillons de texte, **fermés par défaut** : ils passent par le point d'envoi unique (`ent-api/src/ia_envoi.rs`) et, tant qu'il n'y a pas de compte Mistral, par le fournisseur simulé hors production. Rien n'est enregistré, envoyé ni publié.
- Écrans : web `/web/assistant/metiers`, Android et iOS (entrée « L'assistant par domaine »).

## Ce qui n'est pas livré
Ces points figurent dans les conceptions et **ne sont pas couverts** :
- aucune commande préparée puis confirmée (brouillons N3 déposés dans les modules) : le texte est à recopier ;
- aucune fonction ouverte aux familles ou aux élèves (analyse d'impact et étude juridique à faire) ;
- dictée, extraction de documents, saisie téléphonique, traduction, tri par modèle ;
- jeux d'évaluation par métier (dont les 40 cas de 12:AS13) et jeux d'injection propres à chaque module ;
- évaluation écrite de l'article 6 §4 du règlement IA pour 15:A13.

## Vérifications
Voir la description de la demande de fusion. La compilation et les tests iOS ne sont pas possibles dans l'environnement de travail.
