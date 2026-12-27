-- 7591 — Socle 33, lot VI3 : résumés de présence (proposés à l'appel, jamais écrits) et dispositif « suit à distance ».
CREATE TABLE IF NOT EXISTS public.ent_visio_presence_resume (
    etablissement_id  UUID NOT NULL,
    session_id        UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    statut            TEXT NOT NULL,
    minutes           INTEGER NOT NULL,
    deconnexions      INTEGER NOT NULL DEFAULT 0,
    calcule_le        TIMESTAMPTZ NOT NULL,
    transmis_le       TIMESTAMPTZ,
    PRIMARY KEY (etablissement_id, session_id, eleve_id),
    CONSTRAINT ent_visio_presence_statut_chk CHECK (statut IN ('present', 'retard', 'sorti_tot', 'jamais_connecte')),
    CONSTRAINT ent_visio_presence_valeurs_chk CHECK (minutes >= 0 AND deconnexions >= 0),
    CONSTRAINT ent_visio_presence_session_fkey FOREIGN KEY (etablissement_id, session_id)
        REFERENCES public.ent_visio_session (etablissement_id, id) ON DELETE CASCADE
);

-- Dispositif daté, sans motif (R-VI38). Sans ligne de cours : tous les cours de l'élève.
CREATE TABLE IF NOT EXISTS public.ent_visio_distance (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id  UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    du                DATE NOT NULL,
    au                DATE NOT NULL,
    pose_par          UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL,
    leve_le           TIMESTAMPTZ,
    leve_par          UUID,
    CONSTRAINT ent_visio_distance_dates_chk CHECK (au >= du AND au <= du + 366),
    CONSTRAINT ent_visio_distance_levee_chk CHECK ((leve_le IS NULL) = (leve_par IS NULL)),
    CONSTRAINT ent_visio_distance_eleve_fkey FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_visio_distance_etab_id_uniq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_visio_distance_idx ON public.ent_visio_distance (etablissement_id, eleve_id, du);
CREATE TABLE IF NOT EXISTS public.ent_visio_distance_cours (
    etablissement_id  UUID NOT NULL,
    distance_id       UUID NOT NULL,
    cours_id          UUID NOT NULL,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, distance_id, cours_id),
    CONSTRAINT ent_visio_distance_cours_fkey FOREIGN KEY (etablissement_id, distance_id)
        REFERENCES public.ent_visio_distance (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_visio_presence_resume', 'ent_visio_distance', 'ent_visio_distance_cours']);
