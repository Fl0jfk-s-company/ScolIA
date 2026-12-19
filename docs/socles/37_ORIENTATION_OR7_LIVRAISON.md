# Socle 37, lot OR7 : Parcoursup (vœux déclarés, fiche Avenir, avis du chef) — livraison

Conception : `37_ORIENTATION.md` §11 ; ORI-240 à 255, R-OR12, R-OR17 à R-OR19.

## Ce qui est fait
**Migration 2748** : 4 tables `ent_ori_*` (RLS, gardes SQL, aucune colonne JSON).
- **Vœux déclarés** (ORI-241, 242) : par l'**élève** seul, **facultatifs** (R-OR17, aucun écran ne les présente comme obligatoires), type de formation, libellés, 30 au plus ; retirables tant qu'aucun avis du chef n'est validé dessus ; lisibles par l'élève, l'équipe habilitée et la famille d'un mineur.
- **Fiche Avenir** (ORI-244 à 253, 255) : appréciations par champ du **référentiel annuel chargé** (RG-O13), rédigées par le professeur principal de l'élève ou un gestionnaire (la dernière saisie fait foi) ; états **brouillon → validée → reportée → figée** ; **contrôle de contenu à la validation** : aucun terme de vie scolaire, santé, dispositif, accompagnement ni sanction (R-OR19, liste déterministe testée, détail rendu à l'équipe) ; correction après report = **nouvelle version avec motif** et rappel « à reporter aussi dans Parcoursup » ; **figeage à la date limite** du calendrier, brouillons restants comptés ; tableau d'avancement (PP : ses classes seulement). **ScolIA prépare et trace le report, il ne transmet rien** (R-OR12).
- **Avis du chef** (ORI-247, 248) : par vœu déclaré, valeur du référentiel annuel, proposé par l'équipe, **validé par la direction seule** ; une valeur qui **exige une relecture** (réservé, défavorable) se valide **un par un** avec attestation de relecture (garde SQL comprise) ; la validation **en lot** laisse ces avis à relire (R-OR18) ; un avis validé est définitif.
- **Lecture par l'élève et la famille** : seulement à partir de la date nationale `fiche_avenir_consultable` du calendrier (R-OR18) ; sans les alertes ni les rappels internes ; **la famille d'un élève majeur, ou de naissance inconnue, ne lit rien** (R-OR23, pas de mécanisme de partage dans ce lot).
- Événements `parcoursup.voeu_declare`, `.fiche_brouillon`, `.fiche_validee`, `.fiche_reportee`, `.fiches_figees`, `.avis_valide` (identifiants seulement).

**Droits** : élève (vœux), `orientation.gerer` et professeur principal (fiche, avis proposés), direction (`orientation.parametrer` : validation des avis), famille d'un mineur (lecture datée). **Routes** : 12 sous `/orientation/parcoursup/…`.

## Choix par défaut (D-069)
1. **Pas de pré-remplissage** depuis les appréciations validées du socle 21 ni l'avis du conseil du socle 23 (ports absents) : saisie à la main ; la liste des sources interdites reste garantie par le contrôle de contenu.
2. Le contrôle de contenu du socle 13 (CD-49) est remplacé par une **liste de termes déterministe** (jetons exacts et radicaux) ; à confier au 13 quand son port existera.
3. Pas de co-rédaction à deux professeurs principaux (la dernière saisie fait foi), pas de demande d'accès anticipée (ORI-254), pas de pré-contrôle de remontée (ORI-256).
4. Partage des vœux et de la fiche avec la famille d'un **majeur** : à ouvrir avec un geste de l'élève (lot carnet).
