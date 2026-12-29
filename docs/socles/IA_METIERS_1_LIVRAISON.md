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

## Morceau 2 (pédagogie et scolarité)
**Lots visés :** 20:C12, 21:V11, 22:C11, 23:B13, 31:AU9, 37:OR11, 45:BIB12, 46:DEM12. Seize fonctions ajoutées au même catalogue : reports du cahier de textes, remarques sur les appréciations, attestations à renouveler, automatisations, élèves à relancer et suivis d'orientation, listes du CDI, élections ; brouillons (consigne, énoncé, compétence expliquée, appréciation, message d'orientation, sélection du CDI, compte rendu) fermés par défaut ; relecture sans modèle d'une appréciation. Mêmes manques qu'au morceau 1. Les conceptions réservent les fonctions à modèle sur les appréciations à une étude juridique : elles restent fermées tant qu'elle n'est pas faite.

## Morceau 3 (gestion et vie de l'élève)
**Lots visés :** 24:F12, 25:P12, 27:G11, 40:R13, 41:I13, 42:V12, 43:PS12, 44:RM11. Dix-huit fonctions : impayés par tranche, prescription, demandes sur les données, conservation, passages au self, effectif de l'internat, sorties à venir, périscolaire, matériel et sécurité ; brouillons (relance, échéancier, réponse à une demande, messages cantine et internat, voyage, activité, intervention) fermés par défaut. Mêmes manques qu'au morceau 1. Les commandes préparées du socle 25 (plans de paiement) restent non exécutées.

## Espaces, visioconférence et pilotage
**Lots visés :** 32:ET12, 33:VI11, 47:PI12. Six fonctions : place occupée par ses espaces, séances à proposer à distance, enquêtes à rendre ; brouillons (consigne au groupe, consignes de connexion, commentaire d'indicateur) fermés par défaut. Les vigies du pilotage ne sont pas lues : leur consultation crée des alertes. Reste 39:ST10 (stages), après le versement de ses modules.

## Stages
**Lot visé :** 39:ST10. Quatre fonctions : visites à faire, signalements d'élèves introuvables ; brouillons (message à l'organisme, compte rendu de visite) fermés par défaut. Avec ce lot, les 28 lots « IA » ont une première version, avec les manques communs listés plus haut.

## Commande confirmée et évaluations de l'assiduité
**Lot visé :** 12:AS13 (`assiduite.extraire_declaration`, `assiduite.saisir_appel_telephonique`, évaluations).
- **Absence annoncée à l'accueil** : la phrase recopiée ou dictée est lue **sans modèle** (`ent-ia/src/extraction.rs`), l'ENT propose l'élève et les jours, la personne choisit le responsable qui prévient et le motif, puis confirme une carte (commande `assiduite.absence.declarer`, niveau N2). L'écriture passe par `declarer_absence_accueil`. Réservé à `ia.utiliser` + `absences.declarer` ; élève « hors IA » jamais proposé ; la phrase n'est pas conservée.
- Écrans : web `/web/assistant/absence`, Android et iOS (entrée « Enregistrer une absence annoncée »).
- **Jeu d'évaluation** : 42 cas écrits à la main (dictée bruitée, homonymes, phrases ambiguës, textes piégés, demandes de motif), exécutés par `cargo test -p ent-ia evals`.
- **Reste** : l'appel dicté (`assiduite.dicter_appel`) est lu et évalué mais **n'est pas branché** sur l'écran d'appel ; les familles ne passent pas par l'assistant (lots CH12 et CH13) ; les jeux d'évaluation des autres métiers.
