# Socle 11, lot MB7 — baux hors ligne, purge à distance, téléphone perdu

Réf. `11_MOBILE.md` §12 et §21.6/21.7 (MOB-175 à MOB-189, MOB-196 à MOB-199). Comble les manques « 11/MB7 » et une partie
de « 11/MB14 » de la vérification du 29-12.

## Livré
- **Serveur** (migrations 2224 à 2226) : `POST /mobile/baux` (le serveur fixe la fin : plafond du profil, raccourci ou
  interdit par l'établissement), `GET /mobile/baux`, `POST /mobile/baux/{id}/rendu`, `GET /mobile/purges`,
  `POST /mobile/purges/{id}/confirmation`, `POST /mobile/appareils/{id}/perdu`, parc : `GET /mobile/parc`,
  `POST /mobile/parc/appareils/{id}/perdu`, `POST /mobile/parc/personnes/{id}/purge`, `GET|PUT /mobile/parc/profils`.
  Nouveau droit `mobile.parc.gerer` (administration, direction).
- **Web** : « Mes téléphones » dans la page Sécurité (tout compte) ; `/web/securite/telephones` (parc, effacement,
  durées par donnée).
- **Android et iOS** : bail demandé avant toute mise en cache (une donnée interdite n'est pas gardée), ordres d'effacement
  exécutés à chaque reprise puis confirmés, section « Sur ce téléphone » (données, fin, gestes non envoyés, tout effacer).

## Choix (à corriger si besoin)
- Profils et plafonds : `ent-db/src/mobile_bail.rs::PROFILS` (§12.2 de la conception, plus un profil `lecture` de 24 h pour
  le reste). Le plafond d'un établissement ne fait que raccourcir.
- Un ordre d'effacement efface **aussi** les gestes non envoyés : la direction ne l'ordonne qu'en cas de perte ou de risque.
- Déclarer un appareil perdu le révoque et ferme sa session : le téléphone perd l'accès au premier contact (401).

## Non livré (reste du lot)
- Chiffrement par bail avec clé d'appareil (§12.3) : les fichiers gardent le chiffrement existant de l'appli.
- File commune d'opérations différées (§12.4, MB8) : les journaux existants (appel, retenue, voyage, nuit) restent.
- Compte rendu d'incident pré-rempli pour le DPO (MOB-199), journal « mobile » au DPO, `426` pour version trop ancienne.
