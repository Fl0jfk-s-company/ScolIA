-- 456 — Socle 10 (emploi du temps), lot T6 : RLS d'établissement des contraintes d'établissement (450), des campagnes, des
-- vœux et de leur journal (451). Même politique que 452 à 455 (`ent_rls_poser`, définie en 580) ; placée juste après 455.
-- Idempotent.

SELECT ent_rls_poser(ARRAY['ent_edt_contrainte_etab', 'ent_edt_voeu_campagne', 'ent_edt_voeu', 'ent_edt_voeu_journal']);
