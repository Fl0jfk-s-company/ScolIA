# Socle 38, lots EX9, EX10 et EX11 : fraude, oraux, CCF — livraison

Conception : `38_EXAMENS.md` §11.6 (fraude), §12.1 à §12.3 (oraux, CCF, chef-d'œuvre) ; EXA-230 à 233, 280 à 289, 300 à 308 ; R-EX21, R-EX22, R-EX24, R-EX27.
Empilée sur la PR 365 (qui contient les PR 277 et 356) : les migrations 2768 à 2770 s'ajoutent après 2767 et avant 2771 dans `migrate.rs`.

## EX9 — fraude présumée (migration 2768)
- `ent_exa_fraude` : constat rattaché à une **salle de l'épreuve** (donc à une surveillance EX4) et à un **candidat placé dans cette salle** (garde SQL). Déclaré par la gestion ou une personne affectée à la salle ; un surveillant non affecté est refusé.
- États **constaté → rapporté → clos**, sans saut (garde SQL). **Aucun état ni décision « sanctionné »** : les suites possibles sont maintien, annulation de l'épreuve pour l'élève, ouverture d'une procédure disciplinaire (geste humain, socle 13) ou sans suite, décidées par la **direction seule**, avec motif (R-EX24). Épreuve interne : la note est marquée suspendue jusqu'à la décision.
- Rapport : référence et empreinte du procès-verbal (objet du socle 7), puis contresignature (ou refus mentionné) par les autres personnes de la salle. La **transmission** n'est qu'une déclaration de la direction, jamais une preuve (R-EX22).
- Témoins : du personnel, visibles de la gestion seule. Aucune route pour les élèves ni les familles.
- 7 routes ; événements `examens.fraude_presumee`, `examens.pv_fraude`, `examens.fraude_suites`.

## EX10 — oraux (migration 2769)
- Jurys (deux membres du personnel au moins), sujets ou projets déclarés puis validés ou refusés avec motif, questions de grand oral (tirage au sort unique par passage, jamais rejoué).
- Passages sans chevauchement de jury, de candidat ni de salle (garde SQL) ; proposition de planning (ordre alphabétique, application explicite) ; absent : le passage reste en trace et un passage de rattrapage s'ajoute.
- Notes **ajoutées seulement**, une version par saisie, calculées sur la grille si des critères sont donnés ; saisies par un membre du jury du passage. Le **verrou** est posé par la gestion ; ensuite seule la gestion corrige, par une nouvelle version motivée (R-EX21). Les familles voient créneau, jury et salle, jamais note ni question tirée.
- **Aucune route ni colonne d'IA** : l'IA ne note jamais (R-EX27). 14 routes.

## EX11 — CCF, chef-d'œuvre, PV (migration 2770)
- Habilitations déclarées par la direction (discipline, période) ; une situation n'accepte que des évaluateurs habilités à sa date.
- Situations (CCF, élaboration et oral de chef-d'œuvre) avec grille ; une situation de **remplacement** partage la lignée de l'originale : **une seule note retenue par candidat et par lignée** (index unique).
- Évaluation par un évaluateur de la situation ; absence justifiée ou dispense avec motif (décision seulement, aucune pièce médicale, R-EX12). PV arrêté seulement si tous les candidats sont évalués (une absence justifiée exige un remplacement) ; il fige la situation, porte une empreinte, est signé par chaque évaluateur ; la transmission à l'application nationale n'est qu'une déclaration (R-EX22).
- Calcul 50/50 du chef-d'œuvre **affiché** pour information. Tableau des CCF pour la direction et le secrétariat. Le socle 51 (PBA3) appellera cette mécanique, sans la dupliquer. 7 routes.

## Choix par défaut (D-069)
1. Pas de rôle `examens.*` nouveau : la gestion est `examens.session_gerer`, la direction `examens.parametrer` ; les surveillants, jurys et évaluateurs sont reconnus par leurs désignations (EX4, jury, situation).
2. Les pièces (rapport de fraude) sont des références et empreintes : le dépôt du fichier (socle 7) n'est pas branché.
3. Hors de ce lot : EX13 (publication des résultats à la date nationale), EX14 à EX16, EX18 (RLS finale), écrans web (EX-W) et mobiles, convocation des jurys par message (socle 8), enregistrement audio (socle 27), lien note suspendue côté socle 21, création automatique de la procédure disciplinaire (socle 13).

## Vérifications locales
`cargo check` (bibliothèque et tests) et `cargo clippy -D warnings` sur `ent-db` et `ent-api`. Les tests PostgreSQL `ex9_`, `ex10_` et `ex11_` sont écrits ; voir la description de la PR pour leur état d'exécution.
