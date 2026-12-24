# Socle 49 (paie) — livraison : routes et écrans des lots RH2c, RH8, RH9, RH17b/c, RH23 à RH26 (2026-12-17)

**Contenu.** Reprise sur ENT des PR 519 (RH2c, RH8, RH9, RH23, RH24, RH25, RH26 : migrations, dépôts `ent-db`, droits, DTO) et 498 (DSN : persistance, adaptateur bulletins vers DSN) restées « dirty », plus les routes HTTP et trois écrans web.

**Fusion.**
- Migrations : 2983 (RH2c), 3061 (RH23), 3062 (RH24), 3063 (RH25), **3064** (RH8, renumérotée : 3060 était prise par RH16), 3065 (RH26), 2997 (DSN) ; toutes **en fin de tableau** (règle 38).
- Le journal RH : les migrations reprises redéfinissaient la contrainte des gestes par une liste complète, ce qui aurait écrasé les gestes ajoutés par RH12c à RH19c (3067 à 3074). Elles appellent maintenant `ent_rh_journal_autoriser(...)` (union, fonction de 2987).
- Crate `ent-paie-maintien` (PR 498) **non reprise** : doublon du maintien de salaire RH13a déjà sur ENT (`ent-paie::absences`).
- Droits : `paie.dsn.generer` et `paie.dsn.deposer` (aucun par défaut), plus ceux de la PR 519.

**Routes (`ent-api`, aucune règle de rôle codée en dur, `Cache-Control: no-store`).** `paie_dsn` (4), `paie_rh2c` (14), `paie_rh23` (7), `paie_rh24` (18), `paie_rh25` (6), `paie_rh26` (8), `paie_rh8` (16), `paie_rh9` (3).

**Écrans web.** `/web/paie/dsn`, `/web/rh/recrutement` (postes, DPAE à attester, registre unique), `/web/rh/entretiens` (échéances d'entretien). Droits du moteur : `rh.recruter`, `rh.entretiens.gerer`, `paie.dsn.generer` ou `paie.dsn.deposer`.

**Vérifié en local.** `cargo check` ent-db, ent-dsn, ent-types, ent-auth, ent-api, ent-web-app ; tests ent-auth (72), ent-dsn (38), tests d'écran ent-web-app (36 ciblés). **Non exécuté en local** : la compilation des tests d'`ent-db` avec la feature `labo` dépasse la mémoire de la machine ; la CI fait foi.

**Hors lot.**
- Écrans web de RH9, RH23 à RH26, des formations et des états payeurs ; routes sans écran.
- Mobile (RH-M1) : aucun écran.
- Lien d'embauche à jeton (`rh_utiliser_lien_embauche_a`) : pas de route publique tant que la limitation de débit n'est pas décidée.
- Tests de routes dédiés : les règles sont testées dans `ent-db` (`tests_paie_*`).
- Valeurs réglementaires : inchangées, [NV] conservés.
