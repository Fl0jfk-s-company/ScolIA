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
- **Depuis** : l'appel dicté est branché sur l'écran d'appel (web, Android, iOS) et les autres métiers ont des jeux d'évaluation (`ent-ia/src/evals_metiers.rs`).

## Restes des lots, sans compte Mistral (2026-12-29)
**Lots visés :** 14:AS13, 15:A13, 16:M13, et l'enchaînement (30:CH6).

### Implémenté
- **Actions à la suite** : un enchaînement de 2 à 5 étapes mêle réponses à envoyer et absences annoncées ; chaque étape a sa carte, confirmée à part. Web, Android, iOS.
- **Qui peut venir chercher un élève** (14) : même liste que l'écran de remise, interdictions en tête et sans motif.
- **Mes absences** (15) : dates et état, jamais la nature.
- **Dates d'une convocation** (15) : lues sans modèle dans un texte recopié (`ent-ia/src/lecture_texte.rs`) ; un texte qui parle de santé n'est pas lu. Rien n'est saisi.
- **Tri des nouveaux messages d'une boîte** (16) : repères (absence annoncée, justificatif, rendez-vous, document, paiement, consigne glissée dans le texte), sans accusé de lecture, sans lire les fils sensibles ni ceux d'élèves « hors IA ». Rien n'est classé ni envoyé.

### Ce qui manque encore
| Sujet | État | Pourquoi |
|---|---|---|
| Familles et élèves dans l'assistant (7, 12, 17, 18) | fermé | analyse d'impact et étude juridique à faire |
| Traduction des messages, publications et accords | existe dans les modules (messagerie, annonces, autorisations), avec fournisseur simulé | qualité à juger avec le vrai modèle |
| Traduction d'une pièce de discipline (13) et d'un courrier (7) | non codé | demande le modèle |
| Extraction depuis un PDF ou une image (7, 15) | non codé | demande un moteur de lecture ou le modèle ; seul le texte recopié est lu |
| Tri par modèle, proposition d'étiquette posée d'un geste (16) | non codé | les repères sont déterministes et ne posent aucune étiquette |
| Manques d'une procédure disciplinaire (13), règles de sortie tirées du règlement et PPMS (14), états mensuels et plan de réponse (15), résumé et classement de sensibilité des formulaires (18) | non codé | règles métier à concevoir ou modèle |

### Vérifications
Tests `ent-ia` (99), base réelle de test (22 : métiers, enchaînements, commandes, absence), web (17 et 9 gardes, contrôle navigateur), cœur Android. **Non vérifié** : compilation de l'application Android et d'iOS.
