# Socle 17, lot AN3 : suivi de lecture, prise de connaissance, relances (livraison)

**Date :** 2026-12-18. **Conception :** `17_ANNONCES.md` §11, §29 lot AN3 ; ANN-105, 106, 182, 231 ; R-PB18 à R-PB22, R-PB61. **Statut :** implémenté et testé en local (PostgreSQL 16, tests de labo) ; non validé par un utilisateur, pas prêt pilote. **Migration :** 2344 (voir `MIGRATIONS.md`). **Couvre :** serveur, web (Leptos), mobile (Android et iOS, le seul geste du destinataire).

## Ce que le lot apporte

- **Prise de connaissance** (ANN-106, ANN-182) : l'auteur la demande avant la soumission (`PUT /publications/{id}/suivi-reglages`, avec échéance facultative d'un an au plus et « information due ») ; le destinataire fait le geste (`POST /publications/{id}/prise-de-connaissance`), horodaté et lié à l'**empreinte de la version** prise. Idempotent ; une correction de fond la rend à refaire. Le fil expose `prise_requise`, `prise_faite`, `prise_echeance`.
- **Suivi** (`GET /publications/{id}/suivi`, auteur et détenteur du droit de portée établissement ; jamais un brouillon d'autrui) : par élève et par classe, « touché » (au moins un responsable joignable a lu), « pleinement » (tous), « non touché » ; **noms des élèves**, jamais l'état de lecture d'un parent (R-PB61). Un responsable dont le lien n'est plus communicant ne compte pas (PD-03) : l'élève est alors signalé « aucun responsable joignable ». Publication aux personnels : agrégats ; nominatif seulement pour une prise de connaissance demandée (R-PB21).
- **Relance** (ANN-105, R-PB22, S17-06) : aux seuls non-lecteurs (ou non-preneurs), **deux au plus**, **une par jour** (jour de Paris), aperçu puis confirmation par empreinte (les cibles ont pu changer), avis neutre sans texte, jamais à un lien non sollicitable ou non communicant. La ligne de la publication est verrouillée : deux relances simultanées ne dépassent pas deux. Après deux relances, l'écran propose le papier, le courrier ou l'appel de la vie scolaire (§11.3).
- **Familles non touchées de façon répétée** (ANN-231) : `GET /publications/familles-non-touchees`, au moins trois informations dues non lues par aucun responsable joignable sur trente jours, dans le périmètre de l'acteur ; le nombre seulement.
- **Ce qui n'est jamais enregistré** (R-PB19, R-PB20) : aucune heure de lecture (un jour), aucun pixel de suivi, aucune durée, aucun appareil.

## Écrans
- Web : composition (prise de connaissance, échéance, information due), bouton « Suivi de lecture » par publication (tableau par classe, élèves non touchés, relance avec aperçu et confirmation), section « Familles à joindre autrement », fil « Informations » avec le bouton « J'ai pris connaissance ».
- Mobile : état de la prise de connaissance et bouton dans le détail d'une information (routes : `routes.d/publications_suivi.txt`). Le suivi et la relance restent sur le web.

## Tests
`ent-db/src/tests_publications_an3.rs` (4 parcours de labo : prise par version et correction de fond ; suivi, relances, plafond, une par jour, confirmation périmée ; familles non touchées ; parent visé par une interdiction ni compté ni relancé), 4 tests web de logique d'écran, tests Kotlin et Swift (non exécutés ici : pas de Gradle ni de Xcode en session, la CI les rejoue).

## Hors lot
Attestation de diffusion pour une personne (ANN-260), version papier remise à l'élève et alerte au PP / secrétariat poussée (ANN-114), tableau de bord de pilotage (AN6, socle 47), suivi des personnels (AN9), audience « personnels » (non résolue avant AN9), branchement sur la diffusion du socle 8 (N9) : l'avis passe pour l'instant par `notifier_personne` comme la publication.
