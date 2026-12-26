# Socle 50 — Premier degré (écoles)

**Statut :** conception (2026-12-05), à coder par lots E50-0 et suivants. **Migrations :** plage **3000–3019** (libre sur toutes les branches distantes le 2026-12-05 ; 2940–2959 appartient au socle 47). **Dépend de :** 2 (élève), 3 (inscriptions), 4 (administratif), 5 (structure), 6 (personnels), 8 (notifications), 12 (absences), 15 (appel), 22 (compétences), 40 (restauration), 43 (périscolaire). **Existant :** `domain-eleve::onde_export` (CSV minimal, sans mouvements ni effectifs).

Légende : [V] vérifié sur une source officielle, [H] hypothèse métier à confirmer, [D] décision de conception.

## 1. Ce que c'est, pour qui

Les ensembles scolaires privés sous contrat ont des **écoles** (maternelle et élémentaire) à côté du collège et du lycée ; les écoles publiques viendront ensuite. Une école n'est pas un petit collège : une seule enseignante (le professeur des écoles) garde sa classe toute la journée, l'appel se fait **par demi-journée**, les classes ont souvent **deux niveaux**, le directeur d'école enseigne et dirige en même temps, la commune est un interlocuteur (cantine, périscolaire, listes), et la base nationale est **ONDE**, pas SIECLE.

Acteurs : **directeur ou directrice d'école** (décharge de direction, pas de secrétariat dédié), **professeur des écoles** (toute la classe), **ATSEM** (agent de maternelle, [V] personnel communal dans le public, salarié de l'OGEC dans le privé), **AESH**, **enseignant spécialisé (RASED)**, **enseignant remplaçant**, **décloisonnement** (un enseignant prend un autre groupe pour une discipline), **famille** (appel du matin, mot dans le cahier, livret), **commune** (public), **inspection** (circonscription), **chef d'établissement** (ensemble scolaire : voit les écoles de son tenant).

Ce que chacun redoute : la liste d'appel oubliée à 8 h 30 pendant l'accueil, un enfant qui part avec la mauvaise personne (socle 14), la liste des élèves à envoyer à la mairie, le livret rempli en juin à la main, la base ONDE à retaper à chaque mouvement, un cahier journal qu'on refait sur papier pour l'inspection.

## 2. Principes

1. **Aucun nouveau modèle d'élève.** L'enfant est un `ent_eleve` (socle 2) ; l'école est un **site** (`ent_site`, UAI propre, socle 5 §5.2) ; la classe est une `ent_classe` ; le niveau est un `ent_niveau` (PS, MS, GS, CP, CE1, CE2, CM1, CM2 ; cycle 1, 2, 3 déjà portés par `ent_niveau.cycle`). Le socle 50 **ajoute** ce qui manque, il ne duplique rien.
2. **Une classe porte 0..n niveaux** (05_STRUCTURE §5.4, §9.6) [D] : table de liaison `ent_ecole_classe_niveau` ; une classe CE1-CE2 compte ses élèves par niveau.
3. **Une demi-journée est l'unité de présence** [V : le contrôle de l'assiduité et le signalement d'absentéisme se comptent en demi-journées, Code de l'éducation L131-8 et R131-5 à R131-9 : quatre demi-journées d'absence sans motif légitime ou excuse valable dans le mois]. Le seuil de signalement est un **réglage par école** (défaut 4) [D], jamais une constante.
4. **L'appel du premier degré n'est pas l'appel du second degré** : un seul appel par classe et par demi-journée, fait par la maîtresse, pas une liste par heure. Il **alimente le même registre d'assiduité** que le socle 15 (une absence de demi-journée est une absence) ; le socle 50 ne crée pas de seconde vérité sur l'absence (voir §6).
5. **Rythme paramétrable** [V 2024-2025 : semaine de quatre jours ou quatre jours et demi sur dérogation DASEN ; [H] pour le privé hors contrat] : jours de classe et demi-journées par école, pas de mercredi codé en dur.
6. **Aucun texte libre sur un enfant dans ce que voit la commune.** La commune reçoit des effectifs et des listes minimales (nom, prénom, classe, régime de cantine, date de naissance si la convention le prévoit) ; jamais d'allergie, d'absence motivée ni de motif libre.
7. **Droits** : le directeur voit toute l'école ; l'enseignant sa ou ses classes (et les décloisonnés qu'il prend, pour l'appel de ce groupe) ; l'ATSEM la liste de la classe sans dossier ; la famille son enfant. Les rôles passent par le socle 6 (missions) ; le droit `ecole.diriger` est attribué à la mission « directeur ou directrice d'école » (nouvelle mission-type au socle 6, lot E50-0).

## 3. Contenu du socle (lots)

