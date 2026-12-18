# Socle 38, lot EX1 : référentiels, calendrier daté, règles — livraison

Branche `claude/project-thread-xf0mhz`, partie d'`origin/ENT`, le 2026-12-04. Conception : `38_EXAMENS.md` §20.1, §24, §26.3 (ajoutée à ce lot avec `PERSONAS_38.md`, jusque-là sur `ent-socle-37-38-conception`).

## Ce qui est fait
**Migration 2760** : 4 tables avec RLS et gardes SQL (voir `MIGRATIONS.md`).
- **Mesures d'aménagement** (EXA-102) : 11 préréglages aux codes du catalogue du socle 35, chargés une fois par établissement ; ajout de mesures propres ; archivage et rétablissement, jamais de suppression ni de changement de code. Aucun diagnostic (R-EX11).
- **Calendrier national** (EXA-101, R-EX2) : nature contrôlée, **source obligatoire**, date et heure facultative ; une date corrigée est une nouvelle ligne qui retire l'ancienne dans la même transaction (R-EX5) ; une ligne ne se réécrit ni ne se supprime.
- **Règles de l'établissement** (EXA-104) : retardataires (60 min), correction de ses élèves, anonymat par défaut, gel des sujets (J-2), simulation du DNB pour les familles (non), copie des convocations au parent d'un majeur (oui), rappels de signature (J-7, J-2) ; version optimiste, bornes contrôlées.
- **Certifications** (EXA-106) : Pix, ASSR 1 et 2, ASNS, PSC1 préchargés, certifications libres, archivage.
- Événements `examens.calendrier_maj`, `examens.regles_maj`, `examens.referentiel_maj` (agrégat `Examen`, enveloppe neutre).

**Droits** : `examens.session_gerer` (direction, administratif : mesures et calendrier) ; `examens.parametrer` (direction : règles, certifications). L'administrateur technique n'en a aucun.

**Routes** : 10 sous `/examens/*` (inventaire de `separation.rs`).

## Choix par défaut (D-069)
1. Le responsable des examens (mission du socle 6, EXA-100) n'est pas encore un titulaire du droit : direction et secrétariat seulement, la mission viendra avec le lot EX2.
2. Préréglages créés par établissement (pas de ligne globale) : plus simple pour la RLS stricte.
3. Le mode « doublon » (EXA-488, migration 2777) vient avec les sessions (EX2).

## Reste (EX2 et suivants)
Sessions, épreuves, publics, candidats ; trames (EXA-105) ; gabarits.
