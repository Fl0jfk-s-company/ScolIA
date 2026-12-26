# Prévention des violences et du harcèlement (migration 7010)

Statut : **implémenté, testé en local**. Non validé par un juriste, non éprouvé sur le terrain.

## Textes
- Décret 2026-954 du 14 octobre 2026 (effet le 16) : questionnaire annuel sur les violences sexistes et sexuelles de la grande section à la terminale, grille harcèlement du CE2 à la terminale, y compris dans le privé sous contrat.
- Guide ministériel du questionnaire (éduscol, 2026) : « Il est administré sur support papier. L'utilisation du numérique est proscrite. » Analyse sans logiciel ni intelligence artificielle.
- Faits graves : art. R442-6-1 et arrêté du 11 février 2026 (application « Faits établissement »).
- Source : guides du ministère lus. Légifrance n'a pas pu être lu ; le texte de l'arrêté n'a pas été lu.

## Choix de conception
**L'ENT n'enregistre aucune réponse d'élève.** Il tient l'organisation : campagnes, personnes désignées, séances par classe (nombres de copies seulement), oppositions des responsables, enveloppes scellées et dates de destruction, entretiens (qui, quand, quelle suite, parents informés), information des familles, et registre des faits graves avec la trace de leur transmission. L'ENT ne transmet rien au rectorat lui-même.

## Accès
- `prevention.gerer` (direction par défaut) : tout.
- Personne désignée sur une campagne : cette campagne seulement (oppositions papier ; séances et enveloppes : toutes pour la personne formée et l'examinateur, les siennes seulement pour l'enseignant du binôme). Les entretiens sont réservés à la direction, à la personne formée et à l'examinateur.
- Responsable légal : annonce pour ses enfants et opposition. Les autres : introuvable.

## Réglages (par établissement)
Opposition en ligne (oui par défaut) ; conservation des questionnaires révélant une situation (5 ans au plus) et des grilles de harcèlement (3 ans au plus).

## Mobile
Familles : annonce et opposition. Personnel désigné : ses séances, les élèves à ne pas solliciter, les nombres de copies. La conduite de la campagne et les faits graves restent sur le web.

## Points à faire confirmer par un juriste
1. Une opposition écrite en ligne vaut-elle opposition écrite ? Sinon décocher le réglage.
2. L'opposition d'un seul responsable suffit-elle ? L'ENT retient oui.
3. La grille harcèlement : support et droit d'opposition non précisés par le guide ; l'ENT suppose le papier et n'ouvre pas d'opposition en ligne pour elle.
4. Les catégories de faits graves sont les nôtres, pas celles de l'arrêté.
