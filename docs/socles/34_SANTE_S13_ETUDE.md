# Socle 34 santé, lot S13 « articulation LIEN / Esculape, DMP » : note d'étude

**Date :** 2026-12-27. **Statut :** étude seulement, aucun code d'interface.
**Sources :** conception `34_SANTE.md` (§0, §5, §6, §14, §24.1) lue dans l'historique git (commit `54751ea744`, fichier **absent de la branche de travail**). Les mentions [V] / [NV] sont celles de la conception ; les sources officielles n'ont pas été revérifiées pour cette note.

## Faits

- Les infirmiers de l'Éducation nationale utilisent le logiciel LIEN et les médecins Esculape, non interconnectés ; portail commun « Diapason » (rapport AN n° 1228 ; réponse au Sénat du 23/08/2018) [V dans la conception].
- La circulaire 2015-119 demande à l'infirmier de tracer ses actes « dans l'application numérique prévue à cet effet » [V].
- Versement au DMP des visites (L541-1) et du dépistage de la 12e année : avec l'accord du représentant légal ou de l'élève majeur [V].
- Aucune API publique connue pour LIEN ou Esculape [NV].
- Décisions appliquées : ScolIA n'est pas un second dossier de soins dans le public ; N-2 désactivé par défaut en EPLE (R-S31, Q-S7) ; aucune interface DMP avant décision.
- Existant dans le code : registre des mouvements affiché à `/web/sante/registre` (lecture tracée), que l'infirmière peut recopier (SAN-304, « aucun fichier ») ; export CSV d'inspection `GET /sante/registre/export`, sans motif ni soin. Cet export n'est pas un format d'import LIEN.

## Recommandation

N'écrire aucune interface. Pour le public : N-1, recopie à l'écran. Rouvrir le sujet seulement si une spécification d'échange officielle est obtenue ou si un établissement pilote exprime le besoin précis. Aucune double saisie imposée.

## Questions ouvertes

1. Existe-t-il un format d'import ou d'échange officiel pour LIEN ou Esculape ? À demander à l'académie du pilote.
2. LIEN et Esculape sont-ils utilisés dans le privé sous contrat ? (hypothèse non vérifiée ; DPO, Q-S6).
3. Arrêté de création et hébergement de LIEN / Esculape [NV].
4. La recopie manuelle est-elle acceptée par les infirmières du public ? À valider en pilote.
5. DMP : conditions d'accès pour un éditeur tiers non étudiées ; l'enregistrement de l'accord (SAN-260) relève de N-2, donc après l'hébergement HDS.
6. Le lot dépend de S5 (cabinet N-2, non livré) et du socle 9 dans la conception.
