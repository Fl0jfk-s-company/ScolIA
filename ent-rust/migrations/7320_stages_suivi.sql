-- 7320 — Socle 39, lot ST3 et ST5 (premier morceau) : lien du tuteur, signalements pendant le stage et évaluation de la
-- période en entreprise (`39_STAGES.md` §13 et §14). Le tuteur n'a pas de compte : un lien personnel (haché) vaut
-- pour la durée du stage plus 15 jours. Sa proposition ne devient un positionnement (source « pfmp », socle 22)
-- qu'après validation du référent. Additive, rejouable, RLS posée.

CREATE TABLE IF NOT EXISTS public.ent_stage_lien_tuteur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    jeton_sha256 TEXT NOT NULL CHECK (length(jeton_sha256) = 64),
    expire_le TIMESTAMPTZ NOT NULL,
    envoye_le TIMESTAMPTZ,
    revoque_le TIMESTAMPTZ,
    cree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_lien_tuteur_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_lien_tuteur_jeton_uq UNIQUE (etablissement_id, jeton_sha256),
    CONSTRAINT ent_stage_lien_tuteur_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_stage_lien_tuteur_contact_fk FOREIGN KEY (etablissement_id, contact_id)
        REFERENCES public.ent_entreprise_contact (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_stage_lien_tuteur_stage_idx ON public.ent_stage_lien_tuteur (etablissement_id, stage_id);

CREATE TABLE IF NOT EXISTS public.ent_stage_signalement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('presence_ok', 'absence', 'retard', 'incident', 'aide', 'protege')),
    auteur TEXT NOT NULL CHECK (auteur IN ('tuteur', 'eleve', 'responsable', 'referent')),
    auteur_user_id UUID,
    jour DATE NOT NULL,
    heure TIME,
    motif TEXT CHECK (motif IS NULL OR char_length(motif) <= 1000),
    etat TEXT NOT NULL DEFAULT 'a_traiter' CHECK (etat IN ('a_traiter', 'traite')),
    traite_par UUID,
    traite_le TIMESTAMPTZ,
    traite_note TEXT CHECK (traite_note IS NULL OR char_length(traite_note) <= 1000),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_signalement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_signalement_traite_chk CHECK ((etat = 'traite') = (traite_le IS NOT NULL)),
    CONSTRAINT ent_stage_signalement_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_stage_signalement_stage_idx
    ON public.ent_stage_signalement (etablissement_id, stage_id, cree_le DESC);
CREATE INDEX IF NOT EXISTS ent_stage_signalement_ouverts_idx
    ON public.ent_stage_signalement (etablissement_id) WHERE etat = 'a_traiter';

CREATE TABLE IF NOT EXISTS public.ent_stage_evaluation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'demandee' CHECK (etat IN ('demandee', 'proposee', 'validee')),
    demandee_par UUID NOT NULL,
    demandee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    commentaire_tuteur TEXT CHECK (commentaire_tuteur IS NULL OR char_length(commentaire_tuteur) <= 2000),
    proposee_le TIMESTAMPTZ,
    bilan_referent TEXT CHECK (bilan_referent IS NULL OR char_length(bilan_referent) <= 2000),
    validee_par UUID,
    validee_le TIMESTAMPTZ,
    CONSTRAINT ent_stage_evaluation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_evaluation_stage_uq UNIQUE (etablissement_id, stage_id),
    CONSTRAINT ent_stage_evaluation_valide_chk CHECK ((etat = 'validee') = (validee_le IS NOT NULL)),
    CONSTRAINT ent_stage_evaluation_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS public.ent_stage_evaluation_ligne (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    evaluation_id UUID NOT NULL,
    element_id UUID NOT NULL,
    ordre INTEGER NOT NULL DEFAULT 0,
    niveau_tuteur TEXT,
    niveau_valide TEXT,
    positionnement_id UUID,
    CONSTRAINT ent_stage_evaluation_ligne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_evaluation_ligne_uq UNIQUE (etablissement_id, evaluation_id, element_id),
    CONSTRAINT ent_stage_evaluation_ligne_eval_fk FOREIGN KEY (etablissement_id, evaluation_id)
        REFERENCES public.ent_stage_evaluation (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_stage_evaluation_ligne_element_fk FOREIGN KEY (etablissement_id, element_id)
        REFERENCES public.cmp_element (etablissement_id, id) ON DELETE RESTRICT
);

SELECT ent_rls_poser(ARRAY[
    'ent_stage_lien_tuteur', 'ent_stage_signalement', 'ent_stage_evaluation', 'ent_stage_evaluation_ligne'
]);
