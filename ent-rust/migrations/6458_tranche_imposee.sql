-- 6458 — Tranche imposée à un compte payeur (socle 24, facturation par payeur, `05_PAYEUR_FACTURATION.md` §4.5).
--
-- La direction ou la comptabilité retient pour un compte et une année un quotient qui l'emporte sur le quotient saisi : la
-- grille s'applique alors à cette valeur. Motif obligatoire ; retrait tracé, jamais de suppression. N'agit que sur les calculs
-- à venir. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_fin_tranche_imposee (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    foyer_id UUID NOT NULL,
    annee_scolaire TEXT NOT NULL CHECK (annee_scolaire ~ '^[0-9]{4}-[0-9]{4}$'),
    quotient_centimes BIGINT NOT NULL CHECK (quotient_centimes >= 0),
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 3 AND 300),
    decide_par UUID NOT NULL REFERENCES public.ent_user (id),
    retire_par UUID REFERENCES public.ent_user (id),
    retire_le TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fin_tranche_imposee_foyer_fk FOREIGN KEY (etablissement_id, foyer_id)
        REFERENCES public.ent_foyer (etablissement_id, id),
    CONSTRAINT ent_fin_tranche_imposee_retrait_chk CHECK ((retire_le IS NULL) = (retire_par IS NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_tranche_imposee_en_cours_uq
    ON public.ent_fin_tranche_imposee (etablissement_id, foyer_id, annee_scolaire) WHERE retire_le IS NULL;
SELECT public.ent_rls_poser(ARRAY['ent_fin_tranche_imposee']);
