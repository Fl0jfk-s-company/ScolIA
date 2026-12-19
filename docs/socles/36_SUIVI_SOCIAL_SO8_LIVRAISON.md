# Socle 36, lot SO8 : cabinet de suivi, niveau 2 (livraison partielle, derrière la porte HDS)

Décision de Florian (2026-12-13) : l'hébergement HDS est prévu ; le cabinet se code derrière sa porte, inactif tant que le HDS n'est pas en place.

## Livré
- **Schéma du cabinet** : `ent-rust/migrations_cabinet/0001_cabinet_psy_social.sql`, série **séparée** de la base principale (jamais lue par `migrate.rs`, jouée seulement sur la base HDS). Tables `cab_psy_note`, `cab_psy_bilan`, `cab_psy_piece`, `cab_psy_acces`, `cab_soc_note`, `cab_soc_piece`, `cab_soc_acces`. Textes chiffrés par l'application (clés « psy » et « social » distinctes), ajout seul (corriger = ajouter une version qui remplace), RLS stricte (sans établissement posé, rien n'est visible), élèves désignés par une référence opaque (aucune clé étrangère vers la base principale), journal d'accès par cabinet. Rejouée deux fois en PG16 ; ajout seul vérifié.
- **La porte existe déjà** (SO1) : le niveau 2 ne s'active qu'avec une référence d'hébergement HDS et l'attestation du DPO.

## Pas encore codé (dépend de l'hébergement HDS)
Connexion au service et à la base du cabinet (pool séparé, clés « psy » et « social »), droits `suivi.cabinet_psy.*` et `suivi.cabinet_social.*`, routes et écrans de saisie et de lecture, pièces, transfert ou destruction des notes héritées (SOC-183), journal `cab_*_acces` lu par le titulaire du cercle. Ces droits ne sont volontairement pas créés tant que rien ne les sert.
