-- 7745 — Socle 51, lot PBA5 (suite) : réglage de l'établissement (seuil d'assiduité des boursiers, délais), réponse écrite de
-- l'étudiant à la demande de justificatif, information préalable de l'étudiant porté sur la liste CROUS (R-PBA42, PBA-266),
-- destinataires désignés par l'étudiant majeur (PBA-160). Aucune colonne JSON ni tableau. Additive et rejouable.

-- ───────────────────────── 1. Réglage d'établissement (S-5100, S-5101) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_postbac_reglage_bourse (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    seuil_presence_pct INTEGER NOT NULL DEFAULT 80 CHECK (seuil_presence_pct BETWEEN 1 AND 100),
    periode_jours INTEGER NOT NULL DEFAULT 30 CHECK (periode_jours BETWEEN 7 AND 366),
    delai_justificatif_jours INTEGER NOT NULL DEFAULT 8 CHECK (delai_justificatif_jours BETWEEN 1 AND 60),
    delai_information_jours INTEGER NOT NULL DEFAULT 8 CHECK (delai_information_jours BETWEEN 0 AND 60),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par_user_id UUID NOT NULL
);

-- ───────────────────────── 2. Réponse écrite de l'étudiant (PBA-154) ─────────────────────────
ALTER TABLE public.ent_postbac_justificatif_demande ADD COLUMN IF NOT EXISTS reponse_texte TEXT
    CHECK (reponse_texte IS NULL OR char_length(reponse_texte) BETWEEN 1 AND 2000);

-- ───────────────────────── 3. Information préalable (R-PBA42) ─────────────────────────
-- Rattachée au fait (liste, étudiant, nature, date) et non à la ligne : une ligne retirée puis remise à l'identique garde sa trace,
-- un fait différent exige une nouvelle information.
CREATE TABLE IF NOT EXISTS public.ent_postbac_info_crous (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    liste_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('defaut_assiduite', 'abandon', 'reorientation', 'alternance', 'absence_examen')),
    date_fait DATE NOT NULL,
    canal TEXT NOT NULL CHECK (canal IN ('application', 'courrier', 'main_propre')),
    informe_le DATE NOT NULL,
    delai_jours INTEGER NOT NULL CHECK (delai_jours BETWEEN 0 AND 60),
    repondre_avant DATE NOT NULL,
    informe_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    observation TEXT CHECK (observation IS NULL OR char_length(observation) BETWEEN 1 AND 2000),
    observation_le TIMESTAMPTZ,
    CONSTRAINT ent_postbac_info_crous_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_postbac_info_crous_fait_uq UNIQUE (etablissement_id, liste_id, eleve_id, nature, date_fait),
    CONSTRAINT ent_postbac_info_crous_liste_fk FOREIGN KEY (etablissement_id, liste_id)
        REFERENCES public.ent_postbac_liste_crous (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_postbac_info_crous_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE OR REPLACE FUNCTION public.ent_trg_postbac_info_crous() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'information CROUS : suppression interdite (procédure contradictoire tracée)';
    END IF;
    IF NEW.liste_id IS DISTINCT FROM OLD.liste_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.nature IS DISTINCT FROM OLD.nature OR NEW.date_fait IS DISTINCT FROM OLD.date_fait
       OR NEW.informe_le IS DISTINCT FROM OLD.informe_le OR NEW.canal IS DISTINCT FROM OLD.canal
       OR NEW.informe_par_user_id IS DISTINCT FROM OLD.informe_par_user_id
       OR (OLD.observation IS NOT NULL AND NEW.observation IS DISTINCT FROM OLD.observation) THEN
        RAISE EXCEPTION 'information CROUS : elle ne se réécrit pas';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_postbac_info_crous_figee ON public.ent_postbac_info_crous;
CREATE TRIGGER ent_postbac_info_crous_figee BEFORE UPDATE OR DELETE ON public.ent_postbac_info_crous
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_postbac_info_crous();

-- ───────────────────────── 4. Destinataires désignés par l'étudiant majeur (PBA-160) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_postbac_designation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    user_id UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE CASCADE,
    designe_par_user_id UUID NOT NULL,
    designe_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    revoque_le TIMESTAMPTZ,
    CONSTRAINT ent_postbac_designation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_postbac_designation_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_postbac_designation_active_uq
    ON public.ent_postbac_designation (etablissement_id, eleve_id, user_id) WHERE revoque_le IS NULL;

SELECT ent_rls_poser(ARRAY['ent_postbac_reglage_bourse', 'ent_postbac_info_crous', 'ent_postbac_designation']);
