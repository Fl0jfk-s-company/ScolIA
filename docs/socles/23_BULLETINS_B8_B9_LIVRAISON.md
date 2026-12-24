# Socle 23, lots B8b, B8c et B9 : fiches de dialogue d'orientation

Référence : `23_BULLETINS.md` §9 et §17.7 à 17.10. Suite de B8a (`23_BULLETINS_B8A_LIVRAISON.md`).

## Livré (2026-12-24)
- Serveur : questions de campagne, génération des fiches, envoi et relance, saisie et signature (élève majeur seul, sinon responsables avec autorité parentale), saisie d'un formulaire papier, second responsable (confirmation, accord réputé acquis après un délai réglable, désaccord à trancher), avis de l'élève, avis du conseil préparés puis publiés, décision (individuelle ou en lot quand elle est conforme), rectification, réponse de la famille, appel (ouvert par le refus, pièces, commission, réforme ou maintien, retrait, clôture), entretiens, PDF produits à la demande, vœux recopiés vers les filières et `ent_voeu_inscription`.
- Droits : `orientation.campagnes_gerer`, `orientation.suivre`, `orientation.decider` (direction par défaut) ; le professeur principal ne voit et ne prépare que ses élèves.
- Web : `/web/fiches-dialogue` (famille, élève, professeur principal, établissement).
- Mobile : famille et élève, dans l'écran Orientation (Android et iOS). PDF sur le web seulement.
- Réglages par campagne : délai d'accord tacite (10 jours), délai de réponse (3 jours ouvrés), texte de la procédure d'appel.

## Vérifié
- Tests labo du circuit complet (jusqu'à l'appel) et de l'accord tacite, tests B8a, tests de garde (registre, RLS, migrations, événements, notifications).
- Android : tests de `:core`. Les écrans Compose et tout iOS n'ont pas été compilés (pas de SDK dans l'environnement) : la CI les compile.

## Ajouté ensuite (2026-12-24, après la revue de sécurité)
- Nouvelle identification par passkey pour accepter, faire appel ou retirer un appel (réglable).
- Responsable sans compte : lien personnel en lecture seule avec code, invitation à activer le compte ; la saisie papier reste.
- PDF (avis, décision, appel) rangé au dossier de l'élève ; joint au courriel seulement si l'établissement le coche (il part alors en clair).
- Dix modèles de campagne préremplis (orientations, questions, calendrier), créés en brouillon.
- Redoublement : dialogue tracé, avis publié et accompagnement exigés ; accord du DASEN au second redoublement au collège.
- Délai de réponse dépassé : aucun texte trouvé qui dise le silence valant acceptation ; une personne tranche.

## Non couvert (à reprendre)
- Export RGPD des tables filles (vœux, réponses, confirmations, appel de la personne sans le motif de l'autre) : demandé par la revue de sécurité.
- Un refus saisi sur papier ne peut pas être retiré sur papier.
- Retirer un appel ne vérifie pas que la campagne est encore ouverte.
- Publier les avis d'une classe fabrique les PDF et envoie les courriels dans la requête : à passer en file.
- Avant « silence constaté », montrer à la direction qui n'a pas été notifié.
- `recopier_voeux` garde l'ancienne filière à un rang dont l'avis est « conseil ».
- Calendrier collège « conseil d'abord » : la réponse de la famille au 2e trimestre ne s'exprime pas.
- Pas de SMS, pas d'export tableur, pas de signature enregistrée de la direction.
- Mobile : écrans Compose et iOS non compilés ici (la CI les compile).
