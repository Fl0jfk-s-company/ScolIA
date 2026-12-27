# Socle 29 : portails, lots P7 à P13 et P16 (livraison du 2026-12-26)

Suite de `29_PORTAILS.md`. Migrations 7260 et 7261. État : implémenté, testé en local ; à contre-relire avant versement.

## Ce qui est fait

| Lot | Serveur | Web | Applis |
|---|---|---|---|
| P7 page d'alerte | L'alerte ouverte du socle 14 (`ent_accueil_alerte`) remplace l'accueil. Le professeur en cours voit les élèves de sa séance (remplacements et semaines A/B compris) | Bouton « Mes élèves sont en sécurité », manquants à cocher ; pointage écrit dans la mise en sûreté | Consigne affichée ; le pointage reste sur le web et dans « Mise en sûreté » |
| P8 accueil mobile | `/portail/aujourdhui` | sans objet | Section « Aujourd'hui » de l'accueil, lisible hors ligne avec son heure |
| P9 plusieurs établissements | Liste personnelle : nom et adresse de connexion seulement | Menu du compte | Rattachements déjà gérés par l'appli |
| P10 personnalisation, liens | Ordre, épingles, tuiles masquées, modèle par profil, raccourcis, liens de l'établissement, journal, « voir comme » sur des exemples fictifs | « Mon accueil » et « Accueils et liens » (direction) | Liens affichés ; l'ordre se règle sur le web |
| P11 rappels personnels | Lus par leur seul auteur (deuxième barrière dans la base), effacés à la fin de l'année | « Mes rappels » | Oui |
| P12 langues, accessibilité, signalements | Sept langues, sens de lecture, signalements avec réponse | Page « Accessibilité », « Signaler », écran de traitement | Langue, signalement |
| P13 mesure | Nombres par jour, profil et écran ; aucun compte, aucun appareil, aucune adresse ; rien sous 5 ouvertures, ni pour un profil de moins de 5 personnes | Tableau pour la direction | Ouverture comptée |
| P16 widgets, postes partagés, résumé | Résumé du matin sans modèle externe | Poste partagé : écran discret et session fermée seule | Widget Android et iPhone : un nombre, jamais un nom |

## Réglages par défaut

- L'accueil montre l'alerte réelle aux familles, sans dire sa nature. L'établissement peut décocher. Un exercice n'est jamais montré aux familles.
- Mesure d'audience active, refusable par la personne et par l'établissement.
- Mode discret : actif d'office au profil « accueil » et sur un poste partagé.
- Poste partagé : fermeture après 10 minutes, tenue aussi par le serveur ; fermer le navigateur ferme la session.

## Pendant une alerte

- La consigne s'affiche en tête de chaque page web, en une minute au plus sur un écran en service, et au premier geste sur un écran resté seul.
- Le professeur garde la liste des élèves qu'il avait au déclenchement, même après la sonnerie.
- Un élève signalé manquant, par qui que ce soit, reste cherché tant que quelqu'un ne dit pas expressément qu'il est retrouvé.
- Si la liste des élèves ne se charge pas, l'écran le dit et demande un appel à la voix ou sur papier.

## Sécurité

- Une tuile ou un raccourci n'ouvre aucun droit : l'écran visé applique les siens.
- Liens : `https` seulement, sans identifiant dans l'adresse.
- Le jeton d'un poste partagé n'est gardé que par son empreinte. Le relais web retire tout en-tête `x-ent-poste-partage` venu du navigateur et ne le pose qu'à partir du cookie `HttpOnly`.
- Signalements : l'écran d'origine est réduit à son nom, sans identifiant.
- « Mes élèves sont en sécurité » n'accepte que les élèves de la séance en cours du professeur.

## Limites connues

- Les traductions (anglais, arabe, espagnol, portugais, turc, ukrainien) portent sur l'interface de l'accueil. Elles n'ont **pas été relues par une personne dont c'est la langue**. Les consignes de sécurité restent en français.
- Accessibilité : la mention est « non conforme » tant qu'aucun audit RGAA n'a été fait.
- La mesure nationale (DNMA) n'est pas raccordée : elle demande une convention.
- Le widget répète le nombre lu à la dernière ouverture de l'appli ; il n'appelle pas le serveur.
- P14 et P15 ne sont pas dans cette livraison.