| Lot | Contenu | Migrations |
|---|---|---|
| **E50-0** | **Profil de l'école et structure** : profil par site (UAI, type maternelle / élémentaire / primaire, directeur, rythme, seuil de signalement), classe à 0..n niveaux, effectifs par niveau. Le tout lu au socle 5 pour le reste. | 3000 |
| **E50-1** | **Appel par demi-journée** : séance d'appel, lignes par élève (présent, absent, retard), clôture, rattrapage de l'oubli, sortie en cours de demi-journée, comptage des demi-journées d'absence, **signalement** à la direction au seuil, branchement du registre d'assiduité. | 3001, 3002 |
| **E50-2** | **Cahier journal** : une page par classe et par jour, entrées par **domaine d'apprentissage**, visa du directeur, vue de l'inspection (lecture seule), reprise de la semaine précédente. | 3003 |
| **E50-3** | **Livret scolaire du premier degré** : positionnement par domaine et par période (cycle 1 : attendus de fin de cycle ; cycles 2 et 3 : quatre niveaux de maîtrise [V LSU 1D]), appréciation courte par période, bilan de fin de cycle, visa du directeur, remise à la famille, export. Réutilise le moteur d'éléments du programme du socle 22 (cycle déduit du niveau, 22 R-C06). | 3004, 3005 |
| **E50-4** | **ONDE** : effectifs de la rentrée, admissions et radiations, passage de niveau, export CSV conforme (remplace le stub), journal des exports, contrôle de cohérence avant export. La spécification d'import ONDE n'est pas publique [H : accessible aux éditeurs] : l'export est « tableur en attendant » (09_INTEROP FX-04), avec en-têtes versionnés. | 3006 |
| **E50-5** | **Décloisonnement, décharge, remplaçant, ATSEM** : service partagé d'une classe (le lundi, Mme X prend les CM2 en histoire), décharge de direction, enseignant remplaçant sur une classe, ATSEM affectée à une classe. | 3007 |
| **E50-6** | **Relation avec la commune** : liste communale (cantine, périscolaire, rentrée), fichier d'effectifs, abonnement de la commune à ses listes, liens avec les socles 40 (repas) et 43 (périscolaire). | 3008 |
| **E50-7** | **Écrans web** (directeur, enseignant, ATSEM) : tableau de bord d'école, appel du matin, cahier journal, livret, effectifs. | — |
| **E50-8** | **Mobile** : appel du matin sur téléphone, mot aux familles, photo de classe. | — |

Un lot ne dépend que des précédents ; E50-0 et E50-1 sont les seuls bloquants pour un pilote.

## 4. Modèle de données (E50-0)

Toutes les tables : `etablissement_id`, clés composites `(etablissement_id, …)`, RLS par `ent_rls_poser`, aucune colonne JSON, tableau ni BYTEA (D-036).

