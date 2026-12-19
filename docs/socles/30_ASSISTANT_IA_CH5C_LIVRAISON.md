# Socle 30 — CH5c : panneau web de l'assistant (livraison)

Fiche : `conceptions/LOTS_IA_FICHES_CODE.md`, § CH5c. Web seulement (aucune route, aucune migration).

| Écran | Adresse | Droit | Contenu |
|---|---|---|---|
| Panneau latéral | toutes les pages de la coquille | `ia.utiliser` | bouton « Assistant » (clavier, `aria-expanded`, Échap ferme et rend le focus) ; mention « assistant automatique » permanente ; reformulation rapide ; cinq dernières conversations avec leur échéance d'effacement ; liens vers les écrans complets. Rien n'est chargé tant qu'il est fermé. |
| Journal de l'assistant | `/web/assistant/journal` | `ia.journal.lire` | demandes récentes (date, profil, fonction, mode, décision, mesure), pagination « Charger la suite » ; synthèse des retours utile / pas utile par fonction. Aucun contenu, aucune identité de l'auteur. |

Déjà dans la PR 566 et réutilisés : conversations, historique, préférences, formation, quota (`/web/assistant/conversations`), brouillons (`/web/assistant/brouillons/:id`), préparer un message, documents, incidents, réglages.

- Règles tenues : texte du modèle rendu en texte (jamais de HTML), rien dans `localStorage`, aucune règle métier côté web, droits affichés d'après le moteur et recontrôlés par le serveur (403 affiché par `ErreurChargement`).
- Client : `ia_journal`, `ia_retours_synthese` dans `ent-web-api/src/ia.rs`.
- Tests : modèle d'écran (`modele.rs`, libellés, pagination, part utile, liens selon droits) ; suite `ent-web-app` verte (1272).
- **Non fait (hors de cette PR)** : la réponse du modèle dans une conversation (le serveur n'enregistre que le message de la personne, voir `conversation_ajouter`), le retour utile / pas utile sur une réponse (la réponse de tâche ne renvoie pas l'identifiant du journal), axe-core et test navigateur du panneau (CH5c demande `tests-navigateur`), vérification wasm32 (cible absente de ce poste).
