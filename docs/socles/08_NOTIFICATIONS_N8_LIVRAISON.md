# Socle 8 — Notifications : livraison du lot N8 (preuves, escalade, explications)

Statut : **implémenté ; compilé avec les tests (labo) et clippy en local ; migration et requêtes SQL jouées sur un PostgreSQL local jetable ; scénarios Postgres non exécutés ici** (la compilation des tests d'`ent-db` dépasse la mémoire du poste : la CI les exécute). Non validé, non prêt pilote. Conception : `08_NOTIFICATIONS.md` §8.2, §9.2, §9.5, R-N11, R-N52, R-N71, NTF-02, 03, 06, 08, 147. Base : `ENT`. Dépend de N1 à N3 (versés) ; **ne dépend pas de N4** (gabarits).

## Livré

| Brique | Contenu |
|---|---|
| Migration 3809 | `ent_ntf_trace` (ajout seul, sans clé étrangère vers le destinataire pour ne pas bloquer sa purge : lot N13), `ent_ntf_correction` (une correction par avis), vue publiée `ent_ntf_etat_v` (`security_invoker`, sans contenu ni coordonnée). RLS posée, rejouable. |
| `ntf::preuves::ouvrir_avis` | NTF-02 : `ouvert` + `lu`, arrêt des remises externes non transmises (dont l'escalade) avec le motif `lu_ailleurs`, lecture de l'élément de l'ENT. Idempotent, réservé au titulaire. |
| `accuser` | NTF-03 : geste explicite, jamais déduit d'une ouverture ; seulement pour U2 et U3. |
| `marquer_tout_lu` | NTF-06 : change seulement l'indicateur d'affichage de l'ENT ; n'arrête jamais une escalade. |
| `prendre_connaissance_par_lien` | R-N71 : vaut `ouvert`, arrête l'escalade ; « notification effective » seulement pour C0 et C1 sans code. |
| `escalader_non_lus` | §9.5 : après le délai de la nature, crée la remise d'escalade (SMS) liée à la remise d'origine ; fenêtre 7 h 00 – 20 h 30 en heure de l'établissement (changements d'heure inclus), consentement SMS de l'établissement, rejouable. |
| `a_verifier`, `statut_famille` | R-N52 : « transmis » n'est pas « joint » ; NTF-147 : statut seul pour l'accueil (jointe, transmise non confirmée, non jointe). |
| `corriger_avis` | CN-02, NTF-08 : l'élément initial reste, une notification de correction s'ajoute pour chaque destinataire qui avait reçu l'avis ; motifs fermés ; une seule correction. |
| `pourquoi_recu`, `pourquoi_pas_recu`, `ce_que_j_ai_recu` | Explications : la raison et les canaux pour moi seul ; les exclusions en détail pour un lecteur habilité, agrégées (« moins de 3 ») sinon (R-N51) ; liste de ce que j'ai reçu, sans contenu. |

Tests : `tests_notifications_n8.rs` (10 scénarios) et 4 tests purs dans `preuves.rs`. Compte RLS : +2.

## Limites connues (à ne pas masquer)

1. **Aucune route ni écran** : service appelable en Rust, comme N1 à N3. Centre de notifications, « ce que j'ai reçu » et « pourquoi » côté web et mobile : lot N14.
2. **La remise SMS d'escalade est créée, pas transmise** : la transmission au fournisseur, l'accusé et la vérification de la coordonnée sont le lot N5 (SMS OVH complet).
3. **L'accusé n'est permis que pour U2 et U3** : la conception prévoit une déclaration `Preuve::Accuse` par nature, absente du contrat actuel ; à ajouter avec la prochaine nature qui demande une preuve.
4. **Aucune tâche planifiée** n'appelle encore `escalader_non_lus` : à brancher sur le registre des tâches du socle 31 avec le lot N11.
5. **Non traités** : R-N53 (délai borné par l'appel), R-N67 et R-N68 (« il devrait être présent »), NTF-119 côté page (GET d'attente), NTF-125 et 126 (joignabilité), NTF-145 (dossier de preuve scellé), NTF-146 (bilan du matin) : lots N9, N11 et N13.
6. La correction ne couvre que les destinataires avec compte ; la correction par courriel ou SMS à une personne sans compte suit avec N4 et N6.
7. **Après contre-revue** : l'escalade filtre en SQL (nature à escalade, délai échu) et relit le droit, le gel et le lien à l'instant du passage (`ecartees`) ; la correction relit aussi le droit, ne trace que ce qui a été notifié et distingue « déjà corrigée » de « non prévue » ; l'accusé vaut lecture dans l'ENT comme l'ouverture ; `a_verifier` et `statut_famille` ignorent les avis annulés ; la lecture n'arrête qu'une remise encore planifiée (jamais U3, qui ne s'arrête que sur accusé). Le consentement SMS est celui de l'établissement : le consentement par personne n'est pas modélisé (lot N5). La vue `ent_ntf_etat_v` expose la sensibilité : les appelants appliquent le droit de voir.
8. **Correction hors ENT** : la correction n'est publiée que dans l'ENT ; son envoi sur les canaux externes déjà utilisés relève de N4, N5 et N6.
