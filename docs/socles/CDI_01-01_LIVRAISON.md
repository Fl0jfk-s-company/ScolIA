# Livraison : CDI (socle 45, paquet 27)

Migration 7862.

## Fait
- BIB6, CDI-204 : fréquentation agrégée (jour, heure d'arrivée), sans nom ; élèves distincts à partir de cinq.
- BIB6, CDI-198 : alerte à la vie scolaire quand un élève attendu n'est pas arrivé, sans nom dans la notification ; active
  par défaut, dix minutes, réglable.
- BIB9, CDI-258 : comptoir hors ligne sur Android et iPhone. Prêts et retours gardés dans le cache chiffré (trois jours au
  plus, 200 opérations), renvoyés avec leur clé d'idempotence ; les refus sont listés comme conflits.

## Limites
- Un prêt saisi hors ligne est daté de son envoi, et la carte n'est vérifiée qu'à ce moment.
- La déconnexion efface la file d'attente, sans avertissement.
- Restent dans BIB6 : présents fournis à l'alerte (CDI-200), incident (CDI-201), réservation d'un espace (CDI-202, 203).
- Module `app` Android et iOS non compilés ici ; seul le cœur Android est testé.
