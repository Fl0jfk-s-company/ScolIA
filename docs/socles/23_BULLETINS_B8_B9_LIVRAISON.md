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

## Non couvert (à reprendre)
- Famille sans compte : saisie papier par le secrétariat (pas de lien par courriel comme sur `main`).
- PDF non joints aux courriels ni archivés au dossier de l'élève (socle 7).
- Règles propres au redoublement (dialogue obligatoire, compteur au collège).
- L'acceptation réputée à l'expiration du délai de réponse reste à confirmer juridiquement.
- Pas de SMS, pas d'export tableur, pas de modèles de campagne préremplis (les 11 gabarits de `main`), pas de signature enregistrée de la direction.
