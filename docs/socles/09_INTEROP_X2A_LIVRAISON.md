# Socle 9 — lot X2a (première part) : rapprochement, logique pure

- **Date :** 2026-12-06. **Conception :** `09_INTEROP.md` §6.5 (R-X7), §25 (lot X2a).
- **Statut :** codé et testé en unitaire (9 tests de `rapprochement`, 23 pour le crate). Aucune base, aucune migration, aucun branchement.

## Contenu (`ent-echanges::rapprochement`)
- `rapprocher` : mémoire confirmée → identifiant externe confirmé (une seule entité, sinon `Collision`, non résolue) → candidats par identité (triés, **jamais appliqués seuls**) → `Nouveau`. Un candidat refusé une fois (`Nature::Distinct`) n'est plus proposé.
- Un foyer n'est **jamais** rapproché par identité (ni libellé, ni adresse).
- La clé de correspondance d'une entité annuelle (division, groupe, service) porte l'année ; celle d'un élève ou d'une personne est pérenne.
- `dedoublonner_lot` (même clé source dans un lot : le premier est conservé) et `viser_la_meme_entite` (deux enregistrements distincts vers une même entité : à fusionner avant les différences).
- Les accès au domaine passent par le trait `Domaine` (ports des socles 2, 4, 5, 6 à implémenter) : le crate ne lit aucune table d'un autre domaine (D-026).

## Reste pour X2a
Migration 3903 (`ent_ech_correspondance`, `ent_ech_valeur_source` — HMAC par établissement : clé à décider avec le socle 1, D-16), implémentation du trait `Domaine` sur les ports des socles 2 et 4, tests d'intégration contre base.

## Suite (migration 3903 et mémoire de la source)
- **3903** `ent_ech_correspondance` (« même » / « distinct », année pour les entités annuelles, unicité partielle) et `ent_ech_valeur_source` (empreinte hexadécimale, versions de clé et de normalisation). RLS, registre, compte RLS +2. **Non appliquée localement** (pas de base).
- **Clé HMAC — décision : option la plus sûre et cohérente avec l'existant.** Pas de nouvelle infrastructure : `ent_auth::SecretBox::hmac_hex` (déjà utilisée pour les codes de vérification), sous une clé **dérivée de `ENT_SECRETS_KEY` par usage et par établissement** (`echanges-source-v{version_cle}:{établissement}`). Fail-closed hors labo si le secret manque. Les versions de clé et de normalisation sont stockées avec l'empreinte : une rotation ou un changement de règle invalide les anciennes empreintes sans fausse alerte d'écart. Le coffre d'hébergeur (démarche D-16) pourra remplacer la dérivation sans changer le contrat. Module `ent-echanges::memoire_source` (normalisation NFC, espaces, casse des noms ; l'entité et le champ entrent dans l'empreinte), 5 tests.
- **Non fait** : implémentation du trait `Domaine` sur les ports des socles 2 et 4 (lecture des identifiants confirmés et des candidats) : elle exige des tests contre base, absents de la session.
