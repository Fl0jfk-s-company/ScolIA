# Socle 11, MB4 : les applis signent toutes leurs requêtes (30 décembre 2026)

- Chaque appareil a deux clés non exportables : la clé de présence (biométrie ou code à chaque usage, gestes ★ et
  enrôlement) et la clé courante (sans invite), déposée à l'enrôlement (`cle_courante`, migration 2232).
- Android et iOS signent désormais toute requête authentifiée, envois de fichiers compris, et déclarent `verrou_configure`.
- Le serveur accepte la clé courante uniquement pour les signatures `p=0` ; une écriture `/auth/*` signée n'exige pas
  d'`Idempotency-Key`.
- **L'exigence reste éteinte** (`ENT_MOBILE_SESSION_LIEE`). Avant de l'activer : essai sur de vrais appareils Android et
  iOS (Keystore, Secure Enclave), puisque rien ne peut les exercer en intégration continue.
