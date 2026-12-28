# Obligations légales oubliées (2026-12-28)

Source des manques : audit « Ce qui manque à un ENT complet » (2026-12-26). Questionnaire annuel sur les violences, faits
graves au rectorat et registre des accidents sont **déjà codés** (migrations 7010, 6991). Restaient deux obligations.

## 1. Contrôle d'honorabilité (migration 7930)
Loi relative à la protection des enfants, adoptée le 17 décembre 2026 (non promulguée au 28 décembre, décrets attendus,
application au plus tard le 1er septembre 2028) : contrôle avant le début de l'activité puis au moins une fois par an,
pour les personnels, bénévoles, intervenants et accompagnateurs. Sources secondaires :
[Écho Avocats](https://www.echoavocats.com/post/contr%C3%B4le-d-honorabilit%C3%A9-%C3%A0-l-%C3%A9cole-ce-que-le-projet-de-loi-protection-des-enfants-va-imposer-au),
[Association Carl](https://www.associationcarl.com/blog/loi-protection-des-enfants). Texte officiel non lu : à faire
confirmer après promulgation.

- Le personnel à compte est suivi d'office tant que son accès n'est pas fermé ; les autres adultes sont saisis (nom, prénom, qualité).
- Seuls statut, origine (attestation ou rectorat), date et échéance ; lecture journalisée ; droit `personnels.confidentiel.gerer`.
- Automatique : l'échéance (date + durée réglée) ; nul ne valide son propre contrôle.
- Réglable : durée de validité (1 à 12 mois, défaut 12), alerte avant échéance (défaut 45 jours).
- **N'empêche rien** tant que la loi n'est pas en application. La garde de nuit de l'internat, déjà réglable, lit aussi ces
  vérifications (planification et liste). Une échéance plus longue saisie à l'internat est ramenée ici à la durée réglée. Bloquer un accompagnateur de sortie ou un intervenant : à décider à la parution des décrets.

## 2. Listes des élèves aux mairies (migration 7931 ; socle 3, I9, resté absent)
Art. L131-6 et R131-3 (Légifrance refusé à la lecture ; délais confirmés par l'[AMF](https://www.amf.asso.fr/documents-etablissement-par-maire-la-liste-enfants-soumis-obligation-scolaire/13413)) :
liste dans les huit jours de la rentrée, mutations à la fin de chaque mois.

- Enfants de la rentrée de l'année de leurs 3 ans à 16 ans révolus, par commune de résidence (domiciliation prioritaire ;
  en alternance, les deux communes).
- Adresse protégée ou dossier confidentiel : jamais dans une liste, même quand la direction la prépare, compté « à traiter à part ».
- Manques signalés (sans commune, sans date de naissance). CSV par commune, date d'envoi notée ; l'ENT n'envoie rien.
- Droit `eleves.exporter` sur l'établissement ; chaque liste affichée laisse une trace au journal.
- L'année des 3 ans se compte depuis la rentrée de l'établissement (août à La Réunion et à Mayotte).

## Non couvert
Profession des responsables (non saisie dans l'ENT) ; registre public d'accessibilité ; constat d'effectifs figé
(forfait communal) ; résultats par section analytique au format OGEC.
