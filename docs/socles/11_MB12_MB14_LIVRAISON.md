# Socle 11, MB12 et MB14 : poste partagé et version minimale (livraison du 30 décembre 2026)

Fait :
- appareil partagé : une case dans le profil de l'appli ; la session devient courte (fermeture après 15 minutes
  d'inactivité, 12 heures au plus), le bouton devient « Changer d'agent » et l'adresse de la personne n'est pas
  retenue. Le serveur ne peut que raccourcir la session (`POST /auth/poste-partage`) ;
- version minimale : `ENT_APPLI_MINIMALE_ANDROID` et `ENT_APPLI_MINIMALE_IOS` (ex. `1.4.0`) ; sous ce numéro, les
  écritures reçoivent `426` et l'appli affiche l'écran de mise à jour. Réglage de la plateforme, pas de
  l'établissement ; rien n'est refusé sans réglage.

La durée du poste partagé est dans la politique mobile (`poste_partage_min`), sans écran pour l'instant.

Pas fait : inscription des postes par la direction et journal « qui utilisait le poste », contrôle de sortie et
comptage d'alerte hors ligne, blocage de sécurité à deux personnes, diagnostic sans donnée.
