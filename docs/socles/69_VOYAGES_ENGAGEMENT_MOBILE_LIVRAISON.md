# Socle 42 (voyages), paquet L22, morceau 1 : accord de voyage sur Android et iPhone (famille et élève majeur)

Empilé sur le paquet 13 (tête fecd6c03). Le serveur et le web de l'accord de voyage étaient déjà faits, y compris la signature par l'**élève majeur lui-même** (route `POST /voyages/{id}/engagement/{participant}/signer`, compte élève, `ent_eleve_est_majeur`). Ce morceau met les deux applis au niveau du serveur.

| Étape | État |
|---|---|
| Implémenté | cœur Kotlin et Swift (`EngagementVoyage`), écrans Compose et SwiftUI, contrat (`contrat/mobile/engagement_voyage/`) |
| Testé | cœur Kotlin (`EngagementVoyageTest`) en local ; Swift, Compose et iOS en CI |
| Validé / prêt pilote | non |

## Ce qui manquait (vérifié dans le code)
1. **Le prix n'était pas renvoyé.** Le serveur refuse d'accepter une sortie à prix annoncé si la personne ne renvoie pas le prix qu'elle a vu (`prix_centimes`) : sur mobile, toute acceptation d'un voyage payant aurait échoué.
2. **Destination, prix et modalités de paiement** n'étaient pas affichés : on signait sans voir le prix. Ils sont affichés, et le dialogue de confirmation les répète.
3. **L'élève majeur** n'avait pas le module (réservé aux familles). Il le voit maintenant (profil élève) ; le serveur ne lui rend que ses propres accords. Un élève mineur voit « Aucune autorisation de voyage à donner ».
4. **L'opposition d'un titulaire** (« Je m'oppose à cette sortie », avec confirmation, la direction tranche, l'autre responsable n'est pas prévenu) n'existait pas sur mobile. Réservée au profil famille, tant que rien n'est signé.

## Choix
- Le prix affiché accompagne l'acceptation seulement ; un refus n'envoie pas de prix. Si le prix a changé depuis, le serveur refuse avec un message clair et la carte se relit.
- Aucune règle métier sur le téléphone : le serveur juge la majorité, le lien, la campagne et le prix.
- Rien n'est gardé hors ligne (acte immédiat, preuve sur l'empreinte de ce qui a été vu).
- L'agenda (fichier ICS), les paiements et les pièces du voyage restent sur le web.

## Reste du paquet L22 (non couvert ici)
V1 (ordres de mission, clôture de campagne, attestations papier, désaccords), V5 (réunion des parents, avis aux familles), V7 (répercussions), V8 (premier degré, IEN, FIJAIS), V9 (étranger : Ariane, AST, préfecture), V11 (hors argent : clôture), V13 (jamais codé), V15 (purge effective des catégories restantes, tâche périodique, objets S3).
