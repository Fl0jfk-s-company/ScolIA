# Socle 23 : contenu du bulletin réglable

Source : audit « bulletins et documents » du 2026-12-23 (partie 2) et points EQ006 et EQ017.

## Ce qui est fait

- **Réglage par type de classe** (collège, lycée général et technologique, lycée professionnel, post-bac), avec des
  valeurs par défaut : rien à régler pour démarrer. Écran web `/web/evaluations/bulletins/reglages`, droit
  `bulletins.publier`, aperçu PDF d'un élève fictif.
- **Type d'une classe** déduit de son niveau, corrigeable à la main.
- **Cases** : matières (affichée, sans moyenne, masquée, ordre), regroupement par pôle, professeur, professeur
  principal, coefficients, moyenne de classe, plus basse et plus haute, moyenne générale, rang, évolution, absences,
  retards, appréciation générale, mentions, mises en garde, avis d'orientation (jamais, dernière période, toutes),
  signature, phrase de bas de page, bulletin sans note.
- **Figement** : ce qui n'est pas coché n'entre pas dans le contenu enregistré. PDF, web et applications montrent donc la
  même chose ; un bulletin déjà généré ne change pas. Les bulletins antérieurs gardent l'ancienne mise en page.
- **Présentation** : les trames du lot B5, avec l'habillage des documents de l'établissement (style, couleur, logo).
- **Rubriques hors notes**, une case chacune, masquées quand il n'y a rien à montrer : compétences (éléments
  travaillés par matière ; bilan de fin de cycle validé, à la dernière période), projets (rattachement de l'élève sur la
  période), stages (conventions non annulées qui recoupent la période), attestations (certifications réussies sur la
  période), accompagnements (PAP, PPS, PPRE, ULIS). Les accompagnements sont **décochés par défaut** et imprimés sur le
  seul exemplaire de la famille ; le PAI, protocole de santé, et les demandes MDPH en cours n'y figurent jamais.
- **Coefficients par classe** : saisie sur la même page (`matieres.gerer`), sur le mécanisme daté existant.
- **EQ006** : absences en demi-journées, comme la vie scolaire, au bulletin, au conseil et dans les livrets.
- **EQ017** : l'alerte « évaluation jamais publiée » couvre les cours de groupe et nomme le professeur.

## Limites connues

- Appréciation de la vie scolaire (CPE) et appréciation du tuteur de stage : la trame les imprime, aucune donnée
  validée ne les fournit encore. Pas d'appréciation par projet non plus.
- Positionnements par compétence non imprimés : seuls les éléments travaillés et le bilan de fin de cycle le sont.
- « Bulletin sans note » imprime les matières et les appréciations, sans positionnement.
- Signature : nom et qualité seulement, pas d'image.
- Un duplicata reprend le contenu figé avec l'habillage en vigueur le jour de sa délivrance.
- EQ017 : pas encore de marque « volontairement non comptée ».
- Migration `6470_bulletins_reglages.sql`.
