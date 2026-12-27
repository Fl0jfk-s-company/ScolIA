# Socle 51 : restes du post-bac (L36)

**Date :** 2026-12-27. **Branche :** `claude/postbac-l36-restes`, empilée sur la PR 770. **Migration :** 7763.

## Livré
| Sujet | Ce qui change |
|---|---|
| Plannings de colles | Un élève protégé n'est plus nommé sur les plannings imprimés du personnel (il est compté : « 1 non nommé(s) »), sauf pour qui a le droit de le voir. Le planning de l'étudiant est inchangé. |
| « Mon BTS » | Un compte d'élève sans dossier BTS reçoit une liste vide au lieu d'une erreur. |
| Listes CROUS (PBA-158) | Effacées après la durée de conservation (3 ans par défaut, réglable de 1 à 10 ans), avec lignes, informations et demandes de justificatif. Passage horaire. Les fichiers joints sont détruits du stockage ; un échec est repris par le passage quotidien. Une pièce jointe doit être un fichier déposé sous `postbac-crous/`. Un gel ou une demande de droit ouverte sur un étudiant retient les listes et demandes qui le nomment. |
| Attestation d'assiduité (PBA-161) | En libre-service pour la famille d'un élève mineur ou l'élève majeur : année en cours, demi-journées sans motif légitime, jours dispensés exclus. L'établissement peut la fermer (réglage du libre-service). La scolarité existait déjà. |

## Non fait
- Aide par IA pour préparer la liste CROUS (PBA-156), facultative : non codée.
- Aucun écran ni route ne dépose encore de pièce CROUS : une liste ou une réponse n'a de pièce jointe que si un dépôt est ajouté (fichiers sous `postbac-crous/`).
- L'attestation couvre seulement l'année en cours.
- Android et iOS : aucun changement (le libre-service des documents n'y est pas concerné par ce lot).
