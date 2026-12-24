# Socle 48 — lot CG1 : moteur d'écritures (livraison)

Migrations **2961 à 2964** (plage 2960–2979). Couche base de données et service ; routes HTTP et écrans : lot suivant (CG1b).

* **2961** entité (une par établissement, R-CG4), exercices (contigus, sans chevauchement, 18 mois au plus), périodes mensuelles (une période close ne se rouvre pas).
* **2962** plan de comptes ANC 2018-06 livré (l'établissement n'ajoute que des sous-comptes, D-048), journaux, tiers (numéros `C000123`, `F000001`…, aucun nom, R-CG21), compteurs monotones, journal des gestes en ajout seul.
* **2963** schémas comptables livrés, versionnés, figés (16 types de fait : facture et avoir aux familles, chèque, remise, espèces, banque, rejet, remboursement, facture fournisseur charge et immobilisation, paiement fournisseur, factures non parvenues, dotation, subvention, frais bancaires). **À valider par l'expert-comptable** (§9.2).
* **2964** écritures et lignes ; gardes en base : équilibre et au moins deux lignes à la validation, période ouverte (R-CG8), pièce (R-CG13), aucune opération diverse sur un tiers famille (R-CG12), écriture validée immuable (UPDATE, DELETE, ajout de ligne refusés ; seul le lettrage évolue).

Service (`ent-db/src/comptabilite.rs`) : `comptabiliser` idempotent par (type, fait, version) et recalcul du brouillard seulement (R-CG1, R-CG9) ; report d'une pièce tardive dans la première période ouverte, date d'origine conservée (R-CG8) ; saisie manuelle en brouillard ; validation tout ou rien, numéro continu par journal et exercice (compteur verrouillé), empreinte SHA-256 chaînée (§9.3) ; saisie sensible ou au dessus du seuil non validable par son auteur (R-CG23) ; contrepassation unique et liée (R-CG11) ; clôture de période dans l'ordre ; balance ; contrôle d'intégrité (trou, empreinte, chaînage, équilibre).

Droits : `comptabilite.lire`, `.saisir`, `.valider`, `.parametrer`, **sans rôle par défaut** (D-017) : un rôle paramétré les ouvre ; la lecture est incluse dans les trois autres.

Reste (suites) : routes et écrans web, analytique (2965, avec CG11), branchement des faits des socles 24 et 25 sur `comptabiliser`, contrôles nocturnes planifiés, rôles par défaut Compta et Direction.

Vérification : migrations 2960 à 2964 appliquées deux fois sur PostgreSQL 16 local sans erreur ; gardes d'immuabilité rejouées en SQL ; tests de service (`tests_comptabilite.rs`) à jouer en CI (le binaire de test dépasse la mémoire de l'environnement de développement).

## Lot CG1b : routes HTTP et écran web

