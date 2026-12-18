-- 2727 — Socle 36, lot SO6 « fonds social » (36_SUIVI_SOCIAL.md §14.6 SOC-193 à SOC-203, SOC-317 ; R-SOC21, R-SOC22 ; CSOC-14, CSOC-15,
-- CSOC-16, CSOC-45). Niveau 1 : exige l'attestation du DPO. Montants en centimes (entiers). Aucune note sociale (cabinet, niveau 2).
--
-- * `ent_fs_exercice` : crédits de l'année (cantine, général), un exercice par année et par établissement. Ajout seul.
-- * `ent_fs_demande` : demande d'aide (famille en ligne ou assistante sociale). Porte l'identité de l'élève ; la commission ne la voit
--   jamais (elle ne lit que le numéro anonyme). Ajout seul ; l'état se déduit des lignes qui suivent.
-- * `ent_fs_instruction` : ressources par tranche, composition du foyer, avis de l'assistante sociale. Une par demande.
-- * `ent_fs_commission` et `ent_fs_commission_demande` : séance et ordre du jour (dossiers instruits, sans doublon).
-- * `ent_fs_decision` : décision (montant accordé, nature) par la commission ou, en urgence, par le chef puis ratifiée une fois.
-- * `ent_fs_application` : application par le gestionnaire (une par décision) ; la remise sur facture (socle 24) s'y rattache par
--   `facture_ref` et porte un libellé neutre (R-SOC22).
-- Aucun JSON, tableau ni BYTEA. Additive et rejouable. Règle 38 : fin de tableau.

CREATE TABLE IF NOT EXISTS public.ent_fs_exercice (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee INTEGER NOT NULL CHECK (annee BETWEEN 2000 AND 2100),
    credit_cantine_centimes BIGINT NOT NULL CHECK (credit_cantine_centimes >= 0),
    credit_general_centimes BIGINT NOT NULL CHECK (credit_general_centimes >= 0),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fs_exercice_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fs_exercice_annee_uq UNIQUE (etablissement_id, annee)
);

CREATE TABLE IF NOT EXISTS public.ent_fs_demande (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    exercice_id UUID NOT NULL,
    numero_anonyme TEXT NOT NULL CHECK (char_length(numero_anonyme) BETWEEN 6 AND 30),
    eleve_id UUID NOT NULL,
    nature_code TEXT NOT NULL CHECK (nature_code IN ('cantine', 'internat', 'voyage', 'fournitures', 'transport')),
    montant_demande_centimes BIGINT NOT NULL CHECK (montant_demande_centimes > 0),
    deposee_par UUID NOT NULL,
    deposee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fs_demande_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fs_demande_numero_uq UNIQUE (etablissement_id, numero_anonyme),
    CONSTRAINT ent_fs_demande_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_fs_exercice (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_fs_demande_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_fs_demande_eleve_idx ON public.ent_fs_demande (etablissement_id, eleve_id, deposee_le);

CREATE TABLE IF NOT EXISTS public.ent_fs_instruction (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    tranche_ressources_code TEXT NOT NULL CHECK (tranche_ressources_code IN ('t1', 't2', 't3', 't4', 't5')),
    composition_code TEXT NOT NULL CHECK (composition_code IN ('parent_seul', 'couple', 'famille_nombreuse', 'garde_alternee', 'autre')),
    avis_ass TEXT NOT NULL CHECK (avis_ass IN ('favorable', 'defavorable', 'reserve')),
    instruit_par UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fs_instruction_demande_uq UNIQUE (etablissement_id, demande_id),
    CONSTRAINT ent_fs_instruction_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_fs_demande (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_fs_commission (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    exercice_id UUID NOT NULL,
    tenue_le DATE NOT NULL,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fs_commission_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fs_commission_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_fs_exercice (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_fs_commission_demande (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    commission_id UUID NOT NULL,
    demande_id UUID NOT NULL,
    inscrite_par UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fs_commission_demande_uq UNIQUE (etablissement_id, commission_id, demande_id),
    CONSTRAINT ent_fs_commission_demande_commission_fk FOREIGN KEY (etablissement_id, commission_id)
        REFERENCES public.ent_fs_commission (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_fs_commission_demande_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_fs_demande (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_fs_decision (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    commission_id UUID,
    urgence BOOLEAN NOT NULL DEFAULT false,
    montant_accorde_centimes BIGINT NOT NULL CHECK (montant_accorde_centimes >= 0),
    nature_code TEXT NOT NULL CHECK (nature_code IN ('cantine', 'internat', 'voyage', 'fournitures', 'transport')),
    decide_par UUID NOT NULL,
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    ratifiee_le TIMESTAMPTZ,
    CONSTRAINT ent_fs_decision_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fs_decision_demande_uq UNIQUE (etablissement_id, demande_id),
    CONSTRAINT ent_fs_decision_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_fs_demande (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_fs_decision_commission_fk FOREIGN KEY (etablissement_id, commission_id)
        REFERENCES public.ent_fs_commission (etablissement_id, id) ON DELETE RESTRICT,
    -- Une décision vient de la commission ; seule l'urgence se passe de séance, et elle se ratifie ensuite.
    CONSTRAINT ent_fs_decision_origine_chk CHECK (urgence OR commission_id IS NOT NULL),
    CONSTRAINT ent_fs_decision_ratification_chk CHECK (urgence OR ratifiee_le IS NULL)
);

CREATE TABLE IF NOT EXISTS public.ent_fs_application (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    decision_id UUID NOT NULL,
    facture_ref UUID,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    applique_par UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fs_application_decision_uq UNIQUE (etablissement_id, decision_id),
    CONSTRAINT ent_fs_application_decision_fk FOREIGN KEY (etablissement_id, decision_id)
        REFERENCES public.ent_fs_decision (etablissement_id, id) ON DELETE RESTRICT
);

-- Ajout seul partout, sauf la ratification d'une décision d'urgence (posée une fois).
DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_fs_exercice', 'ent_fs_demande', 'ent_fs_instruction', 'ent_fs_commission',
                             'ent_fs_commission_demande', 'ent_fs_application'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()', t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()', t || '_truncate', t);
    END LOOP;
END $$;
DROP TRIGGER IF EXISTS ent_fs_decision_fin_unique ON public.ent_fs_decision;
CREATE TRIGGER ent_fs_decision_fin_unique BEFORE UPDATE OR DELETE ON public.ent_fs_decision
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_sui_so5_fin_unique('ratifiee_le');
DROP TRIGGER IF EXISTS ent_fs_decision_truncate ON public.ent_fs_decision;
CREATE TRIGGER ent_fs_decision_truncate BEFORE TRUNCATE ON public.ent_fs_decision
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_sui_so5_fin_unique('ratifiee_le');

SELECT ent_rls_poser(ARRAY['ent_fs_exercice', 'ent_fs_demande', 'ent_fs_instruction', 'ent_fs_commission',
                           'ent_fs_commission_demande', 'ent_fs_decision', 'ent_fs_application']);
