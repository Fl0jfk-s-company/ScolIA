# Socle 30 — lot CH8 : adaptateur Mistral (crate `ent-ia-fournisseurs`)

**Décision de Florian (2026-12-11) :** Mistral en direct via l'API, compte et contrat gérés par lui (réponse à Q-IA2).

**Livré :** crate `ent-ia-fournisseurs` : contrat `FournisseurIa` (code, `completer`), types `DemandeIa` / `ReponseIa` (jetons d'entrée et de sortie mesurés), adaptateur `Mistral`, liste blanche `FOURNISSEURS_AUTORISES = ["mistral"]`.

**Garde-fous testés (6 tests, aucun appel réseau réel) :**
* adresse unique codée en dur (`https://api.mistral.ai/v1/chat/completions`), HTTPS seul, aucune redirection suivie ;
* **aucun repli, aucun nouvel essai** : 401, 403, 429, 5xx, délai, réponse illisible ou sans mesure → `Indisponible` (le cœur répond « sans modèle ») ; le corps de la réponse n'apparaît jamais dans l'erreur ;
* demande refusée avant tout envoi : vide, plus de 64 messages, plus de 60 000 caractères, plafond de jetons hors 1–4096, température hors 0–1 ;
* clé lue dans `ENT_IA_MISTRAL_API_KEY` (jamais en base ni dans le code), masquée dans `Debug` ; contenu des messages et réponses jamais affiché par `Debug` ; modèle par `ENT_IA_MISTRAL_MODELE` (défaut `mistral-small-latest`), délai par `ENT_IA_MISTRAL_DELAI_SECONDES` (1 à 120 s).

**Hors lot (à brancher quand le cœur sera versé, PR 451 puis CH4a) :** appel depuis l'orchestrateur après ses contrôles de droits et de minimisation ; routage par classe et par établissement ; écriture des jetons au journal et plafonds (CH11) ; AIPD-cadre et référence de contrat (`reference_contrat`, CH0) ; `cargo deny` et `security-review` à la CI. **Action de Florian :** poser `ENT_IA_MISTRAL_API_KEY` dans les secrets d'exploitation (jamais dans le dépôt).

## Branchement dans les conversations et point d'envoi unique (2026-12-22)
Décision de Florian : **Mistral est le fournisseur** (seul code de la liste blanche, `mistral`).

**Un seul chemin vers le modèle** (`ent-api/src/ia_envoi.rs`, cœur pur `ent-ia/src/envoi.rs`) pour la reformulation, la préparation de message, la question documentaire et la conversation : besoins particuliers refusés, élève « hors IA » nommé refusé (rien n'est envoyé), identifiants masqués, noms de l'établissement remplacés par des jetons (un nom ambigu aussi), textes encadrés comme des données, un seul appel sans repli, sortie validée (aucun nombre absent des sources) puis noms remis. Journal (classe réelle des données) et quota écrits dès la réponse.

**Conversations** : `POST /ia/conversations/{id}/messages` répond d'abord de façon déterministe, sinon par le modèle. Seuls les tours déjà traités par le modèle lui sont renvoyés (6 au plus) : jamais une réponse déterministe ni une demande refusée.

**Messages préparés** : droit sur la cible puis marque « hors IA » de l'élève visé ou d'un élève du fil, avant tout envoi.

**Limite** : le masquage des noms repose sur les noms connus de l'établissement ; un surnom ou une faute de frappe part tel quel. La pseudonymisation n'anonymise pas.
