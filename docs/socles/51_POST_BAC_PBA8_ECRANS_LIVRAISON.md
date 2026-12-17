# Socle 51, lot PBA8 : écran web des fichiers reçus du CFA

**Branche :** `claude/postbac-ecrans-web`, sur ENT. **Aucune migration, aucune route serveur nouvelle** : l'écran consomme les routes déjà livrées (`/apprentissage/echanges-cfa/{id}/imports`, `/apprentissage/imports/{id}/lignes|ecarts`, `/apprentissage/imports/lignes/{id}/valider|rejeter`).

## Livré (implémenté, testé en local côté web ; non validé en recette)
* Page `/web/apprentissage/imports` (personnel) : on choisit un échange déclaré, on colle le fichier du CFA (une ligne par contrat, `;`, dates AAAA-MM-JJ ; contrats : `référence;SIRET;diplôme;début;fin`, assiduité : `référence;mois;jours d'absence` ; en-tête reconnu et ignoré), le serveur reçoit la **proposition**.
* Lignes reçues avec leur état (à traiter, validée, rejetée). Une ligne de contrat se **valide** en désignant l'élève et l'employeur (identifiants copiés depuis leurs fiches) : c'est le serveur qui crée le contrat ; une ligne se **rejette**.
* Écarts avec ScolIA (contrat inconnu, SIRET, diplôme, début, fin, absences) : affichés, **jamais appliqués** (R-PBA : une ligne ne crée jamais de contrat seule).
* Lien depuis `/web/apprentissage`. Client : `ent-web-api/src/apprentissage_imports.rs`. Écran : `ent-web-app/src/modules/apprentissage_imports.rs` (4 tests : lecture du fichier avec et sans en-tête, erreurs lisibles avec numéro de ligne, libellés).

## Limites connues (recommandations, non faites)
* Le fichier est collé en texte, pas téléversé ; le choix de l'élève et de l'employeur se fait par identifiant, sans recherche (comme les autres écrans apprentissage).
* Un import n'est visible que dans la session où il a été reçu (pas de liste des imports passés : aucune route serveur ne la fournit).
* La resynchronisation d'un contrat (`/apprentissage/contrats/{id}/resynchroniser`) n'a pas d'écran.
