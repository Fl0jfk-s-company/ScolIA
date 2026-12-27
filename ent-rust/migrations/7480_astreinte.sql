-- 7480 — Socle 44 : astreinte technique (réglages, semaines, appels, journal ; R-RM36). Additive et rejouable. RLS.
CREATE EXTENSION IF NOT EXISTS btree_gist;

CREATE TABLE IF NOT EXISTS public.ent_materiel_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    astreinte BOOLEAN NOT NULL DEFAULT false,
    relais_minutes INTEGER NOT NULL DEFAULT 15 CHECK (relais_minutes BETWEEN 5 AND 60),
    sms_astreinte BOOLEAN NOT NULL DEFAULT false,
    heure_debut TIME NOT NULL DEFAULT '07:30',
    heure_fin TIME NOT NULL DEFAULT '18:00',
    numeros_utiles TEXT CHECK (numeros_utiles IS NULL OR char_length(numeros_utiles) <= 500),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS public.ent_astreinte_semaine (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    agent_id UUID NOT NULL,
    debut DATE NOT NULL,
    fin DATE NOT NULL,
    telephone_service TEXT CHECK (telephone_service IS NULL OR char_length(telephone_service) <= 40),
    annulee_le TIMESTAMPTZ,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_astreinte_semaine_dates_chk CHECK (fin >= debut AND fin - debut <= 13),
    CONSTRAINT ent_astreinte_semaine_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES public.ent_agent (etablissement_id, id),
    CONSTRAINT ent_astreinte_semaine_sans_chevauchement EXCLUDE USING gist (
        etablissement_id WITH =, daterange(debut, fin, '[]') WITH &&
    ) WHERE (annulee_le IS NULL)
);

CREATE TABLE IF NOT EXISTS public.ent_astreinte_appel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    intervention_id UUID NOT NULL,
    agent_user_id UUID,
    motif TEXT NOT NULL CHECK (motif IN ('astreinte', 'sans_astreinte', 'heures_ouvrees')),
    envoye_le TIMESTAMPTZ NOT NULL,
    relais_apres TIMESTAMPTZ,
    accuse_le TIMESTAMPTZ,
    accuse_par_user_id UUID,
    relais_le TIMESTAMPTZ,
    CONSTRAINT ent_astreinte_appel_uq UNIQUE (etablissement_id, intervention_id),
    CONSTRAINT ent_astreinte_appel_intervention_fk FOREIGN KEY (etablissement_id, intervention_id)
        REFERENCES public.ent_materiel_intervention (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_astreinte_appel_attente_idx
    ON public.ent_astreinte_appel (etablissement_id, relais_apres) WHERE accuse_le IS NULL AND relais_le IS NULL;

-- Journal de l'astreinte, en ajout seul.
CREATE TABLE IF NOT EXISTS public.ent_astreinte_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    action TEXT NOT NULL CHECK (action IN ('reglage', 'appel', 'accuse', 'relais', 'astreinte')),
    objet_id UUID,
    detail TEXT CHECK (detail IS NULL OR char_length(detail) <= 200),
    par_user_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_astreinte_journal_idx ON public.ent_astreinte_journal (etablissement_id, cree_le);
DROP TRIGGER IF EXISTS ent_astreinte_journal_immuable ON public.ent_astreinte_journal;
CREATE TRIGGER ent_astreinte_journal_immuable BEFORE UPDATE OR DELETE ON public.ent_astreinte_journal
    FOR EACH ROW EXECUTE FUNCTION public.ent_sortie_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_materiel_reglage', 'ent_astreinte_semaine', 'ent_astreinte_appel', 'ent_astreinte_journal']);
