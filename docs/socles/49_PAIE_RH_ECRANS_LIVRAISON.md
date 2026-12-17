# Socle 49 (paie) — livraison : écrans web RH9 et RH23 à RH26, mobile « Mon service » (RH-M1), lien d'embauche public (2026-12-17)

**Contenu.** Les écrans qui manquaient au-dessus des routes de la PR 627 (RH2c, RH8, RH9, RH17, RH23 à RH26), le mobile « Mon service » et la route publique du lien d'embauche. Une seule PR, en trois blocs : web, mobile, serveur.

## Web (Leptos, `web/crates/ent-web-app/src/modules/`)

| Page | Module | Droit (affichage ; le serveur reste l'autorité) | Contenu |
|---|---|---|---|
| `/web/rh/rapports` (RH9) | `rh_rapports` | `rh.rapports` | effectifs par type de contrat, seuils d'obligation (« atteint » ou non, jamais l'écart), entrées et sorties, masse salariale prévue par mois, comparaison de rémunérations (lecture journalisée, demandée par un bouton). **Tout effectif masqué par le serveur reste masqué** (R-RH25) : l'écran n'affiche jamais un nombre qu'il a reçu en `masque`. |
| `/web/rh/regimes` (RH23) | `rh_regimes` | `rh.regime.lire` ou `rh.regime.confirmer` | engagements à examiner (sans régime, à confirmer), proposer le régime (déduit par le serveur, aucun champ juridique envoyé), confirmer le régime proposé, effectifs par régime. |
| `/web/rh/mes-engagements` (RH23) | `rh_regimes` | tout le personnel | mes engagements et qui me paie, **sans aucun montant**. |
| `/web/rh/etats-payeurs` (RH24) | `rh_etats_payeurs` | `rh.etats.exporter` ; `rh.etat.arreter` ; `rh.payeur.parametrer` | payeurs externes (déclarer), état du mois (préparer, contrôler, arrêter, remettre, accuser, rectificatif), états en retard, contestations (répondre). Gestes proposés selon l'état seulement ; ScolIA **prépare**, une personne **remet**. |
| `/web/rh/mon-etat-service` (RH24) | `rh_etats_payeurs` | tout le personnel | mon état de service du mois et contestation d'une ligne tant que l'état n'est pas arrêté. |
| `/web/rh/contrats-publics` (RH25) | `rh_contrats_publics` | `rh.public.gerer` | caps des six ans proches, suivi AED, AESH, PEC et vacataires, service annuel et crédit de formation, proposition de CDI, bilan de sortie du PEC, accompagnement AESH (nombre d'élèves et heures, **sans nommer d'élève ni donnée médicale**). |
| `/web/rh/collectivite` (RH26) | `rh_collectivite` | `rh.collectivite.gerer` | habilitations expirées ou proches, EPI à renouveler, accidents de service à transmettre (le fait seulement), export mensuel des absences au format texte. Aucune paie. |

- Client : `ent-web-api/src/paie_rh_collectif.rs` (32 méthodes), types d'`ent-types::paie_rh`. Aucune règle de rôle côté web.
- Droits du moteur : 8 nouveaux prédicats dans `DroitsMoteur`, entrées de menu correspondantes ; deux entrées « tout le personnel » (Mes engagements, Mon état de service).
- Logique pure (`modele.rs` de chaque module, `noyau/phrases_rh.rs`) testée en natif ; mêmes conventions que `rh_entretiens`.

## Mobile (Android et iOS) : « Mon service » (RH-M1)

Section de « Mon compte » (personnel seulement, rien affiché sans dossier RH) : **mes compteurs** (congés, heures annualisées ; `GET /rh/compteurs/moi`), **mes engagements et qui me paie** (`GET /rh/moi/engagements`), **mon état de service du mois** (`GET /rh/moi/etat-service`) avec contestation d'une ligne (`POST /rh/etats/{id}/contestations`, clé d'idempotence rejouée si l'issue est incertaine). Jamais de montant, jamais de cache hors ligne.
- Android : `PaieMonService.kt` (cœur), `MonServiceRh.kt` (Compose). iOS : `PaieMonService.swift`, `MonServiceRh.swift`.
- Contrat : fixtures `contrat/mobile/paie_mon_service/`, liste blanche `contrat/mobile/routes.d/paie_mon_service.txt`, test `ent-types::paie_rh::mon_service_mobile`, tests `PaieMonServiceTest` (Kotlin, 6 tests) et `PaieMonServiceTests` (Swift).

## Serveur : lien d'embauche public

