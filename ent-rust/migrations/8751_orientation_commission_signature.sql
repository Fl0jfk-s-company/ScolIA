-- 8751 — Socle 23 §9.5 à §9.7 (restes B8 et B9). Additive et rejouable.
-- Redoublement antérieur inconnu : jamais lu comme « non », la direction le déclare (R-B32).
-- Décision signée par délégation : la mention est figée au moment de la décision.
-- Commission d'appel : accès borné d'un membre sans compte (R-B33) et pièces transmises sous pli.

ALTER TABLE public.orn_redoublement ADD COLUMN IF NOT EXISTS deja_redouble BOOLEAN;
ALTER TABLE public.orn_redoublement ADD COLUMN IF NOT EXISTS verification TEXT CHECK (length(verification) <= 500);

ALTER TABLE public.orn_decision ADD COLUMN IF NOT EXISTS signature_mention TEXT CHECK (length(signature_mention) <= 400);

ALTER TABLE public.orn_appel_piece ADD COLUMN IF NOT EXISTS sous_pli BOOLEAN NOT NULL DEFAULT false;

ALTER TABLE public.orn_commission_membre ADD COLUMN IF NOT EXISTS courriel TEXT CHECK (length(courriel) <= 254);
ALTER TABLE public.orn_commission_membre ADD COLUMN IF NOT EXISTS envoye_le TIMESTAMPTZ;
ALTER TABLE public.orn_commission_membre ADD COLUMN IF NOT EXISTS code_compteur SMALLINT NOT NULL DEFAULT 0;
ALTER TABLE public.orn_commission_membre ADD COLUMN IF NOT EXISTS code_expire_le TIMESTAMPTZ;
ALTER TABLE public.orn_commission_membre ADD COLUMN IF NOT EXISTS code_essais SMALLINT NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS public.orn_commission_consultation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    membre_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_commission_consultation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_commission_consultation_membre_fk FOREIGN KEY (etablissement_id, membre_id)
        REFERENCES public.orn_commission_membre (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS orn_commission_consultation_membre_idx
    ON public.orn_commission_consultation (etablissement_id, membre_id);
SELECT ent_rls_poser(ARRAY['orn_commission_consultation']);