* **Serveur** (`ent-api/src/comptabilite.rs`) : `/comptabilite/entite`, `exercices`, `exercices/{id}/integrite`, `periodes/{id}/cloturer`, `plan`, `plan/comptes`, `plan/comptes/{numero}/actif`, `tiers`, `operations-diverses`, `ecritures` (liste, détail, `valider`, `{id}/contrepasser`), `balance`. Aucune règle dans la route.
* **Web** (`/web/comptabilite/ecritures`, entrée « Écritures » avec `comptabilite.lire`) : création de l'entité, exercices et clôture des périodes, écritures filtrées par état, saisie d'une opération diverse avec totaux en direct, validation de la sélection, contrepassation motivée, balance, contrôle d'intégrité, plan de comptes et sous-comptes. L'écran n'ajoute aucune règle.
* **CG1c, faits des socles 24 et 25** (`ent-db/src/comptabilite_faits.rs`, `POST /comptabilite/faits/finances`, bouton « Comptabiliser la période ») : factures et avoirs émis, règlements (espèces, chèque, banque) et rejets de prélèvements déjà encaissés deviennent des écritures en brouillard, idempotentes par (type, fait, version 1), sur un tiers « famille » créé au besoin (`C000123`, sans nom). Le branchement est un **rattrapage** appelé à la demande plutôt que dans la transaction du fait : une comptabilité absente ou refusée ne bloque jamais une facturation ni un encaissement ; un fait qui ne passe pas est listé avec son motif, sans rien écrire (point de sauvegarde par fait). **Non couverts** (à valider avec l'expert-comptable) : bourses et aides affectées (compte 441), remise de chèques en banque, remboursements, frais de rejet.
* **CG8, fichier des écritures comptables (FEC)** (`ent-db/src/comptabilite_fec.rs`, `GET /comptabilite/exercices/{id}/fec`, droit nouveau `comptabilite.exporter`, KD-07, sans rôle par défaut, la lecture y est incluse) : les 18 champs de l'article A47 A-1 dans l'ordre, une ligne par ligne d'écriture **validée**, classées par ordre de validation, montants à virgule décimale, dates `AAAAMMJJ`, tabulation, UTF-8, tiers par numéro (`Payeur C000123`), nom `SirenFECAAAAMMJJ.txt`, provisoire tant que l'exercice n'est pas clos. Un validateur de format relit le fichier produit (champs, dates, montants, équilibre par écriture et global, continuité de la numérotation par journal, ordre de validation) et joint ses anomalies sans empêcher la remise. Geste journalisé et accès tracé. **Reste** (CG8 suite, CG13, CG16) : conservation du FEC définitif en objet immuable, à-nouveaux en première écriture, encodage ISO 8859-15 (S-4834), outil Test Compta Demat, annulation d'export, formats d'éditeur.
* Reste dans CG1 : contrôles nocturnes planifiés, droit `comptabilite.exporter`, rôles par défaut Compta et Direction, branchement des faits des socles 24 et 25.

## Analytique à axes fixes (migration 2965)

Quatre axes fixes (activité, séjour, pôle, site) sont semés à la création de l'entité ; huit sections d'activité sont fournies (enseignement, restauration, internat, pastorale, séjours, périscolaire, location, administration). Les lignes de charges et produits (classes 6 et 7) portent une répartition analytique, par défaut sur la section d'activité choisie ; une écriture ne peut être validée que si chaque ligne de classe 6/7 est répartie à 100 %. Le réalisé par section est exposé (`/analytique/realise`) et affiché dans l'écran Comptabilité. Sections activables ou désactivables par le droit `parametrer`. Vérification sur base laissée à la CI (la compilation des tests dépasse la mémoire de l'environnement local).

## Budget en versions (lot CG2, migration 2966)

Trois droits sans rôle par défaut : `budget.lire` (inclus dans les deux autres), `budget.preparer` (créer une version, saisir les lignes, proposer, renvoyer, supprimer un brouillon) et `budget.voter` (enregistrer le vote). Une version naît en brouillon, se propose, puis se vote avec date, instance et référence de la délibération ; la version votée est figée et devient le **budget courant** ; une décision modificative est une nouvelle version copiée de la dernière version votée ; une seule version est en cours par exercice. Une ligne budgète un compte de charge ou de produit (classes 6 et 7). Le **suivi** compare le voté au réalisé des écritures validées : disponible, taux, alerte à 80 % puis 100 %, « hors budget » pour un réalisé sans ligne votée. Garde de base : lignes immuables hors brouillon, version votée figée, transitions limitées (brouillon → proposé → voté, proposé → brouillon).

Hors de ce lot : enveloppes et crédits par discipline (CGA-131 à CGA-138), engagements (CG4), pré-remplissage depuis le simulateur du 24 et la masse salariale du 49, scénarios de simulation, document de présentation au CA, budget par section analytique. Vérification sur base laissée à la CI (la compilation des tests de `ent-db` dépasse la mémoire de l'environnement local).

## Lettrage, balance du cabinet, dossier de révision (lot CG9b, migration 2990)

- **Lettrage** (`/comptabilite/lettrage*`) : manuel (`comptabilite.saisir`, lignes validées d'un même compte lettrable et d'un même tiers, total débit = total crédit, sinon refus), automatique (règle de la pièce puis règle du montant ; proposition sans effet tant que `appliquer` est faux), délettrage (`comptabilite.valider`, motif obligatoire). Seules les colonnes de lettrage des lignes changent : empreintes et montants des écritures validées restent intacts.
- **Balance du cabinet** (`/comptabilite/rapprochement-cabinet*`, `comptabilite.valider` pour importer et annuler, `saisir` pour justifier) : import en lignes ou en texte `compte;libellé;débit;crédit`, équilibre exigé, même fichier refusé deux fois, écart compte par compte avec la balance de ScolIA à la date de la balance (concorde, écart, absent d'un côté).
- **Dossier de révision** (`/comptabilite/revision*`) : par compte, lignes, solde, lignes sans pièce, lignes non lettrées, écart avec la dernière balance du cabinet ; un compte est préparé par une personne puis revu par une autre, à condition que son solde n'ait pas bougé.
- Écran web : trois sections ajoutées à `/web/comptabilite/ecritures` (Lettrage, Rapprochement avec la balance du cabinet, Dossier de révision). Aucun nom de famille : tiers par numéro, nom avec `facturation.lire` seulement (serveur).
- Mobile : sans objet pour ce lot (travail de comptable, web seulement, `CG-M1` couvre les écrans mobiles de la comptabilité).
- Vérifié en local : scénario complet sur PostgreSQL (lettrage, délettrage, auto, import, écarts, justification, annulation, revue, immuabilité) ; tests unitaires des fonctions pures ; clippy et tests de l'écran. Non exécutés en local (mémoire du bac à sable) : les tests `ent-db` et `ent-api` de ce lot, à jouer en CI.
## Veille réglementaire (lot CG19, migration 2991)

- Catalogue de paramètres datés (R-CG33) : seuils de la commande publique (40 000 € puis 60 000 € HT au 1-4-2026, travaux, seuil européen), taux de TVA, référence de texte de la TVA (CGI jusqu'au 31-12-2026, CIBS au 1-1-2027), version du plan ANC, format du FEC, formats de facture électronique. `POST /comptabilite/reglementation/initialiser` pose les valeurs de départ ; celles marquées « [V-sec] » dans leur source sont à confirmer avec le cabinet.
- `GET /comptabilite/reglementation/parametres?date=` (valeur en vigueur et prochain changement), `.../parametres/historique?cle=`, `POST .../parametres` (nouvelle valeur strictement postérieure, source obligatoire, genre respecté), `GET/POST .../notes` (notes de version, CGA-362). Lecture `comptabilite.lire`, écriture `comptabilite.parametrer`.
- Écran : section « Veille réglementaire » de `/web/comptabilite/ecritures`.
- Non-régression : test `catalogue_coherent_et_fige` (clés uniques, dates croissantes, genre, valeurs clés figées) et test de la valeur en vigueur à une date.
- Hors lot : branchement des seuils sur les contrôles d'achats (CG3/CG4, PR ouvertes) : ils liront ces paramètres.
## FEC conservé (lot CG8b, migration 2975)

`POST /comptabilite/exercices/{id}/fec/enregistrer` produit le FEC et le **conserve** : numéro continu par exercice, contenu à l'octet près, empreinte SHA-256, nombre d'anomalies. `GET /comptabilite/exercices/{id}/fec/exports` liste les exports, `GET /comptabilite/fec/{id}` les relit **à l'identique** (l'empreinte est revérifiée : une altération en base est refusée), `POST /comptabilite/fec/{id}/annuler` les annule avec un motif (l'export reste consultable, le suivant prend le numéro suivant). Un export ne se modifie ni ne se supprime (déclencheur). Droit `comptabilite.exporter` partout, gestes journalisés. Le validateur gagne des contrôles liés à l'exercice (date d'écriture dans l'exercice, lettrage et date de lettrage ensemble, devise vide).

**Reste de CG8b** : à-nouveaux en première écriture (avec CG13a), encodage ISO 8859-15, outil « Test Compta Demat » (recette), imports du doublon (ventes Charlemagne, OD et paie, comparaison mensuelle : formats à obtenir, [NV]). Vérification sur base laissée à la CI (la compilation des tests de `ent-db` dépasse la mémoire de l'environnement local).

## Clôture d'exercice et à-nouveaux (lot CG13a, migration 2976)

`GET /comptabilite/exercices/{id}/preparation-cloture` (`comptabilite.lire`) rend les contrôles de pré-clôture (exercice non clos, périodes toutes closes, aucun brouillard, débits égaux aux crédits, exercice suivant ouvert et contigu, à-nouveaux pas encore générés) et le résultat provisoire. `POST /comptabilite/exercices/{id}/cloturer` (`comptabilite.parametrer`) refuse tant qu'un contrôle est rouge, puis, **en une transaction**, génère l'écriture d'à-nouveaux validée (journal des à-nouveaux, premier jour de l'exercice suivant, solde de chaque compte de bilan par tiers, résultat en 120 ou 129) et passe l'exercice à `clos` (immuable, déclencheur de 2961). Idempotente : l'écriture porte l'origine `cg_a_nouveaux` de l'exercice clos.

**Reste de CG13a** : écritures d'inventaire proposées (charges à payer, produits constatés d'avance depuis le 24, provisions de congés payés depuis le 49, dotations CG10), arrêté intermédiaire, livre d'inventaire, affectation du résultat (CG13b).

## Comptes annuels (lot CG13b, migration 2977)

`POST /comptabilite/exercices/{id}/comptes-annuels` (`comptabilite.valider`) calcule une version de travail du bilan et du compte de résultat depuis les écritures validées (à-nouveaux compris) : postes agrégés, bilan équilibré par construction (actif = passif, contrôlé en base), résultat en excédent (passif) ou en déficit (actif), colonne N-1 reprise telle quelle de l'état figé de l'exercice précédent. `GET` rend l'état figé, sinon la dernière version. `POST /comptabilite/comptes-annuels/{id}/figer` (`comptabilite.parametrer`) fige la dernière version, seulement après la clôture de l'exercice ; un état figé est immuable (déclencheurs) et n'admet plus de nouvelle version.

**Reste de CG13b** : annexe détaillée (fonds dédiés, contributions volontaires en nature classe 87), affectation du résultat par délibération, paquet de publication, validation par l'expert-comptable (K-CG3, jalon externe). Vérification sur base laissée à la CI.

## Analytique : clés, unités d'œuvre, coûts de revient, synthèses (lot CG11, migration 2978)

`PUT /comptabilite/analytique/cles` (`comptabilite.parametrer`) définit une clé (surface, effectifs ou manuelle) : un poids par section, toutes d'un même axe et actives. `POST /comptabilite/analytique/lignes/{id}/cle` (`comptabilite.saisir`) l'applique à une ligne de charge ou de produit en brouillard : parts au prorata des poids, **somme exacte** (plus grand reste). `PUT /comptabilite/exercices/{id}/unites` saisit une unité d'œuvre (repas, nuitée, élève, jour) d'une section ; `GET /comptabilite/analytique/synthese?exercice=&axe=` rend, par section, charges, produits, résultat et **coût de revient** par unité, avec les montants non répartis (invariant somme analytique = somme comptable). Aucune donnée nominative.

**Reste de CG11** : répartition automatique des faits des socles 24 et 25 par nature d'article, indicateurs au pilotage (47) avec seuil de diffusion, emploi des contributions (APEL), écrans web (CG-W). Vérification sur base laissée à la CI.

## Sceaux d'inaltérabilité (lot CG16a, migration 2979)

`POST /comptabilite/exercices/{id}/sceller` (`comptabilite.parametrer`) fige la tête de chaque journal (dernier numéro et empreinte chaînée) dans un sceau numéroté dont l'empreinte globale est signée (HMAC-SHA256, secret serveur) ; refusé si l'intégrité de l'exercice n'est pas propre ou si rien n'est validé. Sceau et têtes sont en ajout seul (déclencheur). `GET /comptabilite/exercices/{id}/sceaux` (`comptabilite.lire`) contrôle chaque sceau : empreinte globale, signature, tête de chaque journal au numéro scellé, exhaustivité. **Reste** : horodatage qualifié optionnel (Q-CG31), rôle de base propriétaire distinct (infrastructure), CG16b (outil de vérification autonome, archive par exercice, numérisation conforme A102 B-2).

## Reprise à la bascule (lot CG18, sans migration)

`POST /comptabilite/exercices/{id}/reprise` (`comptabilite.parametrer`) reprend la balance d'ouverture de l'ancien outil comme **une écriture d'à-nouveaux validée**, datée du premier jour de l'exercice : comptes de bilan seulement, tiers par numéro, totaux calculés égaux aux totaux déclarés de la balance de clôture officielle (écart zéro), exercice ouvert et vierge, une seule fois. **Reste** : reprise des immobilisations en plan d'amortissement (CG10), historique N-1 des comptes annuels, import de fichier.
## Immobilisations, subventions, fonds dédiés (lot CG10, migration 2974)

Deux droits sans rôle par défaut : `immobilisations.lire` (incluse dans la gestion) et `immobilisations.gerer`.

* **Biens en valeur** (`I000001`…) : catégorie (logiciel, construction, matériel, informatique, mobilier) qui fixe les comptes du plan livré (205/2805, 213/2813, 215/2815, 218300/281830, 218400/281840), coût, mise en service, durée linéaire en mois ou bien non amorti, section d'activité, référence de facture, lien facultatif vers la fiche du socle 44 (sans clé étrangère), subvention d'investissement qui l'a financé.
* **Plan d'amortissement** : base 30/360, par **cumul arrondi** (la somme des dotations égale exactement le coût, aucune dérive d'arrondi) ; prorata en jours la première année ; arrêt à la date de sortie (exclue). Le plan se fige en base dès qu'une dotation est proposée.
* **Dotations proposées** (`POST /comptabilite/immobilisations/dotations`) : une écriture en **brouillard** par bien et par exercice ouvert, née du schéma `dotation_amortissement` par le moteur (R-CG1) ; la ligne 681100 est répartie à 100 % sur la section d'activité du bien (« administration » par défaut) pour que le comptable puisse valider. Idempotent : un bien déjà traité est compté, pas recréé.
* **Sortie** (cession, rebut, perte, don) : date, motif, prix de cession pour une cession ; refusée si une dotation déjà proposée dépasse la date de sortie (contrepasser d'abord). **Non couvert** : l'écriture de sortie (le plan livré n'a ni 675 ni 775 ; avis du cabinet requis).
* **Subventions** (`S000001`…) : fonctionnement ou investissement, publique ou non, notifiée, reçue par fractions sans dépasser le notifié. La réception d'une subvention d'investissement passe par le schéma `subvention_investissement_recue` (512 / 131, brouillon, pièce obligatoire) ; celle d'une subvention de fonctionnement n'écrit rien (suivi seulement).
* **Quote-part** : la subvention d'investissement suit l'amortissement des biens qu'elle finance (par cumul arrondi, proposée avec les dotations, schéma `quote_part_subvention` 139 / 777).
* **Fonds dédiés** d'une subvention de fonctionnement : report posé à la clôture d'un exercice (borné par le montant), repris l'exercice suivant (emploi). **Non couvert** : les écritures 689 / 194 / 789.
* **Écran** : section « Immobilisations, subventions et fonds dédiés » de `/web/comptabilite/ecritures` ; il n'ajoute aucune règle.

Hors de ce lot : mode dégressif, composants et dépréciations (Q-CG32), reprise des amortissements antérieurs à ScolIA (CG18), comparaison inventaire en valeur / inventaire physique du 44 (CGA-249), seuil d'immobilisation S-4818, mobile. Vérification sur base laissée à la CI (la compilation des tests de `ent-db` dépasse la mémoire de l'environnement local).

## Fournisseurs (lot CG5, migration 2967)

Deux droits sans rôle par défaut : `fournisseurs.gerer` (fiches, contacts, vigilance, catégories d'achat, propositions et contre-appels d'IBAN) et `fournisseurs.iban.valider` (valider ou refuser un IBAN). Les réglages des achats (seuils de devis et de direction, tolérance d'écart, carence d'un IBAN, horizon et seuil de double validation des lots) se modifient avec `comptabilite.parametrer`.

Une fiche crée un tiers « fournisseur » du moteur d'écritures (numéro `F000012`, collectif 401000, aucun nom dans le tiers) ; un doublon probable (même SIREN ou même nom normalisé) est refusé tant que la personne ne confirme pas ; un fournisseur ne se supprime jamais (archivé, bloqué, plus tard fusionné). Le blocage se lève par une autre personne que celle qui l'a posé.

**IBAN (R-CG23, R-CG26, R-CG47)** : IBAN, BIC et titulaire sont scellés (AES-GCM, lié à la ligne), l'empreinte HMAC permet de détecter un IBAN déjà connu chez un autre fournisseur sans l'ouvrir, seul le masque sort. Une proposition (RIB signé référencé) doit être **contre-appelée à un numéro déjà connu** (celui d'un contact enregistré avant la proposition, jamais celui du courrier qui annonce le changement), puis **validée par une autre personne** que le proposant ; l'IBAN ne sert à payer qu'après la **carence** (5 jours par défaut) ; pendant un changement, l'ancien IBAN reste celui des paiements jusqu'à la décision. `iban_payable` (interne) rend l'IBAN en clair au seul fichier de virement (CG7a).

Hors de ce lot : fusion tracée des doublons (elle rattache commandes et factures : avec CG6), vérification du SIREN auprès de l'INSEE (appel réseau, [NV]), évaluation légère des fournisseurs, écrans (CG-W).

## Lot CG3 : demandes d'achat (2026-12-12)

Migration 2968, module `comptabilite_demandes.rs`, routes `/comptabilite/achats/catalogue` et `/comptabilite/achats/demandes/*`.

**Circuit (§11.1)** : brouillon, soumise, validée (ou refusée, à compléter, annulée). Lignes HT avec TVA et compte d'imputation (ou article du catalogue), totaux recalculés côté serveur. À la soumission : disponible du compte (voté − réalisé − réservé, lecture du budget CG2, verrou consultatif pour que deux demandes simultanées voient la réservation l'une de l'autre), doublon probable (même objet et même montant sous 30 jours), deux devis au-delà du seuil ou motif de dérogation. Validation par le responsable (`achats.valider`), puis par la direction (`budget.voter`) quand le montant dépasse le seuil de direction ou le disponible (motif requis en cas de dépassement). Personne ne valide sa propre demande (R-CG23) ; le second valideur n'est pas le premier. Les validations sont en ajout seul.

**Droits (D-017, aucun rôle par défaut)** : `achats.demander`, `achats.valider`, `achats.commander` (gestion du catalogue).

Hors de ce lot : l'engagement budgétaire réel (`engage_par_compte`, CG4), les écrans (CG-W).

## Lot CG4 : commandes, engagements, contrats, réceptions (2026-12-12)

Migrations 2969 et 2970, module `comptabilite_commandes.rs`, routes `/comptabilite/achats/commandes/*` et `/comptabilite/achats/contrats/*`.

**Commande (§11.2)** : une ou plusieurs demandes validées d'un même fournisseur (ou, en urgence, aucune demande avec motif obligatoire visible du responsable ; au-delà du seuil de direction, `budget.voter` en plus de `achats.commander`). Numéro `CMD-AAAA-NNNNN` sans trou. **Engagement** par compte à la création (TTC quand la TVA n'est pas récupérable, R-CG16) : il remplace la réservation de la demande dans le calcul du disponible. Un dépassement est une décision tracée (`depassement`), jamais une interdiction (R-CG17). L'engagement se consomme à la facture, s'ajuste (alerte au-delà de la tolérance des réglages) et se libère à l'annulation ou au solde ; ses mouvements sont en ajout seul. Annulation (émise, sans réception, motif) : les demandes redeviennent « validée », l'échéance de contrat redevient « prévue ».

**Contrats** : échéancier généré selon la périodicité, alerte de reconduction tacite (`date limite = fin − préavis`), résiliation motivée, commande d'une échéance qui engage son montant.

**Réceptions (§11.3)** : totale ou partielle, service fait, écarts (manquant, abîmé, non conforme), surlivraison signalée mais acceptée, reliquats avec relance proposée quand la livraison prévue est dépassée. Droit `achats.receptionner`, ou demandeur d'une des demandes de la commande (les siennes seulement).

Hors de ce lot (déclaré) : envoi de la commande par courriel avec aperçu (la route note seulement l'envoi), photo du bon de livraison, régie d'avances, engagement pluriannuel des contrats au-delà de l'exercice.

## Lot CG6 : factures fournisseurs (2026-12-12)

Droits (aucun rôle par défaut, D-017) : `factures_fournisseurs.deposer`, `.gerer` (rapprocher, accepter un écart, débloquer, litiges, annuler, fusion de fournisseurs), `.valider` (bon à payer ; second bon à payer par `budget.voter`).

**Fait** : dépôt avec lignes figées, doublon bloquant (R-CG25), IBAN imprimé différent bloquant et jamais utilisé pour payer (R-CG26), rapprochement à trois voies avec la commande et ses réceptions (ou le contrat) dans les tolérances du paramétrage, écart accepté avec motif ou litige (la facture sort des échéances), bon à payer par une autre personne que le déposant, direction au-delà du seuil par une troisième personne (R-CG23), **une seule** écriture d'achat validée au bon à payer (charge ou immobilisation), engagement consommé et commande soldée quand elle est facturée en totalité, avoirs, annulation motivée, fusion de fournisseurs (historique rattaché).

**Omissions déclarées** : écrans (CG-W), avoir sur immobilisation (écriture manuelle), prorata de TVA traité comme non récupérable, tiers d'un fournisseur fusionné conservé sur les écritures historiques, factures récurrentes, import OCR (CG20/CG21).

## Lot CG7a : lots de paiement et virement SEPA (2026-12-12)

Droits (aucun rôle par défaut, D-017) : `paiements_fournisseurs.preparer` (préparer, soumettre), `paiements_fournisseurs.valider` (valider, fichier, remise), `budget.voter` (seconde validation), `comptabilite.parametrer` (compte émetteur).

**Fait** : factures au bon à payer échues dans l'horizon regroupées en lot ; chaque ligne paie sur l'IBAN validé hors carence (jamais l'IBAN imprimé, R-CG26), revérifié à la validation et à la génération ; jour d'exécution ouvré ; lot soumis, validé par une autre personne que le préparateur après réauthentification par mot de passe, qui n'a ni proposé ni validé un IBAN du lot, seconde validation d'une troisième personne (`budget.voter`) au-delà du seuil de lot ; fichier **pain.001.001.03** généré une seule fois, scellé en base, identifiant et date figés (retéléchargement identique, empreinte SHA-256) ; remise constatée : un paiement et une écriture de règlement validée par ligne, facture « payée » ; annulation motivée avant la remise ; unicité d'une facture dans les lots actifs (verrou par entité).

**Omissions déclarées** : écrans (CG-W), jours fériés TARGET (seuls samedi et dimanche sont exclus), compensation des avoirs dans le montant payé, paiement des factures d'immobilisation (exclues des lots, règlement par écriture manuelle), réauthentification par passkey (mot de passe pour l'instant), dépôt automatique du fichier à la banque, retour bancaire (CG7b).

## Écrans web des achats (CG-W1 à CG-W4, 2026-12-12)

Module `modules/comptabilite_achats/` (Leptos), client `ent-web-api/src/comptabilite_achats.rs` (méthodes `ach_*`), feuille `style/achats.css`. Aucune règle dans l'écran : droits, séparation des tâches, seuils, rapprochement, carence d'IBAN et double validation restent au serveur ; l'écran n'affiche un bouton que s'il a un sens à l'état du dossier et si le moteur de droits l'accorde, et traduit les refus.

| Route | Contenu | Droits d'entrée (menu) |
|---|---|---|
| `/web/comptabilite/fournisseurs` | liste et recherche, création (avec doublon connu), fiche, contacts, vigilance et attestations à renouveler, blocage et archivage, **IBAN : proposition, contre-appel consigné, validation ou refus par un second valideur**, fusion tracée | `fournisseurs.gerer`, `fournisseurs.iban.valider` ou `comptabilite.lire` |
| `/web/comptabilite/achats` | demandes (mes demandes, à ma validation, toutes ; disponible de l'enveloppe, doublon, devis, circuit, dérogation), commandes (depuis demandes validées ou d'urgence avec motif, envoi, annulation, solde), **réceptions** (écarts, service fait, alertes), livraisons attendues, contrats | `achats.*` |
| `/web/comptabilite/factures-fournisseurs` | dépôt (facture ou avoir), file par état, rapprochement, écart accepté, blocages (doublon, IBAN différent), bon à payer, litiges | `factures_fournisseurs.*` ou `comptabilite.lire` |
| `/web/comptabilite/paiements-fournisseurs` | compte émetteur (masque), factures à payer avec **raison de chaque exclusion**, préparation, soumission, validation avec ré-authentification, fichier SEPA téléchargé, remise | `paiements_fournisseurs.*` |

Garde-fous visibles : **aucun IBAN complet affiché** (masques du serveur ; l'IBAN saisi part une fois, la zone est vidée) ; clé d'IBAN contrôlée avant l'envoi ; un lot « généré » est dit **non remis, rien n'est payé** ; seules les factures **cochées, affichées et payables** partent dans un lot (les sélections masquées sont comptées) ; le mot de passe de ré-authentification n'est ni gardé ni affiché ; une section refusée est dite (« non accessible avec vos droits »), jamais silencieuse.

Hors de ce lot (déclaré) : lecture automatique de facture et écran à deux couches (CG21), photo du bon de livraison, catalogue et commandes récurrentes (CG3b), création de contrat, relevés bancaires et rapprochement (CG7b), mobile (CG-M1). Parcours navigateur (axe-core, 375 px) à jouer sur la base de démo.

## Pièces entrantes et lecture sans OCR (CG20, CG21 réduit, 2026-12-12)

**Livré** (migration 3100, `ent-db` `comptabilite_pieces.rs` et `comptabilite_lecture.rs`, `ent-pdf` `texte_natif.rs`, routes `/comptabilite/pieces/*`, écran `/web/comptabilite/pieces`) :

- **Dépôt** (canal web ; le canal « mobile » est accepté par le serveur pour l'appli) : type déduit des octets (PDF, PNG, JPEG, WebP seulement), antivirus **avant** toute écriture et en échec fermé (analyse indisponible = dépôt refusé, aucune trace), fichier infecté = pièce en **quarantaine** (empreinte et motif, jamais l'objet, jamais lu, jamais indexé), même fichier = refusé avec le numéro de la première pièce (CCG-95), **original immuable** (SHA-256, triggers), **copie d'affichage désarmée** (PDF sans action de lancement, JPEG sans métadonnées) seule servie, par lien pré-signé court.
- **Texte natif** des PDF par page (lecteur maison tolérant, flux compressés, polices `ToUnicode`) ; recherche plein texte (casse et accents ignorés).
- **Lecture par règles** (sans OCR, sans réseau, sans IA) : référence, dates, HT/TVA/TTC, taux, SIREN (Luhn), TVA intracommunautaire, IBAN (mod 97, conservé **masqué**), numéro de commande ; chaque champ porte source, confiance, zone (page, caractères) et version du moteur ; **ancres par fournisseur** apprises à chaque validation ; fournisseur proposé d'après SIREN, TVA ou IBAN.
- **Contrôles** qui annotent sans bloquer : total incohérent (tolérance des réglages), taux inhabituel, date future ou ancienne, échéance avant la date, SIREN/IBAN à clé fausse, doublon, montant inhabituel, **IBAN imprimé différent de l'IBAN validé = alerte de fraude** (jamais utilisé pour payer), texte qui ressemble à une consigne (traité comme une donnée).
- **Validation humaine** : la personne saisit la facture (règles de CG6) et coche les valeurs lues qu'elle confirme ; la valeur validée est une **autre ligne** que la valeur machine ; exactitude par fournisseur et par champ ; pièce qui n'est pas une facture (relevé, autre) classée sans écriture ; rejet avec motif. La pièce est verrouillée et la facture naît **dans la même transaction** : ou les deux, ou rien.
- **Notes de frais** : refusées ici (dépôt et classement). R-CG54 les réserve au comptable et au valideur, alors que tout droit « factures fournisseurs » lit les pièces entrantes ; elles suivent leur propre circuit (CG6b).
- **Écran à deux couches** : texte du document avec la zone surlignée | champs lus et formulaire de validation préremplis.

**Tests** : `ent-db` `tests_comptabilite_pieces.rs` (4 scénarios sur Postgres, **en mode RLS stricte**), 10 tests purs des règles, 5 tests du lecteur PDF, 6 tests du modèle d'écran, 1 test du client.

**Non fait, déclaré** : OCR (Q-CG47 : une page scannée donne un texte vide, la facture se saisit à la main) ; courriel dédié et plateforme agréée (CG14) ; découpage d'un PDF multi-factures ; index `pg_trgm` ; IA (CG21b, hors lot) ; rectangle d'image des zones (les zones sont des intervalles de caractères) ; parcours navigateur (axe-core, 375 px) non exécuté ici ; tests HTTP de ces routes ajoutés à la liste « sans session et sans droit » mais non exécutés localement (mémoire).
## États de contrôle (lot CG9, sans migration)

Lecture seule, droit `comptabilite.lire`, sur les écritures **validées** (le brouillard n'y figure jamais) : **grand livre** d'un compte (période facultative, report de début de période, solde progressif, tiers par numéro ; plafond de 5 000 lignes), **récapitulatif des journaux** (écritures, bornes de numérotation, totaux), **balance à une date** (totaux et soldes par compte, mention d'équilibre), **balance âgée** des tiers (créances : familles, clients, financeurs, personnel ; dettes : fournisseurs) par tranches non échu, 30, 60, 90 jours et plus, sur l'échéance ou à défaut la date d'écriture, les lignes non lettrées les plus anciennes étant réglées en premier, les règlements en trop apparaissant comme avance. Hors de ce lot : lettrage manuel et automatique (CGA-229), rapprochement avec la balance du cabinet (CGA-235), dossier de révision (CGA-239), nom du tiers avec `facturation.lire`.
## Écrans web de la clôture, des FEC conservés et des comptes annuels (CG-W5 et CG-W6, 2026-12-12)

Sur l'écran des écritures (`/web/comptabilite/ecritures`), module `comptabilite/cloture.rs` : pré-clôture (contrôles, résultat provisoire, rien n'est écrit), clôture définitive proposée seulement quand tous les contrôles sont verts et après confirmation, **comptes annuels** (bilan actif et passif, compte de résultat, colonne N-1, version de travail recalculable, figeage seulement d'un brouillon équilibré), export FEC conservé (numéro continu, empreinte), relecture à l'identique et annulation motivée. Droits : `comptabilite.lire`, `.valider` (calcul), `.parametrer` (clôture, figeage), `.exporter` ; le serveur reste juge.
## Trésorerie (lot CG7b, migration 2973)

Trois droits sans rôle par défaut : `tresorerie.lire` (inclus dans les deux autres), `tresorerie.gerer` (comptes bancaires, import des relevés, rapprochement, caisse, prévisions, préparation de l'état mensuel) et `tresorerie.signer` (signer l'état de rapprochement, vérifier un comptage de caisse). Routes sous `/comptabilite/tresorerie/*` (`ent-api/src/comptabilite.rs`), service dans `ent-db/src/comptabilite_tresorerie.rs`, fonctions pures (lecture CAMT.053, OFX et CSV, IBAN, empreintes, score d'appariement) dans `ent-db/src/tresorerie_formats.rs`.

* **Comptes bancaires** : un compte 512 par banque, IBAN validé (clé modulo 97) puis conservé masqué (`FR14***…2606`) avec une empreinte salée par établissement, jamais en clair ; point de départ (date et solde communs à la banque et à la comptabilité) figé dès le premier relevé.
* **Relevés** : le contenu du fichier est envoyé dans le corps JSON (8 Mo, 20 000 mouvements au plus) ; aucun identifiant bancaire d'utilisateur (R-CG30). Même fichier réimporté : renvoie le relevé existant (statut 200, `deja_importe`). Relevés qui se recouvrent : empreinte par mouvement (date, montant, libellé, référence, contrepartie, rang), seuls les nouveaux entrent. Les mouvements antérieurs au point de départ sont comptés et écartés. Le solde final doit égaler le solde initial plus les mouvements.
* **Rapprochement** : automatique quand une paire de même montant atteint 85 sur 100 (même jour, ou référence et mot communs) et qu'elle est la seule meilleure du mouvement **et** de la ligne ; sinon file à la main avec candidats classés (30 jours de fenêtre). Un mouvement peut être rapproché à plusieurs lignes dont la somme est exacte ; un mouvement ou une ligne rapproché deux fois est refusé (index unique et gardes en base). Défaire exige un motif et est refusé dans un mois signé. Un mouvement sans écriture s'écarte avec motif (ou se comptabilise par une opération diverse du comptable).
* **État mensuel** : soldes du relevé et de la comptabilité, éléments en attente de part et d'autre (y compris les chèques en transit à cheval sur deux mois), écart inexpliqué qui doit être nul. Mois terminé et relevés sans trou exigés. Signature par une autre personne que le préparateur (contrainte en base), après recalcul : si la situation a changé depuis la préparation, il faut refaire l'état. Un état signé est immuable.
* **Caisse** : compte 53…, plafond (signalé, non bloquant), sorties bornées par le solde, annulation motivée (jamais de suppression), comptage avec écart motivé et vérification par une autre personne.
* **Prévisionnel** : solde comptable des banques actives, échéances non lettrées des comptes 411 (clients) et 401 (fournisseurs) placées par semaine (le retard tombe dans la semaine en cours), prévisions saisies (paie, subvention, impôt, emprunt, autre), première semaine négative signalée.

Hors de ce lot : écritures produites par une opération de caisse (journal de caisse seul pour l'instant), rapprochement par IBAN des fournisseurs (CG5), lots de paiement et fichier SEPA (CG7a), paie agrégée et subventions lues automatiquement dans le prévisionnel, écrans (CG-W4). Les libellés bancaires peuvent contenir des noms : aucune exportation de ces tables n'est prévue (R-CG21).

## Écran web de la trésorerie (CG-W4, 2026-12-12)

Module `modules/comptabilite_tresorerie/`, client `ent-web-api/src/comptabilite_tresorerie.rs` (méthodes `tre_*`), route `/web/comptabilite/tresorerie` (entrée de menu avec `tresorerie.lire`, `.gerer` ou `.signer`). Quatre sections : **banque** (comptes, import d'un relevé collé CAMT.053, OFX ou CSV, rapprochement automatique puis à la main avec la somme des lignes cochées comparée au mouvement, ignorer, défaire, rouvrir), **états mensuels** (préparation, signature seulement à écart nul), **caisses** (opérations, plafond dépassé signalé, comptages, vérification par une autre personne), **prévisionnel** (semaines, alerte de solde négatif, prévisions saisies). Aucun identifiant bancaire d'utilisateur ; aucun IBAN complet affiché ; le serveur reste juge. Hors lot : dépôt d'un fichier par sélecteur (le contenu se colle), parcours navigateur (axe-core, 375 px).

## Fusion de fournisseurs à deux personnes (2026-12-24, migration 6457)

Suite de l'audit de sécurité (07-04). Fusionner deux fiches change le bénéficiaire des factures non réglées : `POST /comptabilite/fournisseurs/{id}/fusionner` (`fournisseurs.gerer`) **propose** désormais la fusion ; une autre personne (`fournisseurs.iban.valider`) la confirme ou la refuse en voyant les deux IBAN masqués (`GET /comptabilite/fournisseurs/fusions`, `POST …/fusions/{id}/confirmer`, `/refuser`, `/annuler`). Tout est relu à la confirmation : états des fiches, factures approuvées, IBAN en attente, et IBAN validés vus à la proposition. Réglage `fusion_deux_personnes` par établissement, coché par défaut ; décoché, la fusion se fait en une fois et la trace le dit. Module `comptabilite_fusions.rs`, écran `/web/comptabilite/fournisseurs`.
