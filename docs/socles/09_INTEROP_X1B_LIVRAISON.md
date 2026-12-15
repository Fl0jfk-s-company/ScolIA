# Socle 9 — lot X1b : migrations 3900–3902 du moteur d'échanges

- **Date :** 2026-12-06. **Conception :** `09_INTEROP.md` §15.1.
- **Statut :** migrations écrites, enregistrées dans `migrate.rs`, classées au registre (domaine `echanges`), compte RLS +9. **Non appliquées dans la session** (aucune base) : la CI est le premier passage réel. Aucun code applicatif (service, droits, routes) dans ce lot.

## Tables (9)
- **3900** `ent_ech_profil`, `ent_ech_profil_degre`, `ent_ech_connecteur_etab`, `ent_ech_canal`.
- **3901** `ent_ech_reception`, `ent_ech_lot`, `ent_ech_lot_etape`.
- **3902** `ent_ech_enregistrement`, `ent_ech_rejet`.

## Écarts avec la conception §15.1 (D-036 : ni JSON, ni tableau, ni binaire)
| Conception | Ici |
|---|---|
| `degres TEXT[]` | table `ent_ech_profil_degre` |
| `planification JSONB` | différée au lot de surveillance (3907) |
| `synthese JSONB` du lot | compteurs `nb_enregistrements`, `nb_rejets` |
| `details JSONB` d'une étape | code du catalogue (`code`) |
| `donnees BYTEA` de l'enregistrement | **absent** : question ouverte pour X2a (objet du socle 7 référencé, ou colonnes typées) |
| `document_id` de la réception | colonne sans clé étrangère (le socle 7 reste maître de l'objet) |

## À décider
Où vit la fiche canonique d'un enregistrement (X2a). Les `*_par` sont nommés `*_par_user_id` (convention des migrations récentes).
