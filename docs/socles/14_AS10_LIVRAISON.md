# Socle 14, AS10 : avis pendant une alerte, signal d'un témoin, décisions

## Ce qui manquait (constat vérifié dans le code)
Déclencher une alerte n'avertissait personne, les écrans le disaient (« ScolIA ne prévient personne »), un témoin n'avait
aucun moyen de signaler un danger et les décisions de la cellule de crise n'étaient écrites nulle part.

## Livré
- **Avis aux personnels** à l'ouverture et à la levée d'une alerte : avis dans l'ENT et push immédiat (préférences et heures
  calmes ignorées). Un exercice porte « EXERCICE » ; une intrusion demande de passer le téléphone en silencieux. Aucun nom
  ni lieu dans le texte. Réglage d'établissement (actif par défaut).
- **Signal d'un témoin** : tout personnel (web « Signaler un danger », Android, iOS) indique la nature et le lieu ; les
  porteurs de `accueil.alerte` sont prévenus, voient la liste et marquent « traité ».
- **Décisions** de la cellule de crise : texte horodaté, ajout seul (écran web Mise en sûreté).
- Routes : `/accueil/alerte/signalements`, `/accueil/alerte/signalements/{id}/traiter`, `/accueil/alerte/{id}/decisions`,
  `/accueil/alerte/reglage`. Migration `2283`.

## Limites
- Les familles ne sont pas prévenues automatiquement : la direction passe par « Alertes d'urgence » (lien sur l'écran).
- Le push dépend du fournisseur de notifications configuré (aucun n'est branché hors labo) et de la remise par le téléphone ;
  ce n'est pas un système d'alerte réglementaire et il ne remplace pas la sonnerie.
- Pas de SMS.

## Vérifié
Recette HTTP `recette_surete_as10` (droits, avis personnel et non famille, exercice, levée, décisions), tests Android du cœur,
menus web. Le code iOS n'a pas été compilé localement (pas d'outil Swift).
