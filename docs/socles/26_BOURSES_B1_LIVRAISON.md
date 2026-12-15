# Socle 26, lot B1 : lecture par la famille et motif codé (livraison)

**Serveur** : `GET /moi/bourses` (parent avec autorité parentale ou payeur actif, ou élève majeur ; jamais un autre foyer ; dossiers annulés non montrés ; une seule requête). Le refus et l'annulation acceptent un `motif_code` parmi huit valeurs ; la famille lit le libellé, jamais le texte libre. Montant annuel réparti en trois versements trimestriels (le reliquat de centimes au premier). Migration 2611.

**Web** : `/web/mes-bourses` (lecture seule), lien depuis la page « Factures ». Pas d'entrée de menu propre, pour ne pas toucher aux listes de navigation partagées.

**Pas fait (à faire ensuite)** : notification de décision (branchement sur le registre de notifications), pièces justificatives (socle 7), écrans du personnel (saisie, instruction, accord), mobile Android et iOS (à empiler après la PR 364 qui ajoute le module Finances et les fichiers de contrat mobile).

**Vérifié** : compilation d'ent-db et ent-api, tests unitaires de présentation et de répartition en trimestres. Les tests de base (`tests_bourses_b0`, `tests_bourses_b1`) n'ont pas pu être lancés dans ce poste (pas de PostgreSQL) : ils tournent en CI.
