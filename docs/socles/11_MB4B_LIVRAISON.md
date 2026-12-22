# Socle 11 — lot MB4b « Appareils mobiles » : livraison

Conception : `11_APPLICATIONS_MOBILES.md` §5.2 et §8.4 (appareil lié à la session, révocation), R-MO48, MEN-03. Statut : **implémenté et testé** (4 tests HTTP sur Postgres, tests RLS et registre à jour) ; **aucun effet sur les routes existantes** : la signature n'est pas encore exigée sur les écritures (MB4c). Pas prêt pilote.

## Fait
- **Migration 2221** `ent_mob_appareil` : clé publique P-256 (base64url, 87 caractères, contrainte), nom (1 à 80), plateforme (`android` | `ios`), session d'origine (`SET NULL`), dates de création, de dernière vue et de révocation, motif de révocation fermé (`personne`, `perdu`, `direction`, `remplace`, `session_revoquee`, `acces_ferme`, `restauration`). Une clé n'est active qu'une fois par établissement (index unique partiel). RLS forcée, inscrite au registre des données (identité et accès, personnelle, purge neutralisante). La ligne n'est jamais effacée.
- **Service** `ent-db/src/mobile_appareil.rs` : enrôlement (la même session remplace son appareil précédent, motif `remplace` ; 10 appareils actifs au plus par personne), liste, clé de la session, révocation qui révoque aussi la session de l'appareil dans la même transaction. L'horloge est un paramètre.
- **Routes** `ent-api/src/mobile_appareils.rs` :
  - `POST /mobile/appareils` : enrôle la clé de l'appareil. La requête doit porter `X-ScolIA-Signature` **signée par la clé présentée** (preuve de possession, module MB4a, présence non exigée). Réponses : `201`, `400 champ.invalide`, `403 appareil.non_lie` (signature absente, périmée, d'une autre clé, corps modifié), `409 objet.conflit` (clé déjà active), `422 regle.non_respectee` (plafond).
  - `GET /mobile/appareils` : « Mes appareils » (actifs d'abord, 50 au plus), l'appareil de la session est marqué `courant`. La clé publique ne ressort jamais.
  - `DELETE /mobile/appareils/{id}` : la personne révoque l'un de **ses** appareils ; inconnu, d'une autre personne ou déjà révoqué : même `404`.
- Enrôlement ouvert à toute session authentifiée, web comprise : depuis MB0, une session n'est « mobile » qu'après passkey, or l'enrôlement de la clé peut précéder ce passage. La durée longue reste réservée aux sessions passkey (MB4c y ajoutera la clé d'appareil).

## Tests
`cargo test -p ent-api --features labo --lib mb4b` (Postgres local) : enrôlement, liste et révocation (session de l'appareil révoquée, motif et date conservés) ; preuve de possession (sans signature, mauvaise clé, instant périmé, corps modifié) ; nom, plateforme, conflit de clé, cloisonnement entre comptes ; une session = un appareil et plafond de 10. Plus les tests de registre, de RLS (+1 table) et d'ordre des migrations (règle 38), et l'inventaire des routes (`separation`).

## Suite
MB4c : exiger la signature sur les écritures et lots des applis, `presence.requise` sur les gestes ★, durée mobile conditionnée à la passkey et à l'appareil, révocation par la direction, clients (Keystore, Secure Enclave) et écran « Mes appareils ».

## MB4c — clients (2026-12-19)
Android (`SignataireKeystore`, ECDSA P-256 non exportable, `BiometricPrompt` + `CryptoObject` à chaque signature) et iOS (`SignataireSecureEnclave`, `.userPresence`) signent les gestes ★ (`X-ScolIA-Signature`, `p=1`) et l'enrôlement (`POST /mobile/appareils`, au mieux après chaque connexion). La clé est créée une fois ; le serveur la rattache à la nouvelle session de la même personne (une clé active d'une autre personne reste en conflit). Tests : `SignatureAppareilTest` (Kotlin, vert), `SignatureAppareilTests` (Swift, **non lancés ici**, pas de toolchain), test d'intégration `mb4b_refus_de_saisie_et_cle_deja_prise` mis à jour. Les écrans Keystore / Secure Enclave ne sont **pas compilés ni essayés sur appareil** : à valider sur un téléphone réel.

### Contre-relecture du 2026-12-22 (PA-01 à PA-03)
- PA-01 : en production (ou `ENT_MOBILE_SIGNATURE=exiger`), la clé liée à une session ne se remplace pas ; une clé nouvelle n'est acceptée que dans les 15 minutes suivant une connexion par passkey. Une clé déjà active de la même personne est rattachée (la signature prouve la possession).
- PA-02 : IBAN fournisseur et salarié, bon à payer et avoirs ajoutés aux gestes ★ (serveur, Android, iOS).
- PA-03 : anti-rejeu sur la requête signée (session, instant, empreinte du message), plus sur le texte de l'en-tête.
- Limites : la clé est unique par application, donc un second compte sur le même téléphone est refusé (`objet.conflit`) ; la déconnexion ne révoque pas la ligne d'appareil (plafond de 10).
