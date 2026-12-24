# Socle 34 santé, lot SW2 « registre et fermetures de l'infirmerie » : livraison

**Date :** 2026-12-05. **Branche :** `claude/sante-registre`. **Statut :** implémenté, testé en local (clippy ssr, tests natifs du modèle) ; **pas prêt pilote** : pas de parcours navigateur contre le vrai backend, wasm clippy vérifié en CI seulement.
**Conception de référence :** `34_SANTE_S2A_LIVRAISON.md` (routes et règles), `docs/FRONTEND_LEPTOS.md`.

## Ce qui est livré

Page `/web/sante/registre` (module `sante_registre`, style `srg-*`), entrée « Registre de l'infirmerie » pour `sante.registre.lire` ou la déclaration d'une fermeture (`sante.registre.saisir` ou `sante.cercle.gerer`) :

- **Fermetures** : état ouverte/fermée, fermeture en cours (motif, période) avec réouverture confirmée (une seule fois), fermetures à venir, déclaration (motif, dernier jour facultatif = fin de journée à l'heure de Paris).
- **Registre** : période (sept jours par défaut, un an au plus), une ligne par mouvement : élève, heure, origine, mesures de premiers secours (codes en libellés), issue et numéro appelé, badges urgent / confidentiel / à valider / annulé / corrections. Ni motif ni soin.

Routes serveur inchangées ; client `ent-web-api/src/sante_registre.rs` (forme JSON des types d'`ent-db`). Logique pure testée dans `modele.rs`.

## Reste à faire

Export CSV d'inspection (route serveur existante, pas d'écran de téléchargement), saisie des corrections (R-S9), filtre par élève, fermetures futures datées (début), remise à la famille (S2b), PAI v2, protocoles, inaptitudes d'EPS, consignes alimentaires, journal d'accès et activation du module.

## À confirmer

1. La fermeture commence toujours maintenant (le serveur accepte un début jusqu'à une heure en arrière ou futur) ; la planification d'une fermeture future est à ajouter si la direction la demande.
2. Les types `MouvementSante` (SW1) et `LigneRegistre` (SW2) décrivent le même JSON : à fusionner quand les deux lots seront dans ENT.
