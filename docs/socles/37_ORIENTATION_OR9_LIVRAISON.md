# Socle 37, lot OR9 : devenir des anciens élèves — livraison

Conception : `37_ORIENTATION.md` §13 ; ORI-330 à 336, R-OR22, R-OR27, R-OR30.

## Ce qui est fait
**Migration 2752** : 2 tables `ent_ori_*` (RLS, gardes SQL, aucune colonne JSON).
- **Devenir** (ORI-330, 331) : situation **codée** (études supérieures, lycée, apprentissage, emploi, service civique, recherche, autre, inconnue), formation et UAI facultatifs, **source** et date (ND-03 corrigé) ; une ligne par élève et année de référence. **Déduction automatique** réservée aux gestionnaires : inscription Affelnet confirmée → lycée ; admission acceptée → études supérieures ; rejouable, **jamais par-dessus une situation connue ni effacée**. Saisie par le secrétariat ou déclaration de l'ancien élève (compte élève) ; **une déclaration de l'élève ne remplace jamais une saisie du secrétariat** (R-OR30).
- **Consentements** (ORI-334) : recontact pour intervenir, questionnaire de devenir ; donnés et retirés par l'ancien élève seul, datés ; la liste des consentants (gestionnaires) ne contient que les consentements actifs.
- **Effacement** (ORI-336) : par l'ancien élève seul ; la situation devient « inconnue », formation et UAI sont vidés ; **définitif**, aucune réinsertion automatique ni saisie ultérieure.
- **Indicateurs** (ORI-335) : direction seule, agrégés par situation, **effectifs inférieurs à 5 masqués** (R-OR27), pas de total ni de détail par élève.
- Événement `devenir.situation` (identifiant de l'élève seulement).

**Routes** : 7 sous `/orientation/devenir…` et `/orientation/anciens/…`. Aucune page publique (R-OR22).

## Choix par défaut (D-069)
1. **Questionnaire envoyé aux anciens par lien nominatif** (ORI-332, 333, R-OR31) : dépend des socles 18 et 7, absents ; ce lot fournit la liste des consentants et la déclaration par le compte de l'ancien élève.
2. **Reprise des situations M17 de Next.js** (ORI-362) : non faite (lecture seule du Next.js, hors périmètre de ce lot).
3. Réseau d'anciens : uniquement le consentement daté ; aucune autre donnée conservée.
4. Les familles de majeurs ne lisent rien (R-OR23) ; un devenir de mineur est lisible par sa famille.
