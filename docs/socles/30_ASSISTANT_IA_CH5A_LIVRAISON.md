# Socle 30, lot CH5a : conversations, préférences, formation (serveur)

**Statut : implémenté, non validé en CI au moment de l'écriture.** Basé sur la branche de la PR 628 (CH1b, CH2, CH3b, CH4a/b), dont il dépend.

## Livré
- **2606** `ent_ia_conversation`, `ent_ia_message` : propriétaire seul (filtre du dépôt + RLS d'établissement), titre et messages **scellés**, effacement à `effacer_apres` (création + conservation de l'établissement, 0 à 30 jours), cascade des messages.
- **2607** `ent_ia_preference` (ton, longueur : typées, aucune mémoire de faits, R-CH9) et `ent_ia_formation` (art. 4 du règlement européen sur l'IA).
- `ent-db/src/ia_conversations.rs` : créer (élève dans la portée `ElevesLire`, sinon « inconnu »), lister, lire (relue en base), poser une question, effacer, purge des échues, préférences, formation. Coupe-circuit, droit `ia.utiliser` et ouverture du profil vérifiés à chaque appel (refus neutre).
- Routes : `POST/GET /ia/conversations`, `GET/DELETE /ia/conversations/{id}`, `POST /ia/conversations/{id}/messages` (corps `{question}` seul, `deny_unknown_fields` : **l'historique n'est jamais reçu du client**, T15), `GET/PUT /ia/preferences`, `GET /ia/formation`, `POST /ia/formation/suivie`. Contrôle d'origine sur les écritures, `Cache-Control: no-store`, mention « assistant automatique » portée par la réponse (R-CH19).
- Réponses **déterministes** : le copilote du personnel (droits D-017, journal sans contenu, plafonds de lignes). Aucun modèle.

## Choix et écarts
- Effacement **à l'accès** (lecture filtrée sur l'échéance + suppression des échues) plutôt qu'une tâche planifiée : réapplique les échéances après une restauration sans dépendre d'un planificateur. `ia_conversation_purger_echues` est disponible pour une tâche planifiée.
- Non fait dans ce lot : états de précision, pièces éphémères, raccourcis, sources affichées (CH6a), incidents d'accès (CH5b), panneau web (CH5c), quotas (CH11).
- Une famille n'a pas l'assistant (CH12) : refus neutre.
- Tests : 5 unitaires purs, 6 scénarios labo (`tests_ia_ch5a`). La compilation locale de la suite `ent-db` dépasse la mémoire du poste : la CI fait foi.
