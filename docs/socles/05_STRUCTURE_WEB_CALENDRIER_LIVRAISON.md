# Socle 5 — écrans web « Calendrier de l'année » et « Semaines A/B » (S3) : livraison

**Niveau :** *implémenté + testé en natif* (modèle d'écran, alignement JSON avec le serveur) ; **non validé par Florian ; non prêt pilote** ; parcours navigateur (clavier, 375 px, axe-core) et test contre le vrai backend **non faits** dans ce lot.
**Écrans :** `/web/referentiel/calendrier-annee` et `/web/referentiel/semaines` (sections du référentiel, `SECTIONS`). Routes serveur déjà versées (`structure_calendrier.rs`), inchangées. Types partagés `ent-types::structure_calendrier` ; test d'alignement dans `ent-api/src/structure_calendrier.rs`. Les anciens écrans `referentiel/calendrier` (jours fermés, vacances) restent en place.

## Calendrier de l'année
- Choix de l'année (courante par défaut) ; filtres : type, texte sans accents sur le libellé, « Afficher aussi les événements annulés ». Résumé « n événements affichés sur total », tri par date.
- **Tableau** : dates (demi-journées dites : « du 20/12 (après-midi) au 03/01 (matin) »), libellé, type et portée (tout l'établissement ou nombre de cibles), effet, publication (familles, personnels), badge « Annulé : motif » ou « Fermeture conditionnelle ».
- **Ajouter un événement** : type, libellé, dates, demi-journées, effet (vide : effet habituel du type), jour de référence pour un rattrapage, publication, motif. Le serveur renvoie les chevauchements : ils sont annoncés (jamais un refus). La fermeture exceptionnelle n'est pas proposée ici (formulaire dédié).
- **Annuler** (motif obligatoire) et **rétablir** un événement.
- **Adopter le calendrier officiel** en deux temps : aperçu (vacances et fériés à ajouter, différences avec les dates déjà saisies, ponts possibles, avertissements ; « aucun calendrier officiel disponible » est dit franchement), puis adoption. Des différences ne s'écrasent que si la case d'acceptation est cochée.
- **Déclarer une fermeture exceptionnelle** (bouton réservé Direction et Admin, le serveur reste juge) en deux temps : l'aperçu dit les services fermés et maintenus (restauration et internat préservés si des internes sont présents), le nombre de jours de cours supprimés, le nombre d'événements déjà prévus, les socles à prévenir, les avertissements et ce que le serveur ne sait pas calculer. Toute modification du formulaire invalide l'aperçu ; un aperçu qui revient après un changement est ignoré ; la boîte reste ouverte tant que la déclaration n'a pas réussi.
- **Prolonger ou raccourcir**, **lever** (motif obligatoire, date facultative) et **historique** d'une fermeture exceptionnelle. La prolongation envoie la version vue (`version_attendue`) : un changement concurrent est refusé par le serveur.

## Semaines A/B
- Règle de l'année : 2 à 4 étiquettes distinctes (8 caractères alphanumériques au plus), mode (alternance continue, ou reprise à la première étiquette après chaque vacances), lundi de la première semaine ; les contrôles de forme sont refaits à l'écran, le serveur décide.
- Tableau des semaines : étiquette (« — » pendant les vacances), badge « Forcée », motif. **Forcer** une semaine (étiquette ou aucune, motif obligatoire) et **la rendre au calcul**.

## Hors de ce lot
Modification d'un événement existant (`PUT /structure/calendrier/evenements/{id}` : annuler puis recréer en attendant) ; cibles d'un événement (site, niveau, classe, groupe, service : les événements créés ici portent sur tout l'établissement) ; fermeture conditionnelle avec levée programmée ; consultation d'un jour ou d'une plage (`/structure/calendrier/jour(s)`), d'un service, comparaison entre années ; tests navigateur et contre le vrai backend.
