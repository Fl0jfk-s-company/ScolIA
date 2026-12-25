# Socle 34 santé, lot SW1 « écrans des mouvements de l'infirmerie » : livraison

**Date :** 2026-12-05. **Branche :** `claude/sante-web`. **Statut :** implémenté, testé en local (clippy ssr, tests natifs du modèle) ; **pas prêt pilote** : aucun parcours navigateur contre le vrai backend, wasm clippy vérifié en CI seulement.
**Conception de référence :** `34_SANTE_S2A_LIVRAISON.md` (routes et règles), `docs/FRONTEND_LEPTOS.md` (conventions).

## Ce qui est livré

Page `/web/sante/mouvements` (module `sante_mouvements`, style `smv-*`), entrée de menu « Envois à l'infirmerie » pour qui a `sante.envoyer`, `sante.registre.saisir` ou `sante.mouvements.lire` :

| Acteur | Écran |
|---|---|
| Tous | État de l'infirmerie (ouverte, fermée par fermeture ou sans soignant) avec la consigne du serveur. |
| Professeur, vie scolaire (`sante.envoyer`) | Envoi d'un élève (recherche, case « urgent ») ; « mes envois du jour » : en route, retour en classe, pris en charge, jamais arrivé. Aucun motif demandé ni affiché. |
| Infirmerie (`sante.registre.saisir`) | File : en route (bouton « il est arrivé », option confidentielle), présents (repos 5 à 120 min, issue, numéro de secours appelé), premiers secours à valider ; arrivée d'un élève venu seul (contexte, confidentiel). |
| Vie scolaire, direction (`sante.mouvements.lire`) | Présents, en route, à rechercher (sans lieu, sans motif, mouvements confidentiels exclus par le serveur). |

Le client (`ent-web-api/src/sante_mouvements.rs`) lit la forme JSON des types d'`ent-db` (qui ne sont pas dans `ent-types`) ; routes serveur inchangées. Logique pure testée dans `modele.rs` (bornes du repos, secours exigeant le numéro, libellés, détail sans motif ni soin).

## Reste à faire (non livré)

Registre et export CSV, corrections (R-S9), fermetures de l'infirmerie, remise à la famille (S2b), PAI v2, protocoles, inaptitudes d'EPS, consignes alimentaires, journal d'accès au module, activation du module (N-0 à N-1). Heures déclarées en saisie différée non proposées (heure de saisie seulement).

## À confirmer

1. L'écran de l'infirmerie ne propose pas les issues de remise à la famille (domicile, transport, internat) : elles relèvent du lot S2b.
2. Parcours navigateur et axe-core à faire avec le labo.
