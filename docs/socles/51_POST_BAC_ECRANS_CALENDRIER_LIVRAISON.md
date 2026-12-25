# Socle 51, écrans web restants : calendrier d'alternance, resynchronisation d'un contrat, déclaration de dérogation

**Branche :** `claude/project-thread-g8ehjn`, sur ENT. **Aucune migration, aucune route serveur nouvelle** : les écrans consomment les routes déjà livrées (PBA6, PBA8, PBA10).
**État :** implémenté et testé en local (tests du modèle d'écran, clippy `-D warnings` sur `ent-web-api` et `ent-web-app`) ; non validé en recette, non vérifié en navigateur.

## Livré
* **Calendrier d'alternance** `/web/apprentissage/calendrier` (personnel, droit `apprentissage.calendrier` jugé par le serveur) :
  création du calendrier d'un groupe pour une année (une ligne `AAAA-MM-JJ;lieu` par jour, ou rythme régulier proposé : semaines en centre / en entreprise, week-ends exclus, que la personne relit et corrige) ; ouverture par identifiant, lecture par semaine ; écriture des jours d'une version en préparation ; publication ; **nouvelle version** d'un calendrier publié ; taux en centre ; **exception individuelle** (jour, lieu, motif obligatoire).
  Le serveur revalide tout (lieux, doublons, 400 jours, calendrier figé après publication, élève dans un groupe doté d'un calendrier publié).
* **Resynchronisation d'un contrat** (`/web/apprentissage/contrats`, un formulaire par contrat) : identifiant de l'import + date d'effet ; le serveur consigne les écarts dans un fait daté, sans modifier le contrat ; l'écran annonce le nombre d'écarts.
* **Déclaration de dérogation** (`/web/apprentissage`) : lieu, types de travaux, date, preuve de date certaine (identifiant de la pièce déjà déposée), échéance facultative (3 ans au plus, contrôlé par le serveur).
* Client : `ent-web-api/src/apprentissage_calendrier.rs`. Écran : `ent-web-app/src/modules/apprentissage_calendrier/` (`modele.rs` pur, 8 tests).

## Mobile
Aucun écran nouveau : la création et la publication d'un calendrier sont de l'administration (D-003) ; l'apprenti lit déjà son calendrier (`/apprentissage/mon-calendrier`, module Apprentissage Android et iOS).

## Limites connues (recommandations, non faites)
* Groupe, année, élève, import et pièce se saisissent par identifiant copié (pas de recherche), comme les autres écrans apprentissage. Le téléversement de la preuve de dérogation n'existe pas dans le client web.
* Pas de liste des calendriers d'un groupe : aucune route serveur ne la fournit (le calendrier créé s'ouvre directement).
* Le rythme régulier est calculé dans l'écran comme aide de saisie (même règle que `rythme_en_semaines` d'`ent-db`) ; le serveur reste juge.
