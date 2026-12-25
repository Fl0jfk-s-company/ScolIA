-- 6480 — Facturation : réglages, exceptions par élève ou foyer, pause des relances, contrôles « normal », tarifs par critères
-- (points d'équilibre EQ004, 008, 009, 013, 014, 032, 033, 042, 045). Additive et rejouable.

-- Réglages simples, avec des valeurs par défaut qui fonctionnent sans rien faire.
ALTER TABLE ent_fin_parametres
    ADD COLUMN IF NOT EXISTS relances_nocturnes BOOLEAN NOT NULL DEFAULT true,
    ADD COLUMN IF NOT EXISTS ecart_a_verifier_bps INTEGER NOT NULL DEFAULT 2000,
    ADD COLUMN IF NOT EXISTS exception_seuil_direction_centimes BIGINT NOT NULL DEFAULT 15000,
    ADD COLUMN IF NOT EXISTS aides_deduites BOOLEAN NOT NULL DEFAULT true,
    ADD COLUMN IF NOT EXISTS passe_facturation_le DATE;

-- Une relance annulée seule garde sa raison.
ALTER TABLE ent_fin_relance ADD COLUMN IF NOT EXISTS annulation_motif TEXT;

-- Brouillon mis de côté : il ne part dans aucun lot tant qu'on ne le remet pas.
ALTER TABLE ent_fac_facture ADD COLUMN IF NOT EXISTS mise_de_cote_le TIMESTAMPTZ;

CREATE TABLE IF NOT EXISTS public.ent_fin_relance_pause (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    foyer_id UUID NOT NULL,
    jusqu_au DATE NOT NULL,
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 3 AND 300),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    levee_le TIMESTAMPTZ,
    CONSTRAINT ent_fin_relance_pause_foyer_fk FOREIGN KEY (etablissement_id, foyer_id)
        REFERENCES public.ent_foyer (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_fin_relance_pause_idx ON public.ent_fin_relance_pause (etablissement_id, foyer_id);
SELECT public.ent_rls_poser(ARRAY['ent_fin_relance_pause']);

-- Geste accordé à un élève ou à un foyer : montant ou taux, poste, période, motif.
CREATE TABLE IF NOT EXISTS public.ent_fin_exception (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_scolaire TEXT NOT NULL,
    eleve_id UUID,
    foyer_id UUID,
    categorie TEXT NOT NULL CHECK (categorie IN ('toutes', 'scolarite', 'restauration', 'internat', 'activite', 'frais')),
    montant_centimes BIGINT CHECK (montant_centimes BETWEEN 1 AND 10000000),
    taux_bps INTEGER CHECK (taux_bps BETWEEN 1 AND 10000),
    du DATE,
    au DATE,
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 3 AND 300),
    statut TEXT NOT NULL CHECK (statut IN ('a_valider', 'active', 'refusee', 'arretee')),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    decide_par UUID,
    decide_le TIMESTAMPTZ,
    CONSTRAINT ent_fin_exception_cible_chk CHECK ((eleve_id IS NULL) <> (foyer_id IS NULL)),
    CONSTRAINT ent_fin_exception_valeur_chk CHECK ((montant_centimes IS NULL) <> (taux_bps IS NULL)),
    CONSTRAINT ent_fin_exception_periode_chk CHECK (du IS NULL OR au IS NULL OR au >= du),
    CONSTRAINT ent_fin_exception_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_fin_exception_foyer_fk FOREIGN KEY (etablissement_id, foyer_id)
        REFERENCES public.ent_foyer (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_fin_exception_idx ON public.ent_fin_exception (etablissement_id, annee_scolaire, statut);
SELECT public.ent_rls_poser(ARRAY['ent_fin_exception']);

-- Élève signalé par un contrôle et déclaré « normal » : il ne revient plus de l'année.
CREATE TABLE IF NOT EXISTS public.ent_fin_controle_normal (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_scolaire TEXT NOT NULL,
    eleve_id UUID NOT NULL,
    code TEXT NOT NULL,
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 3 AND 300),
    decide_par UUID NOT NULL,
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, annee_scolaire, eleve_id, code),
    CONSTRAINT ent_fin_controle_normal_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE CASCADE
);
SELECT public.ent_rls_poser(ARRAY['ent_fin_controle_normal']);

-- Argent d'avance gardé à part (à rembourser) : jamais déduit d'une facture.
CREATE TABLE IF NOT EXISTS public.ent_fin_credit_reserve (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    piece TEXT NOT NULL CHECK (piece IN ('reglement', 'avoir')),
    piece_id UUID NOT NULL,
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 3 AND 300),
    decide_par UUID NOT NULL,
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, piece, piece_id)
);
SELECT public.ent_rls_poser(ARRAY['ent_fin_credit_reserve']);

-- Tarifs par critères facultatifs (EQ008) : classe, formation (MEF), site, statut (scolaire ou apprenti). Vide : tous.
ALTER TABLE ent_fin_tarif
    ADD COLUMN IF NOT EXISTS classe_id UUID,
    ADD COLUMN IF NOT EXISTS mef_id UUID,
    ADD COLUMN IF NOT EXISTS site_id UUID,
    ADD COLUMN IF NOT EXISTS statut_apprenant TEXT;
ALTER TABLE ent_fin_tarif DROP CONSTRAINT IF EXISTS ent_fin_tarif_statut_apprenant_chk;
ALTER TABLE ent_fin_tarif ADD CONSTRAINT ent_fin_tarif_statut_apprenant_chk
    CHECK (statut_apprenant IS NULL OR statut_apprenant IN ('scolaire', 'apprenti'));
