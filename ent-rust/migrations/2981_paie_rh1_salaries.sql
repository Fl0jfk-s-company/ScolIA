-- 2981 — Socle 49 (paie et administration du personnel), lot RH1a : employeur, salariés (NIR et IBAN scellés), demandes d'IBAN,
-- journal des consultations (`docs/socles/49_PAIE.md` §25, RHP-100, RHP-247, R-CG47). Brique `ent_rh_*` : seules tables du
-- produit à porter un NIR ou un IBAN de salarié (garde RH0). Aucune colonne JSON ni tableau (D-036). NIR et IBAN sont
-- **scellés** par `champs_chiffres` (AES-256-GCM, AAD = table.colonne:id) ; seuls les masques sont lisibles en clair.
-- La RLS d'établissement est posée dans cette migration (le registre E12 et les autres tables suivront aux lots RH1b et RH2).
-- Additive et rejouable. Les relations sont qualifiées `public.`.

-- ───────────────────────── 1. Employeur (RHP-100) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_rh_employeur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    raison_sociale TEXT NOT NULL CHECK (char_length(btrim(raison_sociale)) BETWEEN 1 AND 160),
    siret TEXT NOT NULL CHECK (siret ~ '^[0-9]{14}$'),
    -- D-048 / D-055 : convention EPNL seule, valeur unique contrôlée ; NULL = aucune convention déclarée.
    idcc TEXT CHECK (idcc IS NULL OR idcc = '3218'),
    logiciel_paie TEXT NOT NULL DEFAULT 'autre'
        CHECK (logiciel_paie IN ('silae', 'sage', 'ebp', 'charlemagne', 'cabinet', 'autre')),
    gestionnaire_etablissement BOOLEAN NOT NULL DEFAULT true,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_employeur_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_employeur_siret_uq UNIQUE (etablissement_id, siret)
);

-- ───────────────────────── 2. Salarié ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_rh_salarie (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    agent_id UUID NOT NULL,
    employeur_id UUID NOT NULL,
    matricule TEXT NOT NULL CHECK (matricule ~ '^[A-Za-z0-9][A-Za-z0-9._-]{0,29}$'),
    -- Scellés (`enc:v1:…`) : jamais de valeur en clair en base.
    nir_chiffre TEXT NOT NULL CHECK (nir_chiffre LIKE 'enc:v1:%'),
    nir_masque TEXT NOT NULL CHECK (char_length(nir_masque) <= 30),
    iban_chiffre TEXT CHECK (iban_chiffre IS NULL OR iban_chiffre LIKE 'enc:v1:%'),
    iban_masque TEXT CHECK (iban_masque IS NULL OR char_length(iban_masque) <= 30),
    opposition_bulletin_electronique BOOLEAN NOT NULL DEFAULT false,
    opposition_le TIMESTAMPTZ,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_salarie_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_salarie_matricule_uq UNIQUE (etablissement_id, employeur_id, matricule),
    -- Un agent est salarié une seule fois par employeur.
    CONSTRAINT ent_rh_salarie_agent_uq UNIQUE (etablissement_id, employeur_id, agent_id),
    CONSTRAINT ent_rh_salarie_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES public.ent_agent (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_salarie_employeur_fk FOREIGN KEY (etablissement_id, employeur_id)
        REFERENCES public.ent_rh_employeur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_salarie_iban_coherent_chk CHECK ((iban_chiffre IS NULL) = (iban_masque IS NULL)),
    CONSTRAINT ent_rh_salarie_opposition_chk CHECK (opposition_bulletin_electronique = (opposition_le IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_rh_salarie_employeur_idx ON public.ent_rh_salarie (etablissement_id, employeur_id);

-- ───────────────────────── 3. Demandes d'IBAN (validation à deux personnes, R-CG47) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_rh_salarie_iban_demande (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    iban_chiffre TEXT NOT NULL CHECK (iban_chiffre LIKE 'enc:v1:%'),
    iban_masque TEXT NOT NULL CHECK (char_length(iban_masque) <= 30),
    demande_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    demande_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    etat TEXT NOT NULL DEFAULT 'en_attente' CHECK (etat IN ('en_attente', 'valide', 'refuse', 'remplace')),
    decide_par_user_id UUID REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ,
    refus_motif TEXT CHECK (refus_motif IS NULL OR refus_motif IN ('iban_illisible', 'titulaire_different', 'piece_manquante', 'autre')),
    CONSTRAINT ent_rh_salarie_iban_demande_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_salarie_iban_demande_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    -- Décision : décideur et date présents dès qu'elle est prise ; refus motivé ; jamais le demandeur lui-même.
    CONSTRAINT ent_rh_salarie_iban_demande_decision_chk CHECK (
        (etat = 'en_attente' AND decide_par_user_id IS NULL AND decide_le IS NULL AND refus_motif IS NULL)
        OR (etat = 'valide' AND decide_par_user_id IS NOT NULL AND decide_le IS NOT NULL AND refus_motif IS NULL)
        OR (etat = 'refuse' AND decide_par_user_id IS NOT NULL AND decide_le IS NOT NULL AND refus_motif IS NOT NULL)
        OR (etat = 'remplace' AND refus_motif IS NULL)),
    CONSTRAINT ent_rh_salarie_iban_demande_deux_personnes_chk CHECK (
        etat NOT IN ('valide', 'refuse') OR decide_par_user_id <> demande_par_user_id)
);
-- Une seule demande en attente par salarié.
CREATE UNIQUE INDEX IF NOT EXISTS ent_rh_salarie_iban_demande_attente_uq
    ON public.ent_rh_salarie_iban_demande (etablissement_id, salarie_id) WHERE etat = 'en_attente';

-- ───────────────────────── 4. Journal des consultations et des gestes (RHP-247, ajout seul) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_rh_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    acteur_user_id UUID NOT NULL,
    action TEXT NOT NULL CHECK (action IN (
        'employeur_declare', 'salarie_enrole', 'nir_lu', 'iban_lu', 'iban_demande', 'iban_valide', 'iban_refuse')),
    salarie_id UUID,
    objet_id UUID
);
CREATE INDEX IF NOT EXISTS ent_rh_journal_salarie_idx ON public.ent_rh_journal (etablissement_id, salarie_id, le);

CREATE OR REPLACE FUNCTION public.ent_trg_rh_journal_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_rh_journal_ajout_seul ON public.ent_rh_journal;
CREATE TRIGGER ent_rh_journal_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_rh_journal
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();

-- TRUNCATE aussi (précédent : 2281) : « ajout seul » ne se contourne pas par une purge de la table.
DROP TRIGGER IF EXISTS ent_rh_journal_sans_truncate ON public.ent_rh_journal;
CREATE TRIGGER ent_rh_journal_sans_truncate BEFORE TRUNCATE ON public.ent_rh_journal
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_rh_employeur', 'ent_rh_salarie', 'ent_rh_salarie_iban_demande', 'ent_rh_journal']);
