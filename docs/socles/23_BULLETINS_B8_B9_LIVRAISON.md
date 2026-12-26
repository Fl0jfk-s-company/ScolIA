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

## Après le parcours au navigateur (2026-12-26)
- Campagne jouée de bout en bout avec les comptes de démonstration ; défauts d'écran corrigés (publication d'un avis depuis la fiche, calendrier, clôture après le gel, second responsable, PDF de la fiche avec la décision et l'appel).
- Un refus saisi sur papier se retire sur papier (pièce signée) ; le retrait en ligne est refusé sur une campagne close.
- L'extrait RGPD d'un élève lit les tables de la fiche, sans les motifs écrits par les responsables.
- Avis d'une classe : PDF et courriels en tâche de fond.

## Non couvert (à reprendre)
- Extrait RGPD d'un **responsable** (ses réponses et ses motifs) : le fournisseur « personne » de ce domaine n'est pas écrit.
- `recopier_voeux` garde l'ancienne filière à un rang qui porte un avis du conseil (volontaire : ne pas déplacer un avis).
- Calendrier collège « conseil d'abord » : la réponse de la famille au 2e trimestre ne s'exprime pas.
- Un courrier en tâche de fond interrompu par un redémarrage n'est pas rejoué.
- Pas de SMS, pas d'export tableur, pas de signature enregistrée de la direction.
- Mobile : écrans Compose et iOS non compilés ici (la CI les compile).

## Paquet L8, première tranche (2026-12-26)

- **Export tableur** du suivi d'une campagne (mêmes droits que le tableau, formules neutralisées).
- **B10, montée** : la décision définitive de la fiche prime sur la proposition du conseil (passage, redoublement, départ) ; tant qu'elle n'est pas définitive, l'élève est « à décider ». L'ancienne montée rapide (`/reinscription/montee`) ne la lit pas.
- **B9, compléments** : membres de la commission d'appel (migration 6945), maintien dans la classe d'origine demandé par la famille après un appel non retenu (3e et 2de), enregistré par la direction et pris en compte par la montée. Corrigé au passage : une réformation s'affichait « décision maintenue », et « clore » n'était proposé qu'aux appels non jugés.
- **Limites** : le contrôle « pas son enfant, pas son élève » compare les noms saisis (un homonyme est refusé, un nom écrit autrement passe). Écrans non rejoués au navigateur. Rien côté mobile.
- **Reste** : signature des fiches (brique commune), B6 (distribution des bulletins), B11 (livret du lycée).
