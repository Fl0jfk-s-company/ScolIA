-- 2989 — Socle 49 (paie), lots RH4b et RH4c : contestations, anomalies motivées, arrêté et réouverture de la période
-- (`docs/socles/49_PAIE.md` §11 ; RHP-165 à 168, 171 à 180 ; R-RH16, R-RH22). Aucune colonne JSON ni tableau (D-036).
-- Additive et rejouable. RLS posée ici. Les décisions (`ent_rh_decision`) et les variables viennent de 2988.

SELECT public.ent_rh_journal_autoriser('decision_prise,variable_posee,contestation_ouverte,contestation_repondue,anomalie_motivee,periode_arretee,periode_rouverte');

-- Une décision ne finance qu'une variable vivante (R-RH16 : jamais deux fois la même prime).
CREATE UNIQUE INDEX IF NOT EXISTS ent_rh_variable_decision_uq
    ON public.ent_rh_variable (etablissement_id, decision_id) WHERE decision_id IS NOT NULL AND etat <> 'annulee';

-- Contestation d'une variable par le salarié, réponse par la gestion (RHP-171 à 173).
CREATE TABLE IF NOT EXISTS public.ent_rh_contestation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    variable_id UUID NOT NULL,
    salarie_id UUID NOT NULL,
    motif TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 3 AND 300),
    etat TEXT NOT NULL DEFAULT 'ouverte' CHECK (etat IN ('ouverte', 'repondue')),
    reponse TEXT CHECK (reponse IS NULL OR char_length(btrim(reponse)) BETWEEN 3 AND 300),
    ouverte_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    repondue_par_user_id UUID REFERENCES public.ent_user (id),
    repondue_le TIMESTAMPTZ,
    CONSTRAINT ent_rh_contestation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_contestation_variable_fk FOREIGN KEY (etablissement_id, variable_id)
        REFERENCES public.ent_rh_variable (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_contestation_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_contestation_reponse_chk CHECK ((etat = 'repondue') = (reponse IS NOT NULL AND repondue_par_user_id IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_rh_contestation_ouverte_uq
    ON public.ent_rh_contestation (etablissement_id, variable_id) WHERE etat = 'ouverte';

-- Anomalie bloquante motivée par la personne qui arrête : une ligne par (période, code, salarié), en ajout seul.
CREATE TABLE IF NOT EXISTS public.ent_rh_anomalie_motif (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    periode_id UUID NOT NULL,
    salarie_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z0-9_]{2,40}$'),
    motif TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 3 AND 300),
    par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_anomalie_motif_uq UNIQUE (etablissement_id, periode_id, salarie_id, code),
    CONSTRAINT ent_rh_anomalie_motif_periode_fk FOREIGN KEY (etablissement_id, periode_id)
        REFERENCES public.ent_rh_periode (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_anomalie_motif_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_rh_anomalie_motif_ajout_seul ON public.ent_rh_anomalie_motif;
CREATE TRIGGER ent_rh_anomalie_motif_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_rh_anomalie_motif
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();

-- Période : identité immuable ; l'état n'avance que par arrêté ou réouverture, et les colonnes d'arrêté suivent l'état.
CREATE OR REPLACE FUNCTION public.ent_trg_rh_periode_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_rh_periode : une période ne se supprime pas';
    END IF;
    IF NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.employeur_id <> OLD.employeur_id
       OR NEW.mois <> OLD.mois THEN
        RAISE EXCEPTION 'ent_rh_periode : identité immuable';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_rh_periode_garde ON public.ent_rh_periode;
CREATE TRIGGER ent_rh_periode_garde BEFORE UPDATE OR DELETE ON public.ent_rh_periode
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_periode_garde();

SELECT ent_rls_poser(ARRAY['ent_rh_contestation', 'ent_rh_anomalie_motif']);
