# Socle 34 santé, lot S8 « Crises sanitaires et évictions » : livraison

**Conception de référence :** `34_SANTE.md` §10.13, §14.13 ; SAN-280 à SAN-286 ; CS-40 à CS-42.
**Migration :** `6440_sante_s8_crises` (réserve 6410–6489 du socle 34, au-dessus de 6434) ; `MIGRATION_TAG` passe à 6440.

## Ce que fait le lot

| Besoin | Ce que fait ScolIA |
|---|---|
| Déclarer une situation (SAN-280) | Épidémie, cas grave, canicule, intoxication alimentaire, autre ; une seule ouverte par nature ; direction ou cercle de soins. |
| Décompte agrégé (SAN-281, CS-40) | Cas par niveau et par jour, guéris, évictions ouvertes : des **nombres**. **La liste nominative n'est servie qu'au cercle de soins**, tracée avant d'être servie. |
| Cas (cercle seul) | Un élève une fois par situation, un seul cas index, guérison datée une fois. |
| Contacts pour l'ARS (SAN-282, CS-41) | Sur demande référencée : élèves partageant une classe, un groupe ou une chambre d'internat avec le cas sur la fenêtre (14 jours par défaut, 30 au plus). **Le cas n'est jamais dans la liste.** La trace garde référence, nombre et auteur, jamais la liste. |
| Éviction (SAN-283, CS-42) | Cause (liste fermée), début, fin prévue, certificat requis ou non. L'appel reçoit une **dispense de présence sans cause, sans lien vers la santé**. Le retour exige le certificat s'il est requis et clôt la dispense. Une éviction ouverte par élève. |
| Élèves à consigne pour un risque (SAN-285) | Canicule : consignes de chaleur (catalogue fermé), pour la direction et le cercle. |
| Clore (SAN-286) | Refusée tant qu'une éviction de la situation n'a pas de retour ; fige un bilan agrégé ; jamais rouverte. |

## Défense en base

Quatre tables avec RLS, clés composites, aucune cascade, déclencheurs : situation (clôture seule, une fois), cas (guérison seule, une fois), éviction (fin prévue et retour, retour une fois), exports (ajout seul). Aucune suppression.

## Routes

`GET/POST /sante/crises`, `GET /sante/crises/{id}/decompte`, `POST /sante/crises/{id}/cas`, `POST .../cas/{cas}/guerison`, `POST .../cas/{cas}/contacts`, `GET /sante/crises/{id}/a-risque`, `POST /sante/crises/{id}/cloture`, `GET/POST /sante/evictions`, `POST /sante/evictions/{id}/retour`. `no-store`, fermées en N-0, aucun contrôle de rôle dans `ent-api`.

## Défauts prudents (D-069)

- **Pas de nouvelle action de droits** (le fichier du catalogue est partagé par tous les fils) : la direction pilote par `sante.module.gerer`, le cercle de soins porte les données nominatives. À reprendre en `sante.crise.piloter`, `sante.crise.contacts` et `sante.evictions.gerer` quand le catalogue sera consolidé.
- **Contacts : cercle seul** (la spec admet aussi la direction) : la direction n'a pas accès aux cas, donc ne peut désigner le cas ; elle demande à l'infirmerie.
- **Transport** : pas de table de transport scolaire dans le dépôt ; classes, groupes et internat seulement.
- **Hors lot (S8b)** : courriers types validés par le médecin (diffusion urgence du socle 8, cas index jamais nommé) et trousse PPMS / liste de confinement (socle 14), ports encore absents ; notification de la famille à l'éviction (socle 8).
- **Cause visible du cercle seul** : ni la vie scolaire, ni l'appel, ni la famille ne la lisent (test de source sur l'assiduité).
