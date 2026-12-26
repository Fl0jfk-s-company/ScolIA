# Socle 23, lot B11 : livret scolaire du lycée (livraison)

## Implémenté (migration 6946, `/lsl/*`, écran `/web/livret`)

- Appréciation annuelle par cours, rédigée par le professeur du cours (première et terminale, toutes voies sauf CAP), 600 caractères, brouillon ou validée, versions gardées.
- Engagements et responsabilités saisis par la vie scolaire (ajout et retrait tracés).
- Pré-contrôle par classe : moyennes annuelles (règle du contrôle du baccalauréat, voies générale et technologique), appréciations manquantes, avis absent ou non visé. Professeur principal, secrétariat et direction.
- Visa du chef d'établissement sur l'avis arrêté par le conseil ; il tombe si l'avis change ; après le visa, les appréciations sont figées.
- Élève, et responsables d'un élève mineur : avis visible une fois visé, demande d'explication tracée, réponse du chef d'établissement.
- Aide à la saisie (tableur), jamais pour un professeur.
- Droits : `lsl.saisir` (professeur), `lsl.viser` (direction), `lsl.engagements` (direction, CPE).

## Non fait

- Déclaration officielle LSL (BUL-408) : attend la démarche éditeur (D-2).
- Reprise automatique des mandats (socle 46), aide à la rédaction par IA, compétences et Pix dans l'aide à la saisie.
- Applications mobiles ; événements `lsl.*` et notifications.
- Écrans non rejoués au navigateur.