### 4.1 `ent_ecole_profil` — une ligne par site « école »
| Colonne | Rôle |
|---|---|
| `site_id` | clé composite vers `ent_site` ; une ligne par site |
| `type_ecole` | `maternelle`, `elementaire`, `primaire` |
| `uai_ecole` | UAI de l'école si distinct de celui du site, format `^[0-9]{7}[A-Z]$` [V] |
| `directeur_user_id` | personne portant la mission de direction (nullable à la création) |
| `jours_classe` | masque de 7 booléens (`lun` … `dim`) : lundi, mardi, jeudi, vendredi par défaut ; le mercredi matin à l'option |
| `demi_journees_par_jour` | 2 (matin, après-midi), seule valeur acceptée au lot ; réservé pour la maternelle à la journée continue |
| `seuil_signalement` | entier ≥ 1, défaut 4 [V L131-8] |
| `mois_signalement` | `civil` ou `glissant` : le mois se compte par mois civil par défaut [H, à confirmer par le chef d'établissement] |

Contraintes : le site doit exister dans l'établissement ; un site n'a qu'un profil ; le type `maternelle` interdit les niveaux CP à CM2 dans ses classes.

### 4.2 `ent_ecole_classe_niveau` — niveaux d'une classe
`(etablissement_id, classe_id, niveau_id)` unique ; au plus **trois** niveaux par classe [D] (triple niveau rare mais réel) ; tous les niveaux d'une classe doivent appartenir à la même école (même site que la classe). Un contrôle de cohérence rend les niveaux incompatibles avec le type d'école.

### 4.3 Vue d'effectifs
`ent_ecole_effectif_v` : élèves inscrits par classe et par niveau **pour l'année** (source : affectations du socle 5), sans date de naissance ni identité. Sert au tableau de bord, à ONDE (E50-4) et à la commune (E50-6).

## 5. Appel par demi-journée (E50-1)

- **Séance** `ent_ecole_appel` : `(classe_id, jour, demi_journee ∈ {matin, apres_midi})` **unique** ; ouverte par l'enseignant ou, pour le décloisonnement, par l'enseignant qui prend le groupe ; **clôturée** quand tous les élèves ont un statut ; l'heure de clôture est tracée.
- **Ligne** `ent_ecole_appel_ligne` : élève, statut `present`, `absent`, `retard` (heure d'arrivée) ; **motif codé** (pas libre) renseigné ensuite par la famille ou le secrétariat : `maladie`, `rdv_medical`, `famille`, `transport`, `intemperies`, `autre`, `inconnu` (défaut).
- **Oubli** : une demi-journée sans appel clôturé à l'heure limite (réglage, défaut 9 h) produit une **alerte** à l'enseignant puis au directeur ; le directeur peut faire l'appel à la place (tracé).
- **Départ en cours de demi-journée** : sortie ponctuelle (rendez-vous) avec la personne qui récupère l'enfant, vérifiée par le socle 14 (accueil).
- **Signalement** : par élève et par mois, nombre de demi-journées **d'absence sans motif retenu** ; au seuil de l'école, une alerte au directeur (lecture du compteur, pas d'envoi automatique à l'inspection). Le courrier type d'avertissement aux responsables vient du socle 8. La décision de signalement à la DASEN reste humaine [V R131-8, procédure académique].
- **Famille** : voit l'appel de la demi-journée de son enfant, déclare l'absence à l'avance (motif codé) ; la déclaration préalable pré-remplit la ligne d'appel du jour.
- **Cohérence avec le socle 15** : le socle 50 est la **source** de l'appel de l'école ; une vue de lecture (`ent_ecole_absence_v`) expose les absences de demi-journée au registre d'assiduité sans l'écrire deux fois. Pas de double saisie, pas de seconde table d'absences.

## 6. Cas limites (à tester)

1. Élève inscrit en cours de demi-journée : absent seulement à partir de son entrée.
2. Classe sans enseignant ce jour (maladie, non remplacé) : appel fait par le directeur ; classe répartie : appel des élèves dans la classe d'accueil.
3. Classe à deux niveaux : l'appel est unique pour la classe ; les effectifs se comptent par niveau.
4. Mercredi matin travaillé une semaine sur deux (dérogation) : le calendrier du socle 5 neutralise les jours non travaillés ; aucune séance d'appel attendue.
5. Journée banalisée, sortie scolaire de toute l'école (socle 42), grève du personnel (socle 12) : la demi-journée n'est pas due ou l'élève est « en sortie » et non absent.
6. Correction d'un appel clôturé : ajout seul avec auteur et motif, jamais réécriture.
7. Élève sorti de l'école (radiation) : plus attendu à l'appel dès sa date de sortie.
8. Triple niveau, double affectation (élève en inclusion dans une autre classe quelques demi-journées) : l'appel se fait dans la classe de présence, l'effectif reste dans la classe d'inscription.
9. Frère et sœur à deux niveaux : une déclaration d'absence peut couvrir les deux enfants du même responsable.
10. École qui passe de quatre à quatre jours et demi en cours d'année : les jours de classe sont **datés** (une ligne de profil d'une date à l'autre) [D, après E50-1].

## 7. Droits et traces

| Action | Droit |
|---|---|
| Lire le profil et les effectifs de l'école | `ecole.lire` (direction d'établissement, directeur, enseignants de l'école) |
| Modifier le profil, nommer le directeur | `ecole.diriger` (chef d'établissement, directeur) |
| Poser les niveaux d'une classe | `ecole.diriger` |
| Faire l'appel | enseignant titulaire ou remplaçant de la classe, directeur |
| Corriger un appel clôturé, appel à la place d'un enseignant | `ecole.diriger`, tracé |
| Lire l'appel d'un élève | enseignants de la classe, directeur, famille de l'élève |

Les écritures sensibles (profil, direction, correction d'appel) sont journalisées en ajout seul.

## 8. Frontières

| Sujet | Possède | Lit |
|---|---|---|
| Identité de l'enfant, responsables, accueil | 2, 4 | 50 |
| Sites, classes, niveaux, années, calendrier | 5 | 50 |
| Mission de direction, ATSEM, remplaçants | 6 | 50 |
| Registre d'assiduité du second degré | 15 | 50 (lit l'absence de demi-journée) |
| Livrets et bilans de cycle du collège | 22, 23 | 50 (même moteur d'éléments) |
| Repas, périscolaire, transports | 40, 43 | 50 (liste communale) |
| Remise de l'enfant à une personne | 14 | 50 (départ en cours de demi-journée) |
| Export ONDE | **50** | — |

## 9. Questions ouvertes (aucune ne bloque E50-0 et E50-1)

| # | Question | Réponse par défaut |
|---|---|---|
| Q-50-1 | Le privé sous contrat saisit-il déjà ONDE à la main ou via un éditeur (SGEC / Ange) ? | Export tableur versionné ; pas de dépôt automatique. |
| Q-50-2 | Mois civil ou mois glissant pour le seuil de quatre demi-journées ? | Mois civil, réglable. |
| Q-50-3 | Les listes à la commune passent-elles par une convention ou un simple export ? | Export à la demande du directeur, sans abonnement automatique. |
| Q-50-4 | Livret : forme exacte attendue par l'inspection du département ? | Modèle LSU 1D, rendu PDF par le socle 7. |
| Q-50-5 | Maternelle en journée continue ou deux demi-journées ? | Deux demi-journées. |

## 10. Plan de preuve

Chaque lot livre : migration(s) avec RLS et déclencheurs, fonctions pures dans `domain-eleve` (règles testées sans base), module `ent-db`, routes `ent-api`, tests contre la base locale, registre des données, `MIGRATIONS.md`, un fichier `50_PREMIER_DEGRE_E50_x_LIVRAISON.md`. Les tests couvrent d'abord les cas limites du §6 et les refus de droit.
