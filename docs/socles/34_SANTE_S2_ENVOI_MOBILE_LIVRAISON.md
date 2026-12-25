# Santé S2 — envoyer un élève à l'infirmerie, mobile (livraison)

**Statut : implémenté et testé en local (cœur Kotlin) ; écrans Compose/SwiftUI vérifiés par la CI. Ni validé ni prêt pilote.**

## Périmètre
Module « Envoyer à l'infirmerie » (ordre 124), sur Android et iOS, pour le personnel qui a le droit `sante.envoyer`
(professeurs sur leurs classes, vie scolaire). Le serveur existait déjà (`ent-db/src/sante_s2.rs`) : aucune route nouvelle.

- Rechercher un élève, « Envoyer », confirmation avec interrupteur « Urgent », envoi idempotent (clé par intention).
- « Mes envois » : billet de retour (en route, non arrivé, revenu en classe, pris en charge) ; les envois qui demandent
  de l'attention passent en premier.
- Aucun motif n'est demandé ni envoyé (donnée de santé). Le message « Urgent » rappelle d'appeler le 15 ou le 112 en cas
  de danger vital : le bouton ne les prévient pas.

## Sécurité
- Le serveur juge tout : droit sur l'élève, module santé actif, infirmerie ouverte, élève pas déjà pris en charge.
  Son refus s'affiche tel quel.
- Lecture directe, aucune copie hors ligne ; écran masqué en capture sur iOS, dialogue sécurisé sur Android.
- Coupure réseau pendant l'envoi : message dédié invitant à regarder « Mes envois » avant de renvoyer.

## Contrat
`POST/GET /sante/mouvements/envois` ; fixtures `contrat/mobile/envoi_infirmerie/{mes_envois,envoyer}.json` produites par
un test Rust et décodées par les vrais clients Kotlin et Swift.
