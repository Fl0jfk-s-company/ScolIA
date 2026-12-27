# Socle 8, paquet L6, morceau (c1, suite) : écrans mobiles de l'urgence (lot N10)

Empilé sur la PR 764 (serveur de l'urgence). Une seule appli par plateforme (D-003) : un écran **« Alerte d'urgence »** pour les personnes habilitées, et une section **« Alertes reçues »** dans « Mes notifications » pour tout le monde.

| Étape | État |
|---|---|
| Implémenté | cœur Kotlin et Swift (`Urgence.kt`, `Urgence.swift`), écrans Compose et SwiftUI, contrat (`contrat/mobile/urgence/`, `routes.d/urgence.txt`) |
| Testé | cœur Kotlin (`UrgenceTest`) en local ; Swift, Compose et iOS en CI |
| Validé / prêt pilote | non : remise simulée, passkey de confirmation absente (voir document 66) |

## Écran « Alerte d'urgence » (droit `notifications.urgence.declencher`, personnel)
1. **Déclencher** : choisir un modèle, cocher « C'est un exercice » (familles facultatives en exercice), ajouter au plus 200 caractères, **Voir l'aperçu**.
2. **Aperçu** : le texte exact (celui qui partira), l'audience comptée (personnels, familles, exclus par une mesure de protection, personnes sans moyen de les joindre), la mention « remise simulée » tant qu'aucun fournisseur n'est branché, puis **Envoyer une vraie alerte** ou **Lancer l'exercice**. L'aperçu affiche en grand « VRAIE ALERTE » (rouge) ou « EXERCICE ». Rien ne part avant ce geste, et le mode exercice ne reste pas coché pour l'alerte suivante.
3. **Alertes** : suivi des accusés (personnels et familles en pourcentage, personnels sans confirmation après deux minutes avec leur nom), **point de situation** (phrase obligatoire), **fin d'alerte**, **envoyée par erreur**.
4. Un rappel s'affiche quand un modèle n'a pas été relu depuis plus d'un an.

## Section « Alertes reçues » (tous les rôles)
Les alertes que la personne a reçues, celle qui attend sa confirmation en premier ; bouton **J'ai pris connaissance** (geste explicite, rejouable). Un exercice porte le badge « EXERCICE ». Clos, il s'affiche « Exercice terminé », jamais « Alerte levée ».

## Choix et limites
- Le module n'apparaît que si le serveur renvoie le droit (rang d'affichage 286) ; le serveur reste juge à chaque appel.
- La mention « remise simulée » suit la réponse du serveur : elle disparaîtra d'elle-même avec l'envoi réel, sans mise à jour de l'appli.
- Rien n'est gardé hors ligne : une alerte est un acte immédiat, jamais rejoué plus tard.
- Pas de notification de téléphone propre à l'alerte tant que l'envoi réel n'existe pas (la chaîne push neutre du document 64 prévient d'un nouvel avis, pas d'une alerte).
- Reste à faire : plan B hors ligne de la direction (NTF-142), périmètre par site (NTF-140), écrans web.
