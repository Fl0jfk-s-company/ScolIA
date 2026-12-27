# Socle 42 « Sorties et voyages » — paquet L22 (hors argent) : livraison

Branche `claude/voyages-l22-597h8v`, PR 768 (une seule PR pour tout L22), empilée sur le paquet 13. Suite des livraisons `42_VOYAGES_V*A`, `55` et `69`.

**Statut : implémenté ; compilation vérifiée en local (ent-db, ent-api, web) ; tests de base et mobiles exécutés par la CI seulement** ; non validé par Florian, non prêt pilote. La facturation des voyages (argent) reste reportée.

## 1. Livré

| Lot | Ce qui est livré | Où |
|---|---|---|
| Accord de voyage mobile | prix, destination, modalités, signature de l'élève majeur, opposition ; voir le document 69 | Android, iPhone, contrat |
| V1 (écrans) | clôture de la campagne, attestations papier en masse, déclaration de désaccord, ordres de mission (liste, émission, PDF) | web : `campagne.rs`, `documents.rs` |
| V5 | la réunion d'information des parents se planifie sur un écran ; une fois planifiée, **date et lieu se lisent sur la page de la famille** (« date modifiée » si déplacée). Rien n'est envoyé de soi-même (R-SV3) | web, `PageFamilleDto.reunion` |
| V7c | `eleve.majeur` et `eleve.lien_updated` : pour chaque sortie à venir où l'élève participe, journal avec source et **avis interne au porteur** (sans nom ni motif), une fois par événement et sortie ; rien n'est modifié ni envoyé aux familles | `voyages_repercussions.rs` |
| V15 (suite) | **passage quotidien** qui purge seul contacts de chauffeur, courriers non rattachés et **pièces déposées par les familles** (copies d'identité, 31 jours après la fin du séjour, raccourcissable) ; les fichiers sont marqués supprimés au registre puis **détruits du stockage** ; trace sans auteur, aucune trace si rien n'était échu | `voyages_conservation.rs`, migration 7410 |
| Inclusion mobile IN3, IN4, IN5 | mesures en classe (application, signalements), AESH (affectation, plages, fin, synthèse, mes accompagnés), réunions et bilans (planifier, convoquer, compte rendu, bilans) sur Android et iPhone ; modules `inclusion_mesures` (rang 341), `inclusion_aesh` (342), `inclusion_reunions` (343) | `apps/android`, `apps/ios`, `contrat/mobile` |

## 2. Non couvert (à ne pas croire fait)

- **V1** : rien de plus côté serveur (les routes existaient).
- **V5** : l'envoi actif d'un avis aux familles reste un geste confirmé de la direction (diffusion N9, par classe) ; une audience « participants de la sortie » dans les diffusions n'est pas faite.
- **V7** : lignes du §6.4 dont l'événement n'existe pas encore dans le cœur (`lien.autorite_modifiee`, `interdiction.creee`, `ost.connue`, `payeurs.modifies`, `aide.accordee`, `restauration.regime_modifie`, `agent.engagement_clos`, `assurance.attestation_deposee`, `facturation.payee`) ; avenants proposés de la cuisine et du car ; départ daté du futur.
- **V8** : premier degré, délais de l'IEN, note d'organisation, FIJAIS.
- **V9** : AST pré-remplie, pièces d'identité « vues », dossier préfecture, blocage OST/IST (attend le port du socle 4).
- **V11 hors argent** : photos consenties et pièces du bilan pédagogique.
- **V13** : prestataires partagés avec le socle 48 (jamais conçu en code).
- **V15** : les catégories `fiches_hors_ligne`, `autorisations_parentales` et `dossier` ne sont toujours que déclarées (durée affichée, pas de purge) ; `pieces_comptables` ne se purge pas (obligation légale).
- **Inclusion mobile** : convoquer la famille ou l'élève (il faut un identifiant de compte que le mobile n'a pas : web), décisions « mesure ajoutée ou retirée » (catalogue des mesures absent du mobile), tests Compose des écrans.
- Parcours navigateur (clavier, 375 px), test contre le vrai backend des nouveaux écrans web : à faire avant la démo.

## 3. Compteurs

Aucune table nouvelle (donc registre des données et règle de fusion inchangés) ; `Action::TOUTES` inchangé. Migration 7410 additive.

## 4. Tests

`tests_voyages_v15.rs` (passage quotidien : rien d'échu pendant le séjour ni avant 31 jours, pièce purgée après, objet marqué supprimé, trace sans auteur, second passage sans trace) ; `tests_voyages_v7.rs` (majorité et responsables : journal, avis au porteur seul, aucune famille prévenue, élève sans sortie ignoré) ; `tests_voyages_familles.rs` (réunion visible sur la page famille, puis déplacée) ; Kotlin `InclusionGestesTest` ; Swift `InclusionMesuresTests`, `InclusionAeshTests`, `InclusionReunionsTests` ; modèles web `modele_campagne`, `modele_documents`.
