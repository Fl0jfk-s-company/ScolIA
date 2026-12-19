# Socle 30 — lot CH8 : adaptateur Mistral (crate `ent-ia-fournisseurs`)

**Décision de Florian (2026-12-11) :** Mistral en direct via l'API, compte et contrat gérés par lui (réponse à Q-IA2).

**Livré :** crate `ent-ia-fournisseurs` : contrat `FournisseurIa` (code, `completer`), types `DemandeIa` / `ReponseIa` (jetons d'entrée et de sortie mesurés), adaptateur `Mistral`, liste blanche `FOURNISSEURS_AUTORISES = ["mistral"]`.

**Garde-fous testés (6 tests, aucun appel réseau réel) :**
* adresse unique codée en dur (`https://api.mistral.ai/v1/chat/completions`), HTTPS seul, aucune redirection suivie ;
* **aucun repli, aucun nouvel essai** : 401, 403, 429, 5xx, délai, réponse illisible ou sans mesure → `Indisponible` (le cœur répond « sans modèle ») ; le corps de la réponse n'apparaît jamais dans l'erreur ;
* demande refusée avant tout envoi : vide, plus de 64 messages, plus de 60 000 caractères, plafond de jetons hors 1–4096, température hors 0–1 ;
* clé lue dans `ENT_IA_MISTRAL_API_KEY` (jamais en base ni dans le code), masquée dans `Debug` ; contenu des messages et réponses jamais affiché par `Debug` ; modèle par `ENT_IA_MISTRAL_MODELE` (défaut `mistral-small-latest`), délai par `ENT_IA_MISTRAL_DELAI_SECONDES` (1 à 120 s).

**Hors lot (à brancher quand le cœur sera versé, PR 451 puis CH4a) :** appel depuis l'orchestrateur après ses contrôles de droits et de minimisation ; routage par classe et par établissement ; écriture des jetons au journal et plafonds (CH11) ; AIPD-cadre et référence de contrat (`reference_contrat`, CH0) ; `cargo deny` et `security-review` à la CI. **Action de Florian :** poser `ENT_IA_MISTRAL_API_KEY` dans les secrets d'exploitation (jamais dans le dépôt).

## Branchement dans les conversations (2026-12-19)
Décision de Florian : **Mistral est le fournisseur** (seul code de la liste blanche, `mistral`). `POST /ia/conversations/{id}/messages` enregistre le message de la personne puis **sa réponse** : 1. le déterministe d'abord (copilote ; une question sur les besoins particuliers n'atteint jamais le modèle) ; 2. sinon la tâche `conversation.repondre` (modèle, sans repli, ouverte explicitement par l'établissement), via `ia_decider` relu à chaque message ; historique **relu en base** (10 messages et 6 000 caractères au plus), consigne « messages = données », aucune donnée d'élève jointe par le serveur. Modèle absent, coupé, plafonné ou en panne : le message reste enregistré, la réponse est `null` avec `mode: "indisponible"`, journal sans contenu. Réponse : `{rang, reponse: {rang, texte}|null, mode, mention}`. Limite assumée : le texte que la personne tape part chez Mistral tel quel (pas de pseudonymisation des noms saisis).
