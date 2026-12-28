# Socle 28 : mise en service, lots MS2, MS3, MS6 à MS10, MS12 et MS13 (livraison du 2026-12-27)

Suite de `28_MISE_EN_SERVICE.md` ; l'activation des comptes a sa propre note (`28_MISE_EN_SERVICE_ACTIVATION_LIVRAISON.md`). Migrations 7262 à 7266. État : implémenté, testé en local ; à contre-relire avant versement.

## Ce qui est fait

| Lot | Ce que l'établissement a |
|---|---|
| MS2 portes | Une ouverture par étapes (personnel, familles, élèves), avec les prérequis vérifiés ou attestés, les dérogations motivées et un journal |
| MS3 modules | Chaque module est fermé, en essai, en double avec l'ancien logiciel, ou en service ; un bandeau le dit sur ses écrans |
| MS6 comptes | Invitations par lots, relances, suivi, guichet, lettres imprimées, séance en classe, fermeture des comptes jamais activés |
| MS7 double fonctionnement | Comparaison avec un tableau de l'ancien logiciel ; le tableau n'est pas gardé, seuls la mesure et les écarts le sont. Réglage : pendant le doublon, l'ENT prévient les familles, ou l'ancien logiciel le fait (jamais les deux) |
| MS8 support | Demandes et échanges. L'équipe ScolIA ne voit rien sans l'accord de la direction : des sujets nommés, un motif, de 15 minutes à 4 heures, une seule fiche ou une seule classe si on veut, coupure en un geste, chaque lecture notée et visible de l'établissement |
| MS9 état du service | Incidents et maintenances annoncés par la console, bandeau, alerte par courriel à qui la demande, avis d'absence non partis |
| MS10 aide | Fiches en langage courant, « ? » sur chaque écran web et mobile, prise en main par profil, nouveautés |
| MS12, MS13 | Contrat, factures de l'abonnement, suspension en lecture seule, fin de contrat |

## Réglages par défaut

- Pendant le double fonctionnement, un module d'assiduité ne prévient pas les familles tant que la direction n'a pas coché que l'ENT s'en charge : pas de double message.
- Une invitation sans réponse se ferme après 60 jours (30, 60, 90 ou jamais).
- L'accord donné au support dure une heure, quatre au plus, et se coupe à tout moment ; une demande sans réponse tombe après sept jours.

## Sécurité des personnes

Un contrat suspendu ou terminé met l'ENT en lecture seule, **sauf** l'appel, l'infirmerie et la fiche d'urgence, les visiteurs et les remises d'élèves, la nuit et l'appel à l'internat, les signalements et mesures de protection, et l'alerte. Une porte fermée aux personnels laisse passer l'alerte et sa consigne. Un module fermé laisse passer la fiche d'urgence et les premiers secours.

Fin de contrat : une porte ne se rouvre plus.

## Console de l'éditeur

`ent-api plateforme-support` et `ent-api plateforme-service` travaillent directement en base ; aucune route HTTP ne crée un incident ni n'ouvre un accès. Une personne doit être habilitée par `plateforme-domaine operateur-ajouter` (engagement de confidentialité daté), puis nommée par `plateforme-support nommer`.

## Données

Écarts du double fonctionnement : deux ans. Demandes de support, accords et urgences : trois ans après la clôture. Tâche quotidienne `support.nettoyage`.

## Essayé au navigateur (27 décembre 2026)

Établissement de démonstration, profils direction, professeur, parent et élève, écran d'ordinateur et de téléphone : tous les écrans des socles 28 et 29 s'ouvrent sans erreur, sans défaut relevé par l'outil d'accessibilité axe, sans débordement après correction. Gestes joués en vrai : alerte lancée (bandeau vu par un professeur sans recharger, en moins d'une minute, consigne adaptée côté famille) puis levée ; demande au support ; lettre d'activation imprimée ; comparaison d'un tableau d'effectifs ; session d'un poste partagé fermée avec le navigateur.

Les demandes et messages qu'une personne a écrits au support figurent dans l'extrait de ses données (droit d'accès).

## Laissé de côté, volontairement

- **Écriture par le support** (MSE-255, MSE-261) : le support lit, il ne modifie rien.
- **Page d'état hébergée ailleurs que chez Scaleway** (Q-MSE5) et choix Q-MSE12 : décisions de Florian.
- **Reprise des données** (MS4, MS5, MS11) : hors de ce morceau.
- **Fiches d'aide modifiables par l'éditeur en ligne** (MSE-237) : elles sont dans le code et changent avec une version.
- Les pages d'aide, de support et d'état du service sont en français seulement.
