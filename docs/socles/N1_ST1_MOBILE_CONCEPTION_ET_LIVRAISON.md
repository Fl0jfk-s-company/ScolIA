# Demandes (socle N1) et Stages (socle 39, ST1) — mobile : conception et livraison

**Statut : conçu, implémenté et testé en local (cœur Kotlin, fixtures Rust, routes) ; écrans Compose/SwiftUI et tests Swift vérifiés par la CI. Ni validé ni prêt pilote.**
Conçu par le fil mobile à partir du serveur existant (`ent-api/src/demandes.rs`, `stages.rs`), dans l'esprit de `LOTS_MOBILE_ET_ECRANS_A_CONCEVOIR.md` : version « quotidienne », tâches lourdes sur le web (D-003).

## 1. Demandes à l'établissement (ordre 165) — pour qui a `demandes.deposer` ou `demandes.traiter`
Besoin : un enseignant ou un agent veut demander une attestation, un dépannage, une salle… depuis le couloir, savoir où en est
sa demande, et la retirer s'il s'est trompé ; un traitant veut voir sa file et s'attribuer une demande sans ouvrir un ordinateur.
- **Mes demandes** : liste (celles qui attendent une réponse du demandeur d'abord), statut en clair, annulation après
  confirmation (la version évite d'écraser un geste concurrent).
- **Déposer** : guichet (natures, message d'accueil, délai), objet + précisions, confirmation. Rappel « danger immédiat : appelez
  les secours ». Les natures à formulaire dédié (HSE, copies) ou qui visent un élève s'affichent « sur le web ».
- **Ma file** : sécurité puis urgence haute puis à prendre ; « Prendre » après confirmation. Aucun nom de demandeur (le serveur
  ne le sert pas), confidentialité signalée.
Cas limites : refus du serveur affiché tel quel ; coupure pendant l'envoi : message dédié (actualiser avant de recommencer) ;
clé d'idempotence par intention.

## 2. Demandes à valider (ordre 166) — pour qui a `demandes.hse.decider` ou `demandes.repro.valider`
Besoin : la direction décide des heures supplémentaires (HSE, en quarts d'heure) et valide les tirages de copies entre deux réunions.
- **HSE** : liste à décider, enveloppe (total, engagé, restant) ; accorder, accorder en partie (volume en heures, multiple de
  15 min, inférieur au demandé, motif), refuser (motif). Si le volume dépasse le restant de l'enveloppe : confirmation de
  dépassement avec motif obligatoire. La version de la demande est relue dans « Ma file » au moment de décider (comme le web).
- **Copies** : tirages à valider (format, couleur, recto verso, échéance, délai court) ; valider ou refuser avec note facultative.

## 3. Stages (ordre 167) — pour qui a `stages.lire`
Le serveur ne sert aujourd'hui que le paramétrage (périodes, organismes) : pas de convention ni de suivi par élève. Le mobile
affiche donc **les périodes de stage** (dates, type, état, public) pour répondre à une famille ou un élève. Création des périodes,
carnet d'organismes, contacts, assurance : web. À concevoir quand le serveur servira les conventions et le suivi par élève
(signature, visite, évaluation du tuteur).

## Sécurité et contrat
Le serveur juge tout (files dont on est membre, jamais sa propre demande, confidentialité, droits). Lecture directe, aucune copie
hors ligne ; dialogue sécurisé (Android), capture masquée (iOS). Aucune route nouvelle ni migration. Routes : `routes.d/demandes.txt`,
`demandes_a_valider.txt`, `stages_periodes.txt`. Fixtures `contrat/mobile/{demandes,demandes_a_valider,stages_periodes}/*.json`
produites par des tests Rust (`demandes::tests_contrat_mobile`, `stages::tests_contrat_mobile`) et décodées par les vrais clients.

## Reste sur le web ou à faire
Dépôt HSE et séances, attestation de service fait, impression et remise des copies, natures à champs typés ou à pièces, détail et
échanges d'une demande côté traitant, réattribution. Côté élève et famille : le guichet leur est ouvert par le serveur, mais cette
tranche ne le sert qu'au personnel.

## Corrections après contre-revue (2026-12-22)

- **Décision HSE** : le refus et l'accord partiel envoient un code de motif du serveur (budget, pas de besoin, hors périmètre, volume excessif, autre), choisi dans une liste ; le texte libre ne sert qu'au motif de dépassement de l'enveloppe, saisi à part. Le dépassement d'un accord partiel se juge sur le volume accordé.
- **Version envoyée** : la version lue avec la liste « Ma file » à l'ouverture est celle qui part avec la décision (409 si la demande a changé entre-temps), au lieu d'une relecture juste avant l'envoi.
- **Dépôt au guichet** : le serveur indique (`champs_obligatoires`) les natures qui exigent des informations typées ; elles passent dans « Sur le web ». Objet limité à 140 caractères comme côté serveur.
- **Copies** : un refus exige une note (300 caractères au plus). **Annulation** : pas proposée quand la demande attend une réponse du demandeur.
- Non traité : la position du serveur sur les natures sans champ obligatoire reste à vérifier nature par nature lors d'un test d'intégration avec base.
