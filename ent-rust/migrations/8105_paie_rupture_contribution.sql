-- 8105 — Socle 49 (paie), RH19 : indemnité de rupture supra-légale et contribution patronale sur la rupture conventionnelle
-- et la mise à la retraite (CSS, art. L137-12). Le solde garde la ventilation calculée : part soumise à la seule CSG et CRDS,
-- part soumise à cotisations, assiette de la contribution. Les anciens soldes restent à zéro (comportement inchangé).
-- Le taux est déposé à l'état « saisi » : une seconde personne le valide. Rejouable.

ALTER TABLE public.ent_paie_solde_sortie
    ADD COLUMN IF NOT EXISTS indemnite_conventionnelle_centimes BIGINT NOT NULL DEFAULT 0
        CHECK (indemnite_conventionnelle_centimes >= 0),
    ADD COLUMN IF NOT EXISTS part_csg_seule_centimes BIGINT NOT NULL DEFAULT 0 CHECK (part_csg_seule_centimes >= 0),
    ADD COLUMN IF NOT EXISTS part_soumise_centimes BIGINT NOT NULL DEFAULT 0 CHECK (part_soumise_centimes >= 0),
    ADD COLUMN IF NOT EXISTS contribution_assiette_centimes BIGINT NOT NULL DEFAULT 0
        CHECK (contribution_assiette_centimes >= 0),
    ADD COLUMN IF NOT EXISTS droit_pension_retraite BOOLEAN NOT NULL DEFAULT false;

WITH v (code, cle, valeur, unite, source_texte) AS (
    VALUES
    ('contribution_rupture_taux', '', 400000, 'millioniemes', 'À CONFIRMER par l''expert paie : contribution patronale sur la part exonérée des indemnités de rupture conventionnelle et de mise à la retraite (CSS, art. L137-12), 40 % à compter du 1er janvier 2026 (LFSS 2026), 30 % auparavant.')
)
INSERT INTO public.ent_paie_parametre
    (id, code, cle, idcc, version, valeur, unite, du, au, source_texte, source_url, etat, saisi_par, saisi_le)
SELECT gen_random_uuid(), v.code, v.cle, NULL, 1, v.valeur, v.unite, DATE '2026-01-01', NULL, v.source_texte, NULL, 'saisi',
       'ScolIA - reprise des valeurs légales', TIMESTAMPTZ '2026-12-29 09:00:00+00'
FROM v
WHERE NOT EXISTS (
    SELECT 1 FROM public.ent_paie_parametre p
    WHERE p.code = v.code AND p.cle = v.cle AND p.idcc IS NULL
);
