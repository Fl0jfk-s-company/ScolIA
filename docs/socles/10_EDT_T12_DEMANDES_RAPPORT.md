# Socle 10 — lot T12 (partie : demandes et abonnements) — rapport de code

Empilé sur T9 (branche `claude/project-thread-75i3xb`). Écrans Leptos 0.8 des routes de T13 (demandes) et T9 (abonnements iCal).
**Niveau : implémenté ; modèles d'écran testés en natif ; compile en SSR et en WebAssembly, clippy `-D warnings` propre ; non rendu contre le vrai backend, pas de test navigateur (clavier, 375 px, axe-core) ; non validé par Florian ; pas prêt pilote.**

| Écran | Route web | Droit (menu) | Contenu |
|---|---|---|---|
| Mes demandes d'EDT | `/web/edt/demandes` | `edt.demande_faire` | état de chaque demande en toutes lettres, retirer, accepter ou refuser un échange proposé par un collègue ; les échanges à traiter passent en premier |
| Demandes des professeurs | `/web/edt/demandes/file` | `edt.demande_traiter` | file de l'adjoint : accepter en un geste, refuser avec motif obligatoire ; si un conflit empêche l'application, la demande reste en attente et les conflits sont listés en français ; interrupteur d'auto-acceptation des changements de salle sans conflit (écriture refusée par le serveur hors direction) |
| EDT dans mon agenda | `/web/edt/abonnements` | `edt.abonner` ; les familles et élèves y arrivent par un lien depuis « Changements d'EDT » | créer un lien (affiché une seule fois), liste des abonnements (jamais le jeton), révoquer ; un responsable choisit l'enfant concerné (l'abonnement vise toujours un élève) ; rappel qu'un agenda ne remplace pas les notifications |

Conventions respectées : un module par domaine sans dépendance entre modules, `modele.rs` pur testé en natif (6 tests + 1), écritures par `Ecriture`/`RetourEcriture`, pas de `style=` en ligne, pas de `inner_html`, jeton jamais stocké (le lien vit dans un signal le temps de l'affichage), aucune règle métier côté client, `cargo fmt` limité aux crates web.

**Limites** : le **dépôt** d'une demande (choisir une séance, un jour, une salle, un collègue) n'a ni écran ni appel client : la route `POST` existe, mais aucun professeur ne peut déposer depuis le web, donc « Mes demandes d'EDT » reste vide en usage réel tant que ce geste n'est pas livré. Il part de l'emploi du temps (T12a), qui n'expose pas encore les identifiants de séance du socle 10 ; aucun test contre le vrai backend ni navigateur ; pas de pagination (500 demandes au plus côté serveur) ; la liste de la file n'a pas de filtre d'état ; types propres à ces routes dans `ent-web-api` (comme `SalleApi`), à rapatrier dans `ent-types`.
