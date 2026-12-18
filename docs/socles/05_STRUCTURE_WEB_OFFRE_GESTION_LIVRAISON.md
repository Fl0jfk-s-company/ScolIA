# Socle 5 — écrans web « Créer et gérer l'offre » et « Règles de choix » (S5) : livraison

**Niveau :** *implémenté + testé en natif* (modèle d'écran, alignement JSON avec le serveur) ; **non validé par Florian ; non prêt pilote** ; parcours navigateur (clavier, 375 px, axe-core) et test contre le vrai backend **non faits** dans ce lot.
**Écrans :** `/web/referentiel/offre-gestion` (section « Créer et gérer les enseignements ») et `/web/referentiel/regles-choix` (section « Règles de choix »). Routes serveur déjà versées (`structure_offre.rs`), inchangées. Types partagés `ent-types::structure_offre` ; tests d'alignement dans `ent-api/src/structure_offre.rs` (`tests_alignement_offre_gestion_web`). Fermer ou rouvrir une offre reste dans « Matières et offre d'enseignements ».

## Créer et gérer les enseignements
- Choix de l'année (courante par défaut), recherche par code ou libellé, tableau trié par ordre puis code : code, enseignement (badge « Fermée »), modalité et admission, nombre de groupes, nombre de prérequis.
- **Nouvelle offre / Modifier** : code (non modifiable après création, lettres, chiffres, `_`, `-`, `.`, 40 caractères), libellé (160), matière facultative, modalité, code d'élection (alphanumérique, 10), admission, public, capacité (≥ 0, vide = illimitée), date limite de choix, ordre, hors contrat, ouvert aux vœux, niveaux et MEF concernés (filtre de recherche sur les MEF). Les erreurs de saisie sont signalées par champ avant tout envoi ; le serveur reste juge (codes en doublon, année close, cibles invalides).
- **Modification** : seuls les champs changés partent ; vider la matière, la capacité ou la date limite les efface ; les cibles ne partent que si elles changent (elles remplacent les précédentes). Rien à envoyer = la fenêtre se referme sans appel.
- **Groupes et prérequis** d'une offre : associer un groupe ouvert sans offre, dissocier (confirmation) ; ajouter un prérequis (un autre enseignement de la même année, ou une matière suivie l'année précédente, bloquant ou simple avertissement), le retirer (confirmation). Les prérequis sont dits avec des noms, jamais des identifiants. Une offre fermée n'accepte plus de changement.
- Boutons d'écriture selon `referentiel.gerer` (moteur) ; le serveur reste juge (403 affiché).

## Règles de choix et incompatibilités
- **Règle de choix** : « Langue 2 : exactement 1 parmi ESP, ALL — bloquante » ; portée niveau, MEF ou toute l'année (niveau et MEF s'excluent) ; de 1 à 50 enseignements, minimum ≤ nombre d'enseignements, maximum ≥ minimum ; bloquante ou simple avertissement. Archivage avec confirmation (l'historique est conservé).
- **Incompatibilité** : deux enseignements différents, motif facultatif, bloquante ou avertissement ; archivage avec confirmation.
- Listes vides expliquées (sans règle, toute combinaison est permise).

## Hors de ce lot
Réordonnancement par glisser-déposer ; duplication d'une offre d'une année à l'autre ; modification d'une règle existante (archiver puis recréer) ; simulation de l'effet d'une règle sur les choix déjà faits ; tests navigateur et contre le vrai backend.
