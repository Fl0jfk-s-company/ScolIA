# Socle 37, lot OR5 : Affelnet (campagne, vœux, liste de saisie, résultats, inscription) — livraison

Conception : `37_ORIENTATION.md` §10, §24.1 (OR5 et OR6 réunis) ; ORI-200 à 219, R-OR11 à R-OR16, R-OR30.

## Ce qui est fait
**Migration 2746** : 5 tables `ent_ori_aff_*` (RLS, gardes SQL, aucune colonne JSON).
- **Campagne** (ORI-200) : une par année ; **nombre maximal de vœux paramétré** (1 à 30, 10 par défaut), jamais codé ; effectifs (élèves avec vœux, saisis, saisies demandées, affectés, liste supplémentaire, non affectés, affectés non inscrits). Les dates (fenêtres, résultats, inscription) viennent du calendrier daté de l'OR1.
- **Vœux** (ORI-202, 203) : rang et formation du catalogue ; préparés par l'**équipe** (direction, secrétariat, professeur principal) ou **déclarés par la famille** (copie facultative de son téléservice) ; un vœu par rang et par formation ; la famille ne retire que ce qu'elle a déclaré ; un vœu qui change **lève la coche « saisi »** (à refaire). Vœu vers le **privé** : démarche directe signalée puis suivie (ORI-208, R-OR15).
- **Liste de saisie** (ORI-204, 206, 207, 218) : élèves avec vœux ou dont la famille demande la saisie, **avec ce qui manque** (aucun vœu, code BCN, UAI) ; « saisi dans Affelnet le … » horodaté et attribué ; correction **motivée** ; **trace en ajout seul**. ScolIA ne transmet rien (R-OR12).
- **Résultats par tour** (ORI-211, 213, 215, 217) : affecté (formation), liste supplémentaire (**rang saisi**, aucun barème, R-OR13), non affecté ; le dernier fait foi, l'historique reste (R-OR14) ; **la famille ne voit le résultat du secrétariat qu'à la date nationale** `affelnet_resultats` du calendrier (R-OR16) ; sa **déclaration** est marquée « déclarée par la famille », n'écrase jamais une saisie du secrétariat, se confirme (R-OR30) ; inscription effective déclarée une fois (famille ou secrétariat) ; liste des **affectés non inscrits**.
- Événements `affectation.campagne_creee`, `.saisie_demandee`, `.saisi`, `.resultat`, `.inscrit` (identifiants seulement).

**Droits** : `orientation.gerer` (direction, secrétariat), professeur principal (vœux), responsable légal pour ses enfants. **Routes** : 15 sous `/orientation/affectation/…`.

## Choix par défaut (D-069)
1. **Port du socle 23 (`voeux_definitifs`) absent** : pas de préparation automatique des vœux ni de contrôle de cohérence vœu/décision (ORI-201, 205, R-OR11) ; à ajouter avec le port B8. Les vœux sont saisis par l'équipe ou déclarés.
2. Pas d'import tableur des résultats (ORI-212), pas de relance (ORI-210), pas de pièces particulières (ORI-209, socle 7), pas d'inscription reçue du socle 3 (ORI-216) : lots suivants.
3. Pas de préparation du second tour au-delà de la saisie d'un résultat de tour 2 ou 3.
