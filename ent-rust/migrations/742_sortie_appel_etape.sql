-- 742 — Socle 42, lot V6a : appels d'étape, y compris saisis hors ligne puis synchronisés (conception 42 §15.2, VOY-203, CV-41).
-- Un appel d'étape = un fait daté **par l'appareil** (`fait_appareil_le`) et la date de synchronisation (`synchronise_le`),
-- avec une clé générée par l'appareil (`cle_client`) : un renvoi après coupure du réseau ne double rien. Le détail par
-- participant est en lignes (identifiant de participant, jamais un nom). Ajout seul. Additive et rejouable. RLS posée.

CREATE TABLE IF NOT EXISTS public.ent_sortie_appel_etape (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    etape_id UUID NOT NULL,
    cle_client UUID NOT NULL,
    fait_par_user_id UUID NOT NULL,
    fait_appareil_le TIMESTAMPTZ NOT NULL,
    synchronise_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    attendus INTEGER NOT NULL CHECK (attendus >= 0),
    presents INTEGER NOT NULL CHECK (presents >= 0),
    absents INTEGER NOT NULL CHECK (absents >= 0),
    CONSTRAINT ent_sortie_appel_etape_somme_chk CHECK (presents + absents = attendus),
    CONSTRAINT ent_sortie_appel_etape_cle_uq UNIQUE (etablissement_id, sortie_id, cle_client),
    CONSTRAINT ent_sortie_appel_etape_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sortie_appel_etape_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES public.ent_sortie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_sortie_appel_etape_etape_fk FOREIGN KEY (etape_id)
        REFERENCES public.ent_sortie_etape (id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_sortie_appel_etape_idx
    ON public.ent_sortie_appel_etape (etablissement_id, sortie_id, fait_appareil_le);
DROP TRIGGER IF EXISTS ent_sortie_appel_etape_immuable ON public.ent_sortie_appel_etape;
CREATE TRIGGER ent_sortie_appel_etape_immuable BEFORE UPDATE OR DELETE ON public.ent_sortie_appel_etape
    FOR EACH ROW EXECUTE FUNCTION public.ent_sortie_ajout_seul();

CREATE TABLE IF NOT EXISTS public.ent_sortie_appel_etape_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    appel_id UUID NOT NULL,
    participant_id UUID NOT NULL,
    present BOOLEAN NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sortie_appel_etape_ligne_uq UNIQUE (appel_id, participant_id),
    CONSTRAINT ent_sortie_appel_etape_ligne_appel_fk FOREIGN KEY (etablissement_id, appel_id)
        REFERENCES public.ent_sortie_appel_etape (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_sortie_appel_etape_ligne_participant_fk FOREIGN KEY (participant_id)
        REFERENCES public.ent_sortie_participant (id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_sortie_appel_etape_ligne_immuable ON public.ent_sortie_appel_etape_ligne;
CREATE TRIGGER ent_sortie_appel_etape_ligne_immuable BEFORE UPDATE OR DELETE ON public.ent_sortie_appel_etape_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_sortie_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_sortie_appel_etape', 'ent_sortie_appel_etape_ligne']);
