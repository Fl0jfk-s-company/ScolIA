# Socle 8 — Pilotage, garde-fous et fin des anciens envois (N5, N6, N8, N9, N10, N11, N13)

Conception : `08_NOTIFICATIONS.md`. Les envois réels par SMS, e-mail et mobile restent **simulés** tant que les comptes
(OVH, e-mail, Apple, Google) ne sont pas ouverts.

## Ce qui est livré
- **N11** : les sept derniers envois directs passent par la brique (six natures sans « ancien circuit »).
- **N13** : journal des envois à destinations masquées, démasquage motivé et tracé, dossier de preuve scellé, registre des
  traitements, bruit par avis, budget SMS et alerte, suspension d'un canal, durées de conservation validées par la direction,
  purge quotidienne et gel d'un avis (contentieux).
- **N5, N6** : avant tout envoi externe : canal suspendu, opposition (STOP, plainte, désabonnement), adresse en échec,
  absence d'accusés du fournisseur, nuit (21 h à 6 h), budget. Route de retour du fournisseur signée
  (`POST /notifications/retours/{etablissement}`, fermée sans `ENT_NTF_RETOURS_SECRET`).
- **N8** : la relance par SMS des avis non lus est désormais lancée par l'expéditeur ; écran « Familles à prévenir ».
- **Web** : suivi des envois, familles à prévenir, messages à tous (N9), alertes d'urgence (N10). Le mobile avait déjà la
  réception.

## Limites connues
- La relance par SMS ne concerne que les personnes qui ont un compte et les avis que l'ancien moteur sait rendre neutres.
- Le format du retour fournisseur est le nôtre : à adapter à OVH et au service d'e-mail quand les comptes existeront.
- Aucun SMS entrant n'arrive tant que le numéro OVH n'est pas ouvert.