`POST /rh/embauche/ouvrir` (corps `{ "jeton": … }`), **sans session**. Consomme le lien nominatif à usage unique (jeton `établissement.secret`, empreinte seule en base) et rend les **pièces à fournir** pour le contrat du salarié (`EmbaucheOuvertDto` : type de contrat, pièces attendues, natures déjà au dossier, manquantes). Jamais de nom, d'identifiant de salarié ni de rémunération.
- Même 404 pour tout refus (mal formé, inconnu, expiré, rejoué, contrat introuvable) ; en cas d'échec avant lecture du dossier le lien **n'est pas consommé** (une seule transaction, `rh_ouvrir_lien_embauche_public`).
- Jeton dans le **corps**, jamais dans l'adresse (pas de trace dans les journaux d'accès). Réponses `no-store` et `noindex`.
- Limitation de débit (`anti_abus::regle`, règle `EMBAUCHE_OUVRIR`) : 20 requêtes par 15 min et par IP, 10 par 15 min et par jeton (variables `ENT_RATE_EMBAUCHE_OUVRIR_IP` et `_ID`). Route déclarée dans `PUBLIQUES` de la matrice de séparation.
- Refactorisation sans changement de comportement : `rh_utiliser_lien_embauche_a` partage `lire_jeton` et `consommer_lien` avec la nouvelle méthode ; `attendues`, `type_du_contrat` et `dossier` (RH1b) passent en `pub(crate)`.

## Niveau atteint et vérifications

- Implémenté : web, mobile, route publique.
- Testé en local : `cargo check` et Clippy `-D warnings` du frontend (SSR) ; 1 228 tests natifs `ent-web-app` ; `cargo check` d'`ent-db`, `ent-api` (y compris `--tests`) ; `ent-types` (`mon_service_mobile`) ; Kotlin `:core:test` des tests de ce module ; formatage des nouveaux fichiers.
- **Non exécuté en local** : le test `lien_d_embauche_public` d'`ent-db` (base PostgreSQL de labo ; la compilation des tests `labo` dépasse la mémoire de la machine) ; les écrans Compose (`:app` exige le SDK Android) ; tout le code Swift (pas de chaîne Swift ici). La CI fait foi.
- Pas encore essayé dans un navigateur ni sur un appareil (clavier, 375 px, axe-core, lecteur d'écran à faire avant « validé »).

## Hors lot

- **Page publique du lien d'embauche** (côté web, sans session) : seule la route existe ; la page qui lit le jeton dans l'adresse et appelle la route reste à concevoir (l'usage unique impose de choisir où se trouve le jeton, hors journaux d'accès).
- **Dépôt des pièces par la personne embauchée** : le lien ouvre la liste, il n'autorise pas de dépôt (RH1b, document du socle 7).
- **Mobile : poser un congé** (relève des absences des personnels, socle 15) et **arrêté sur mobile avec biométrie** (tâche de gestion, reste sur le web, D-003 ; la ré-authentification passkey de l'arrêté est déjà notée hors lot dans RH4).
- RH19a et validation de date DSN : autre fil.
- Création et suivi de formations (RH8), saisie de lignes d'état à la main (`POST /rh/etats/{id}/lignes`), déclaration d'habilitations, d'EPI et d'accidents, déclaration d'un suivi public et affectation d'un AESH : routes existantes, formulaires non écrits (les écrans livrés couvrent le suivi et les échéances).
- Valeurs réglementaires : inchangées, [NV] conservés.

## Limites connues (contre-revue)

- **Lien d'embauche à usage unique** : l'ouverture consomme le lien ; si la réponse se perd ou si la page est rechargée, la personne reçoit « lien invalide » et la RH doit en émettre un autre. Un lien valide refusé faute de contrat à venir n'est pas distinguable, côté personne, d'un lien invalide, et rien n'est journalisé dans ce cas (transaction annulée). À concevoir avec la page publique : jeton de consultation rejouable sur une courte fenêtre, et signal à la RH.
- **Lignes sans identité** (régimes à examiner, contrats publics, collectivité) : les DTO ne portent que des identifiants, jamais affichés ; les lignes n'indiquent que la nature, le cadre ou la date. Il faut que le serveur expose un libellé (nom ou matricule, sous le droit de lecture RH) avant d'afficher les agents.
- **Export collectivité** : l'écran ne lit l'export que sur geste (lecture journalisée) et n'affiche que le nombre de lignes ; le CSV (colonne agent = identifiant) n'est pas montré. Le téléchargement avec matricule reste à faire.
- Mobile : un modèle `LigneEtatService` décode encore `engagement_id`, inutilisé ; une date impossible (31 février) s'affiche brute en Kotlin et normalisée en Swift. Sans effet fonctionnel.
