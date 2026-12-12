-- 2743 — Socle 37 (orientation), lot OR2 (b) : intervenants extérieurs et participations.
-- Réf. : docs/socles/37_ORIENTATION.md §7.3, §7.4, §23, R-OR5, R-OR6, R-OR10. Additive et rejouable.
-- Un intervenant n'a pas de compte et ne voit aucune donnée d'élève (R-OR6) ; le lien nominatif du socle 7 viendra plus tard.

CREATE TABLE IF NOT EXISTS public.ori_intervenant (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nom TEXT NOT NULL CHECK (char_length(btrim(nom)) BETWEEN 1 AND 150 AND nom !~ '[\r\n]'),
    structure TEXT CHECK (structure IS NULL OR (char_length(btrim(structure)) BETWEEN 1 AND 200 AND structure !~ '[\r\n]')),
    domaine TEXT CHECK (domaine IS NULL OR (char_length(btrim(domaine)) BETWEEN 1 AND 200 AND domaine !~ '[\r\n]')),
    courriel_pro TEXT CHECK (courriel_pro IS NULL OR (length(courriel_pro) BETWEEN 3 AND 254 AND courriel_pro ~ '^[^@[:space:]]+@[^@[:space:]]+$')),
    telephone_pro TEXT CHECK (telephone_pro IS NULL OR length(telephone_pro) BETWEEN 3 AND 30),
    archive_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ori_intervenant_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ori_activite_intervenant (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    activite_id UUID NOT NULL,
    intervenant_id UUID NOT NULL,
    confirme_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ori_activite_intervenant_uq UNIQUE (etablissement_id, activite_id, intervenant_id),
    CONSTRAINT ori_activite_intervenant_activite_fk FOREIGN KEY (etablissement_id, activite_id)
        REFERENCES public.ori_activite (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ori_activite_intervenant_intervenant_fk FOREIGN KEY (etablissement_id, intervenant_id)
        REFERENCES public.ori_intervenant (etablissement_id, id) ON DELETE RESTRICT
);

-- Participation : une ligne par élève et par activité. Pour une activité imposée, les lignes sont créées à la publication
-- (participants calculés à la date, R-OR5) ; pour une activité à volontaires, par l'inscription.
CREATE TABLE IF NOT EXISTS public.ori_participation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    activite_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    inscription TEXT NOT NULL CHECK (inscription IN ('imposee', 'volontaire', 'attente')),
    presence TEXT NOT NULL DEFAULT 'inconnue' CHECK (presence IN ('inconnue', 'present', 'absent', 'excuse')),
    source TEXT CHECK (source IS NULL OR source IN ('appel', 'pointage')),
    pointe_par UUID,
    pointe_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ori_participation_uq UNIQUE (etablissement_id, activite_id, eleve_id),
    CONSTRAINT ori_participation_pointage_ck CHECK ((presence = 'inconnue') = (pointe_le IS NULL)),
    CONSTRAINT ori_participation_activite_fk FOREIGN KEY (etablissement_id, activite_id)
        REFERENCES public.ori_activite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ori_participation_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ori_participation_eleve_idx ON public.ori_participation (etablissement_id, eleve_id);

SELECT ent_rls_poser(ARRAY['ori_intervenant', 'ori_activite_intervenant', 'ori_participation']);
