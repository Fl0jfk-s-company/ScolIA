# Socle 51, lots PBA8 (échanges CFA), PBA9 (suivi et livret), PBA10 (mineurs, dérogations, référents), PBA13 (indicateurs) et PBA14 (reprise) : livraison

**Date :** 2026-12-12. **Branche :** `claude/project-thread-mk1f9c`, sur ENT. **Migrations :** **3031** (suivi, livret, entretiens, alertes), **3032** (dérogations, avis d'aptitude, référents), **3036** (reprise transitoire, PBA14), **3037** (échanges CFA, PBA8), **3038** (indicateurs publiés, PBA13), en fin de `MIGRATIONS` (règle 38). **Droits :** `apprentissage.livret`, `apprentissage.derogations`, `interop.cfa` (aucun rôle par défaut ; catalogue d'actions +3). `ApprentissageContrats` ouvre les indicateurs (PBA13).
**Conception :** `51_POST_BAC_APPRENTISSAGE.md` §14.2, §14.3, §20.8 ; R-PBA16, R-PBA17, R-PBA18, R-PBA25, R-PBA26, R-PBA40.

## Livré
* **PBA-220, 222** visites en entreprise : planifiée, confirmée par le maître d'apprentissage par son lien, réalisée avec compte rendu (drapeau `assiste_ia` quand le texte vient d'une proposition relue et validée par le formateur) ou annulée. Une visite close est figée ; elle ne se supprime pas.
* **PBA-221** confirmation par le maître d'apprentissage (`lien_visite_confirmer`) : seulement les visites de **son** contrat ; tout échec est le même « introuvable » (R-PBA16).
* **PBA-223, 224** livret en **ajout seul** (déclencheur) : une saisie est une version ; la valeur courante est la dernière par élément et par rôle (maître, formateur, apprenti). Le maître écrit par son lien, le formateur par le droit `apprentissage.livret`, l'apprenti dans **son** livret seulement. Le maître d'apprentissage ne voit que le livret, ses visites (sans compte rendu) et ses entretiens (R-PBA17) ; chaque consultation est journalisée (objets du journal des liens élargis par 3031).
* **PBA-225** entretien tripartite : brouillon tant qu'il n'a pas les trois signatures ; compte rendu figé dès la première ; signature jamais retirée ni remplacée ; suppression refusée une fois signé.
* **PBA-226** alerte de risque de rupture ou de difficulté, traitée une seule fois, jamais supprimée, jamais visible de l'employeur.
* **PBA-227, 228** registre des dérogations (preuve de date certaine obligatoire, échéance à 3 ans au plus, codes de travaux en table) ; retrait daté ; alerte d'échéance `derogations_a_echeance` (jour de l'établissement lu en base, variante `_le` à date explicite pour les tests ; J-30 par défaut).
* **PBA-229, 230** avis d'aptitude **sans aucune colonne de contenu médical** (R-PBA26) ; un nouvel avis s'ajoute, l'ancien ne se réécrit pas ; formation à la sécurité (date, formateur) et encadrant désigné.
* **PBA-231** `atelier_conformite` et `atelier_inscription_exiger` (R-PBA25) : un **mineur** (date de naissance inconnue = mineur) n'est conforme qu'avec dérogation valide à la date (non retirée, non échue), avis valide, formation faite et encadrant désigné ; la liste de ce qui manque est rendue. Un majeur n'est pas concerné.
* **PBA-232** référents handicap et mobilité : un seul par nature à une date (exclusion), le précédent est clos la veille.
* Routes `/apprentissage/*` (ent-api, avec session) et écran web `/web/apprentissage` (alertes à traiter, dérogations et échéances, référents).

