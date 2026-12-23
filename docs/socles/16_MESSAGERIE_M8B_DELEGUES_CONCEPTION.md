# Socle 16 — M8b : fils de classe et de délégués animés (conception)

Statut : **conception**, non codée. Réf. : `16_MESSAGERIE.md` §10.4, MSG-233, CM-28, R-M43 ; socle 5 (classes, élections).

## Constat (vérifié dans le code d'ENT)
1. Il n'existe **aucune table des délégués** (ni élection, ni mandat) ; `ent_classe` (092) n'a pas de représentant.
2. `ent_msg_fil.eleve_id` est **NOT NULL** : tout le contrôle de lecture du personnel (`actor_can_access_msg_fil`, vie scolaire, élève caché, portée D-022) raisonne sur « l'élève du fil ». Un fil de classe n'a pas d'élève.
3. La matrice (`msg_matrice.rs`) connaît déjà `EleveVersEleve::{Non, Delegues, Classe}` et la sortie volontaire d'un fil `classe`/`delegues` est codée (M8a).

## Décisions proposées
- **Mandats** : table `ent_classe_delegue` (établissement, classe, élève, rôle `titulaire|suppleant`, du, au, élu_par_user_id) ; saisie par le PP ou la CPE ; un élève = au plus un mandat actif par classe. À poser au **socle 5** (il en est le propriétaire) ; M8b ne fait que la lire par un port `delegues_de_la_classe`.
- **Fil sans élève** : on ajoute `ent_msg_fil.classe_id UUID NULL` et on rend `eleve_id` **nullable pour ces deux natures seulement** (`CHECK ((nature IN ('classe','delegues')) = (classe_id IS NOT NULL AND eleve_id IS NULL))`). Un élève « sentinelle » est écarté : il ferait fuiter le fil vers tout personnel qui suit cet élève. Les natures `classe` et `delegues` passent par un contrôle d'accès **propre** (`peut_lire_fil_classe`) : participants actifs seulement, jamais le pont des rôles réservés, jamais la portée « suit l'élève ». Toute lecture SQL existante qui joint `eleve_id` doit être relue (inventaire par `grep eleve_id` sur `msg_repo.rs`, environ 40 sites) : c'est le coût principal du lot.
- **Ouverture** : par un adulte seulement (PP ou CPE de la classe, MSG-233), jamais par un élève ; participants : l'animateur, les élèves de la classe (fil de classe) ou les délégués et suppléants en cours de mandat (fil de délégués), plus la CPE ou le PP référent. Les élèves peuvent répondre ; **jamais de message privé** entre élèves.
- **Cycle** : un élève qui quitte la classe ou dont le mandat prend fin sort du fil (`motif_sortie = 'fin_de_cours'` ou `'autre'`) ; mention d'encadrement (M8a) et réglage d'établissement `eleves_vers_eleves` relu à chaque envoi.
- **Hors périmètre** : parents (aucun participant famille), signalement (M10b), modération.

## Découpage de code proposé
1. Socle 5 : migration `ent_classe_delegue` + port de lecture (autre fil).
2. M8b-1 : migration (`classe_id`, `eleve_id` nullable pour ces deux natures, CHECK), `peut_lire_fil_classe`, relecture des sites `eleve_id`.
3. M8b-2 : `ouvrir_fil_classe_for_actor`, `ouvrir_fil_delegues_for_actor`, synchronisation des participants (mandats, changements de classe), tests d'isolation (parents, autres classes, anciens délégués).

**Pourquoi non codé ici** : l'étape 1 appartient à un autre socle et l'étape 2 modifie des lectures partagées par tous les fils ; à lancer comme lot dédié avec contre-revue, pas à la suite d'un autre lot.
