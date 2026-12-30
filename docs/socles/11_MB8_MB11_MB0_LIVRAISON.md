# Socle 11 : livraison MB11 (remplacements, qualification), MB8 (prévenir d'une absence), MB0 (jeton)

**Cœur Android testé ; applis Android et iOS compilées par la CI seulement.**

- MB11 : accepter, refuser ou accuser un remplacement proposé ; qualifier une absence d'élève.
- MB8 : la famille ou l'élève majeur prévient d'une absence, présente ou à venir (`/vs/declarations/famille`).
- MB6 : le professeur voit ce que la classe a déjà à l'échéance avant de donner un devoir.
- MB0 : le jeton de notification est chiffré au repos (migration 2233) ; les lignes anciennes le sont à la prochaine
  ouverture de l'appli ou par le rechiffrement des champs sensibles.

## Non fait
- MB8 : photo de la pièce justificative, dépôt d'une pièce demandée.

## MB13 (accessibilité, premier passage)
Lignes touchables annoncées comme boutons ou cases (TalkBack), choix sélectionnés annoncés (VoiceOver), garde dans le
cœur Android (`AccessibiliteSourcesTest`). Non fait : traductions, contrastes et grandes tailles à vérifier sur appareil.