## Ajouts du 12-12 (suite)
* **Route publique du maître d'apprentissage** (`/apprentissage/maitre/{jeton}/…`, sans session) : livret (lecture et saisie), visites (sans compte rendu), confirmation d'une visite, entretiens, signature. Le jeton du lien nominatif fait foi ; le même 404 répond à tout lien refusé ; `noindex` et `no-store` ; débit limité par IP ; liste fermée `PUBLIQUES` de la matrice de séparation mise à jour.
* **PBA8** `postbac_pba8` : déclaration de l'échange (adaptateur, fréquence, champs), **export figé** de l'assiduité en centre du mois avec empreinte SHA-256 (jours en centre attendus d'après le calendrier ; absences comptées seulement ces jours-là), **import en proposition** de contrats et d'assiduité (une ligne ne crée jamais de contrat seule ; la validation choisit l'élève et l'employeur), **écarts** (contrat inconnu, SIRET, diplôme, dates, absences) jamais appliqués, resynchronisation consignée en fait daté sans réécrire la copie. **Export des évaluations du semestre (PBA-212) non fait** : dépend du rattachement des notes du socle 21 aux apprentis.
* **PBA13** indicateurs calculés en lecture (effectifs par statut, contrats en cours, ruptures du mois, taux de présence en centre) et indicateurs officiels publiés enregistrés **tels quels** (source https, millésime, ajout seul), jamais recalculés.
* **PBA14** zone de reprise transitoire (lots à empreinte, lignes colonne/valeur, purge à 60 jours) convertie en propositions d'import ; rejouable sans doublon. Le retrait de `statut_apprenant` (3039) attend la décision E8 : non écrit. La reprise de `statut_apprenant` en périodes est déjà au PBA1.
* Écran web : liste des apprentis suivis avec formulaires (visite, livret, entretien, alerte). Routes `/apprentissage/*` pour PBA8, PBA13, PBA14.

## Hors du lot (à faire ensuite)
* **Branchement de `atelier_inscription_exiger`** sur l'inscription à une séance d'atelier : la séance de travaux réglementés n'existe pas encore dans ENT ; la garde est prête.
* Écrans web de PBA8 (exports, imports, écarts), de la déclaration de dérogation et de l'avis d'aptitude (la preuve de date certaine demande le téléversement d'une pièce), des indicateurs.
* **Mobile** (livret de l'apprenti, visite pour l'enseignant) : non fait ici, le registre de modules mobile est en cours de refonte (PR 496).
* Événements `apprentissage.*`, rattachement à l'unité (PBA2, PR 501), tâche d'accompagnement.
Compte RLS : +19 (calculé au registre).

## Tour 3 (2026-12-12) : compléments de module

- **PBA-212, export des évaluations du semestre** (migration **3039**, nature « evaluations » des exports figés, table `ent_apprentissage_export_evaluation`) : moyenne par matière sur la période, sur 20, des seules notes **publiées** ; l'échange doit déclarer le champ `moyennes_matieres` ; export figé par déclencheur, empreinte SHA-256. Routes `POST /apprentissage/echanges-cfa/{id}/exports-evaluations`, `GET /apprentissage/exports-evaluations/{id}`. La migration 3039 n'est donc plus disponible pour les retraits de statut (décision E8 : prendre un numéro libre à ce moment).
- **Événements** (outbox, charge utile : identifiants seulement) : `apprentissage.visite_realisee`, `apprentissage.entretien_signe`, `apprentissage.alerte_signalee`, `apprentissage.derogation_declaree`, `interop.echange_declare`, `interop.envoi`, `interop.reception` (agrégat `apprentissage`).
- **Web** : `/web/apprentissage/cfa` (déclaration d'un échange, exports assiduité et évaluations, indicateurs calculés et publiés, enregistrement d'un indicateur officiel, avis d'aptitude daté sans contenu médical).
- **Mobile, lecture seule** (Android et iOS) : module « Apprentissage ». Apprenti : contrat, visites (sans compte rendu du formateur), entretiens, livret (`GET /apprentissage/mes-contrats`, `mon-livret/{id}`). Personnel avec `apprentissage.livret` : contrats suivis et alertes. L'empreinte de caractérisation des espaces (`contrat/mobile/regles/espaces_fnv.txt`) passe à `6a092156a97a1a1d` : seul le profil élève voit un module de plus (justification : l'apprenti suit son contrat).
- **Vérifié en local** : tests ent-db PBA (13), registre, RLS, séparation ent-api, web (tests, clippy, fmt). **Non vérifié ici** : builds Android et iOS (hôte dl.google.com refusé, pas de Swift) ; leurs tests sont écrits (`ApprentissageTest.kt`) mais à voir en CI. Fixtures mobiles écrites à la main sur la forme des réponses.
- **Reste hors lot** : écran web de déclaration de dérogation (route prête et client prêt, pas de formulaire, la pièce justificative demande l'envoi d'un objet), indicateurs sur mobile, PBA3, PBA11, PBA12, retraits (E8).

## PBA10, compléments (2026-12-26) : garde branchée et écrans

- **Atelier à travaux réglementés** (migration **7753**, `ent_atelier_reglemente`) : un groupe de la structure ou une activité périscolaire est rattaché à une dérogation. La garde R-PBA25 s'applique à : composition de groupe (refus `mineur_non_conforme`, les autres élèves entrent), affectation à un groupe, options de scolarité, changement de classe, correction d'affectation, inscription et autorisation périscolaires, promotion depuis la liste d'attente (le mineur incomplet garde son rang, le suivant monte). Un dédoublement recopie la déclaration sur le nouveau groupe.
- **Limite** : le contrôle a lieu à l'entrée. Un avis échu ou une dérogation retirée après coup ne désinscrit personne ; le bouton « Vérifier les inscrits » liste les élèves à régulariser.
- **Web** (`/web/apprentissage`) : déclaration et retrait d'atelier, inscrits à régulariser, dossier d'un jeune (avis, liste, formation à la sécurité, encadrant, conformité), désignation d'un référent.
- **Reste** : mobile (non fait), écran de la route de conformité par date future, alerte automatique d'échéance d'avis. Compilation et tests à faire par l'assembleur.
