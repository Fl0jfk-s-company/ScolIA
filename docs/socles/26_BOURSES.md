# Socle 26 — Bourses et aides financières (conception courte)

> **Statut : conception à valider.** Rédigée par le fil de code 46 le 2026-12-06 faute de conception antérieure (état des lieux du 4 déc. : « 26 Bourses, 18 lots, tout à faire »). Elle s'appuie sur la fiche de `SOCLES.md` (domaine 26), sur les tables existantes (017, 033, 200, 582) et sur le socle 24. Un fil de conception sur Opus pourra la remplacer ; les lots ci-dessous restent compatibles.
>
> **Contre-revue du 2026-12-06 (fil 39)** : les règles de la bourse nationale de collège et de lycée ont été recoupées avec la page officielle [education.gouv.fr, « Les bourses de collège et de lycée »](https://www.education.gouv.fr/les-bourses-de-college-et-de-lycee-326728) (montants et dates de la campagne 2024-2025 ; le détail annuel est au BO, circulaire de juin). Ce qui est vérifié est marqué **[V]** ; le reste (plafonds de ressources, échelons 2 à 5 du lycée, montants de l'année en cours) reste **[H]** et se lit au BO de l'année avant B2. Les corrections apportées au texte d'origine sont listées en §8.

## 1. Périmètre

Bourses nationales de collège (**3 échelons**) et de lycée (**6 échelons**) [V] : campagne, dossier, échelon, déduction ou versement ; primes attachées à la bourse (§3 bis) ; fonds sociaux (commission, décision anonymisée) ; aides locales (région, département) ; quotient familial ; primes [H]. Hors socle : encaissements et prélèvements (25) ; facturation (24) ; comptabilité (48).

## 2. Existant à respecter

| Existant | Rôle | Conséquence |
|---|---|---|
| `ent_bourse_type`, `ent_eleve_bourse` (017) | bourse d'un élève : type, échelon, procuration, statut `demandee/acceptee/refusee/cloturee` | **Reste la source de la déduction en facture** (F2, `finances.rs`) jusqu'au lot B3, qui y branche les dossiers du socle 26. Pas de double écriture avant. |
| `ent_fin_bourse_bareme` (200) | montant annuel par (type, échelon, année) | Source du montant proposé à l'accord (B2). |
| `ent_echeance_bourse` (033) | échéance de versement | Lot B4 (versement). |
| Action `bourses.gerer` | direction, administrateur, comptabilité | **Droit unique de ce socle pour le personnel** ; réutilisé tel quel. |

## 3 bis. Règles réglementaires vérifiées [V]

- **Échelons selon le cycle** : collège 1 à 3, lycée 1 à 6. Le niveau de l'élève borne donc l'échelon (contrôle au lot B2, quand le niveau est fiable ; B0 accepte 1 à 6).
- **Versement en trois fois, un par trimestre** (collège et lycée). Le « montant annuel » de l'accord se répartit donc en trois échéances (B4) ; la déduction sur facture se fait par trimestre (B3), pas en une fois.
- **Calendrier** : la demande se fait de la rentrée à la mi-octobre (17 octobre en 2024) ; le CNED a une date propre (31 octobre) ; les établissements privés n'utilisent que le dossier papier déposé au secrétariat. Le consentement automatique à la reconduction se donne à la réinscription (juin à début juillet). Des demandes tardives ou pour changement de situation existent hors de ces dates : une campagne close n'interdit donc pas toute demande (voir Q4).
- **Qui dépose, qui paie** : la famille dépose (téléservice, ou papier) ; l'établissement instruit et saisit. Dans un établissement privé, les parents peuvent **autoriser le chef d'établissement à percevoir la bourse** (procuration) : `mode = deduction` reste donc possible en privé (réponse à Q3).
- **Primes qui s'ajoutent à la bourse** : prime d'internat (collège et lycée, déduite des frais de pension, trois fois) ; prime d'équipement (lycée, une fois, au premier trimestre, certaines formations de première année) ; prime de reprise d'études (16 à 18 ans, interruption de cinq mois au moins) ; bourse au mérite (lycée, accordée d'office aux élèves avec mention Bien ou Très bien au brevet). Chacune a son propre montant et sa propre règle : B7 les modélise comme **lignes d'accord distinctes** et non comme un échelon.

## 3. Principes

1. Un dossier est un **fait instruit** : campagne, élève, état, décision. Chaque état est gardé à l'historique en ajout seul ; aucune suppression.
2. L'accord fixe **échelon, montant annuel et mode de versement** ; le montant se lit toujours sur l'accord, jamais recalculé après coup.
3. La famille ne voit que ses propres dossiers, **jamais** ceux d'un autre foyer ; le motif d'un refus ne se diffuse pas à un tiers.
4. Les montants sont en centimes entiers. Aucune somme n'est envoyée dans un événement (identifiants seulement).
5. Rien ne s'applique tout seul à la facture avant le lot B3 ; la déduction reste sous contrôle de la comptabilité.

## 4. Modèle (lot B0, migration 2610)

- `brs_campagne` : une par année scolaire (`AAAA-AAAA`), ouverture, clôture prévue, clôture réelle (`close_le`, définitive).
- `brs_dossier` : campagne, élève, statut (`demande`, `instruction`, `accordee`, `refusee`, `annulee`), échelon 1 à 6, montant annuel, mode de versement (`deduction` ou `famille`), motif, référence externe, version.
- `brs_dossier_historique` : un état par version.

Gardes de la base : pas de suppression ; élève et campagne figés ; refusé et annulé définitifs ; un accordé ne peut qu'être annulé ; version +1 à chaque modification ; accord complet (échelon, montant, mode, décideur) ; refus et annulation motivés ; un seul dossier actif par élève et par campagne.

## 5. Transitions

`demande → instruction → accordée | refusée` ; `demande → accordée | refusée` ; annulation (avec motif) depuis `demande`, `instruction` ou `accordée`. Version lue obligatoire sur chaque geste (modification concurrente refusée).

## 6. Lots

| Lot | Contenu | État |
|---|---|---|
| **B0** | campagnes, dossiers, instruction, accord, refus, annulation, historique (API, base, RLS, tests) | ce lot |
| B1 | lecture par la famille et l'élève majeur (`GET /moi/bourses`, écran web `/web/mes-bourses`) ; **motif codé** (Q5) | **fait** (migration 2611). Reste : notification de décision, pièces justificatives (socle 7), mobile (après la PR 364 des factures) |
| B2 | barème par échelon par campagne (reprise de `ent_fin_bourse_bareme`), montant proposé à l'accord, **échelon borné par le cycle (collège 1 à 3, lycée 1 à 6)**, plafonds de ressources de l'année [H] | **fait en B2b** (migration 2523) : barème par campagne (`brs_bareme`, `/bourses/campagnes/{id}/bareme`), cycle retenu à l'accord (`brs_dossier.cycle`, collège 1 à 3), montant de l'accord contrôlé contre le barème quand un cycle est donné. Reste : niveau de l'élève fiable pour déduire le cycle sans saisie |
| B3 | branchement sur la facturation : déduction de l'accord (`mode = deduction`) au prorata des mois dus, fin de la double source `ent_eleve_bourse` (dès qu'un dossier non annulé existe pour l'élève et l'année, l'ancienne source se tait) ; `mode = famille` ne déduit rien | **fait** (aucune migration ; `finances.rs`, test `b3_accord_du_dossier_deduit_de_la_facture_sans_double_source`) |
| B4 | versement à la famille **en trois échéances trimestrielles** (`brs_echeance`, migration 2613) pour les accords en mode `famille` : génération, versement daté avec référence, annulation avec le dossier ; lecture famille (`GET /moi/bourses/echeances`, jamais la référence du versement) ; liste filtrable pour la comptabilité (`GET /bourses/echeances?statut=&trimestre=`) ; écrans web (personnel et famille). Reste : reliquat après déduction, rapprochement avec le socle 25 | **fait** (API `/bourses/dossiers/{id}/echeances`, `/bourses/echeances/{id}/versement`) |
| B5 | fonds social et fonds des cantines : plafond annuel tenu par la base, demandes à référence opaque, commission pseudonymisée (la vue ne porte jamais l'élève), décisions codées, historique en ajout seul ; routes `/bourses/fonds…`, écran web `/web/bourses/fonds` | **fait** (migration 2520). **B5b (migration 2524)** : délibération du conseil d'administration (`brs_fonds_deliberation`, ajout seul ; `GET` et `POST /bourses/fonds/{id}/deliberations`) ; le fonds des cantines n'accorde que si la dernière délibération (séance passée ou du jour) couvre son plafond (garde du service et de la base) ; section du `/web/bourses/fonds`. **B5c (migration 2525)** : membres de la commission (`brs_fonds_membre`, compte existant seulement, pas de nouveau rôle) avec le droit `bourses.commission_lire` donné par l'appartenance : vue pseudonymisée seule, sans export, chaque lecture au journal en ajout seul (`brs_fonds_consultation`) ; routes `/bourses/fonds/{id}/membres`, `/consultations`, `/moi/commission/fonds…`. Reste : lecture par la famille de ses demandes : `GET /moi/aides/fonds` |
| B6 | aides locales (région, département, commune, établissement) avec plafond par élève et budget, règlement publié aux familles ; quotient familial en ajout seul | **fait** (migration 2521) ; routes `/bourses/aides…`, `/bourses/quotient`, écran `/web/bourses/aides` |
| B7 | primes (internat, équipement, reprise d'études, mérite : §3 bis), cumul avec la bourse sous 4 000 € | **fait** (migration 2522). Reste : reprise des bourses de l'ancien modèle |
| B1b | avis de décision aux responsables et à l'élève majeur (sans montant ni motif) ; pièces justificatives (lot B2 de code, migration 2612) ; écrans web du personnel `/web/bourses` | **fait** (branche, à verser) |
| B7b | recours et nouvelle demande après refus ou changement de situation (Q4) | **fait** (migration 2522) : un recours accepté ouvre un dossier de remplacement |
| B8 | écrans web (Leptos) et mobile | à faire |
| B9 | tableau de bord : taux de dossiers décidés, délai moyen, montants par échelon, primes, recours ouverts | **fait** (`GET /bourses/campagnes/{id}/pilotage`, sans identité). export CSV `GET /bourses/campagnes/{id}/pilotage.csv` (sans identité). Reste : relances sur dossiers incomplets Relances sur dossiers incomplets **faites en B2b** (`/bourses/campagnes/{id}/incomplets` et `/relances`, une par dossier et par semaine, message sans pièce ni motif). |

## 7. Questions ouvertes

- Q1 : montants par échelon (lycée, échelons 2 à 5) et plafonds de ressources de l'année : à lire au BO de l'année avant B2 [H].
- Q2 : **réponse [V]** : la famille dépose (téléservice ou papier) ; l'établissement instruit et saisit. B0 le permet (saisie par le personnel, référence externe). Un dépôt direct par la famille dans l'ENT relève de B1 et reste à décider.
- Q3 : **réponse [V]** : la procuration au chef d'établissement existe en privé ; `avec_procuration` de 017 reste pertinent. Reste à confirmer avec Florian le cas des établissements concernés.
- Q4 : le refus est définitif dans B0 et bloque une nouvelle demande dans la même campagne (un seul dossier non annulé par élève). Or une famille peut contester un refus ou changer de situation en cours d'année : à trancher avec Florian (lot B7b : recours, ou dossier de remplacement lié au premier).
- Q5 : le motif de refus ou d'annulation est du texte libre vu par la direction, l'administrateur et la comptabilité ; il ne doit contenir ni revenus ni éléments de santé. Faut-il des motifs codés (plafond dépassé, dépôt tardif, pièces manquantes) ? Recommandé à B1, avant toute lecture par la famille.

## 8. Corrections de la contre-revue (2026-12-06)

1. Cadre réglementaire vérifié et ajouté (§3 bis) ; Q2 et Q3 répondues.
2. Plafond du montant annuel ramené de 1 000 000 € à 5 000 € (code et migration 2610, non encore versée) : le cumul bourse de lycée au maximum, internat, équipement, reprise d'études et mérite reste sous 4 000 €.
3. Échelon et trimestres : lots B2 à B4 précisés ; B0 garde 1 à 6, faute de niveau fiable (`ent_classe.niveau` est un texte libre).
4. Ajout de Q4 (recours) et Q5 (motifs codés).
5. Constaté sans correction : la liste des dossiers fait une requête par ligne (1 000 au plus) ; à regrouper en une seule requête au lot B1.
