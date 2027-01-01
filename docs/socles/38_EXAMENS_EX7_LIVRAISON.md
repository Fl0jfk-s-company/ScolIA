# Socle 38, lot EX7 (version allégée) : sujets confidentiels — livraison

Conception : `38_EXAMENS.md` §9 ; EXA-170 à 179 ; R-EX14.

## Ce qui est fait
**Migration 2766** : `ent_exa_sujet`, `ent_exa_sujet_auteur`, `ent_exa_sujet_acces`, `ent_exa_sujet_impression` (RLS, gardes SQL).
- **Dépôt** (EXA-170) par la gestion ou un auteur désigné : une version par variante (standard, agrandi, police adaptée, braille, secours). ScolIA ne garde que la **référence** de l'objet (socle 7) et son empreinte SHA-256 ; le contenu d'une version ne change jamais (garde SQL).
- **Accès** : gestion et auteurs seulement ; élèves, familles et autres professeurs refusés. **Chaque ouverture et téléchargement est journalisé** (journal en ajout seul, garde SQL). Les routes rendent la référence, jamais le contenu : aucune prévisualisation par l'IA (R-EX14).
- **Validation** par la gestion (l'auteur ne valide pas son sujet), **gel** des sujets validés d'une épreuve, **compromission** définitive avec indication d'une variante de secours validée (EXA-178). Transitions gardées en base : déposé, validé, gelé ; compromis depuis tout état.
- **Lot d'impression** (EXA-175) : exemplaires par salle et par variante depuis le placement et les mesures (« agrandissement_sujets », « police_adaptee »), puis trace « imprimé le … par … » réservée aux sujets validés ou gelés.
- Événements `examens.sujet_depose`, `.sujet_valide`, `.sujet_gele`, `.sujet_imprime`, `.sujet_compromis`.

**Routes** : 11. **Droits** : `examens.session_gerer`, plus les auteurs désignés pour le dépôt, la liste et l'ouverture.

## Choix par défaut (D-069)
1. Le gel est un geste explicite ; le gel automatique à J-2 viendra avec le planificateur.
2. Le dépôt du fichier lui-même (socle 7) n'est pas branché : on enregistre une référence et une empreinte.
3. Pas encore de publication du sujet et du corrigé après l'épreuve, ni d'alerte directe à la direction (l'événement `sujet_compromis` la porte), ni de comptage des exemplaires excédentaires.
4. Les sujets d'examens nationaux restent hors ScolIA (EX14).

## Vérifications locales
Test `ent-db` EX7 (droits, gardes, auteurs, versions, journal d'accès, validation, gel, impression, lot, compromission), registre des données, couverture des migrations et compteur RLS verts sur PostgreSQL 16 ; clippy `-D warnings` propre sur `ent-db` et `ent-api`.

## Suite (2026-12-31) : dépôt réel du fichier

- Le PDF du sujet ou du corrigé se dépose dans ScolIA (`POST /examens/epreuves/{id}/sujets/fichier`), contrôlé par la politique des fichiers ; l'empreinte est calculée par le serveur et l'objet porte l'identifiant de la version.
- Téléchargement par lien court (`/examens/sujets/{id}/lien` ; publiés : `/examens/mes-sujets-publies/{id}/lien`), chaque fois inscrit au journal d'accès. Un lien ne peut désigner que le fichier déposé pour cette version.
- Une version saisie par référence avant ce lot n'a pas de fichier à télécharger.

Restent : banque de sujets ; téléchargement depuis les applis mobiles.
