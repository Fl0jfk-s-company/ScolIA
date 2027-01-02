# Livraison : CDI (socle 45, paquet 27)

Migration 7862.

## Fait
- BIB6, CDI-204 : fréquentation agrégée (jour, heure d'arrivée), sans nom ; élèves distincts à partir de cinq.
- BIB6, CDI-198 : alerte à la vie scolaire quand un élève attendu n'est pas arrivé, sans nom dans la notification ; active
  par défaut, dix minutes, réglable.
- BIB9, CDI-258 : comptoir hors ligne sur Android et iPhone. Prêts et retours gardés dans le cache chiffré (trois jours au
  plus, 200 opérations), renvoyés avec leur clé d'idempotence ; les refus sont listés comme conflits.

## Complément (fin de BIB6)
- CDI-200 : en alerte, un élève pointé au CDI et pas reparti compte parmi les présents à chercher, même sans appel ;
  le compte rendu le compte aussi.
- CDI-201 : « Signaler un incident au CDI » ouvre la déclaration d'incident (socle 13), lieu déjà rempli.
- CDI-202, 203 : un espace du CDI est une salle (socle 19). La direction la met « sur validation » avec le
  documentaliste pour valideur ; le professeur la réserve, le documentaliste accepte ou refuse avec un motif.

## Limites
- Un prêt saisi hors ligne est daté de son envoi, et la carte n'est vérifiée qu'à ce moment.
- La file d'attente reste sur l'appareil, à part, pour la personne qui a saisi : une session expirée ne l'efface pas et elle
  ne part jamais sous un autre compte. Une déconnexion voulue la compte parmi les gestes non envoyés avant de l'effacer.
- Module `app` Android et iOS non compilés ici ; seul le cœur Android est testé.
