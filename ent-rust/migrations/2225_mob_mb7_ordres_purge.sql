-- Socle 11, lot MB7 : ordres de purge à distance (11_MOBILE.md §12.3, §12.7). Un ordre vise une session ou un appareil ;
-- le téléphone efface puis confirme. Conservés : ils se rejouent après une restauration (CMO-57).

CREATE TABLE IF NOT EXISTS public.ent_mob_ordre_purge (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    session_id UUID,
    appareil_id UUID REFERENCES public.ent_mob_appareil (id) ON DELETE CASCADE,
    motif TEXT NOT NULL CHECK (motif IN
        ('perte', 'revocation', 'demande_personne', 'fin_fonction', 'securite')),
    ordonne_par UUID,
    ordonne_le TIMESTAMPTZ NOT NULL,
    confirme_le TIMESTAMPTZ,
    CONSTRAINT ent_mob_ordre_purge_cible_ck CHECK (session_id IS NOT NULL OR appareil_id IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS ent_mob_ordre_purge_attente_idx
    ON public.ent_mob_ordre_purge (etablissement_id, user_id) WHERE confirme_le IS NULL;

SELECT ent_rls_poser(ARRAY['ent_mob_ordre_purge']);
