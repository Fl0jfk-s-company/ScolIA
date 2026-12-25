-- 5513 — Socle 25, lot P10 : attestations (PAY-180 à PAY-182, PAY-220).
--
-- * `ent_fin_attestation` : une attestation délivrée (paiement, frais de garde, situation de compte / quitus, relevé), numérotée,
--   scellée par une empreinte SHA-256 de son contenu ; ajout seul (une erreur se refait, jamais ne se modifie) ;
-- * `ent_fin_attestation_ligne` : ses lignes, **montants seulement** (élève, catégorie, jour, montant) : aucune autre donnée.
-- Aucune « attestation fiscale de frais de scolarité » (non exigée, 24 §5.6). Aucun JSON métier (D-036) ; RLS ; règle 38.

CREATE TABLE IF NOT EXISTS public.ent_fin_attestation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    foyer_id UUID NOT NULL REFERENCES public.ent_foyer (id),
    type TEXT NOT NULL CHECK (type IN ('paiement', 'frais_garde', 'quitus', 'releve')),
    eleve_id UUID REFERENCES public.ent_eleve (id),
    periode_debut DATE NOT NULL,
    periode_fin DATE NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^AT[0-9]{6,}$'),
    total_centimes BIGINT NOT NULL,
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    delivre_par UUID,
    delivre_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fin_attestation_periode_chk CHECK (periode_fin >= periode_debut),
    CONSTRAINT ent_fin_attestation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fin_attestation_numero_uq UNIQUE (etablissement_id, numero)
);
CREATE INDEX IF NOT EXISTS ent_fin_attestation_foyer_idx ON public.ent_fin_attestation (etablissement_id, foyer_id, delivre_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_fin_attestation_ligne (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    attestation_id UUID NOT NULL,
    rang SMALLINT NOT NULL CHECK (rang >= 1),
    eleve_id UUID REFERENCES public.ent_eleve (id),
    eleve_libelle TEXT CHECK (eleve_libelle IS NULL OR char_length(eleve_libelle) <= 120),
    categorie TEXT NOT NULL CHECK (char_length(categorie) BETWEEN 1 AND 60),
    jour DATE,
    montant_centimes BIGINT NOT NULL,
    PRIMARY KEY (etablissement_id, attestation_id, rang),
    CONSTRAINT ent_fin_attestation_ligne_fk FOREIGN KEY (etablissement_id, attestation_id)
        REFERENCES public.ent_fin_attestation (etablissement_id, id)
);

DROP TRIGGER IF EXISTS ent_fin_attestation_ajout_seul_trg ON public.ent_fin_attestation;
CREATE TRIGGER ent_fin_attestation_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_fin_attestation
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_recu_ajout_seul();
DROP TRIGGER IF EXISTS ent_fin_attestation_ligne_ajout_seul_trg ON public.ent_fin_attestation_ligne;
CREATE TRIGGER ent_fin_attestation_ligne_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_fin_attestation_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_recu_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_fin_attestation', 'ent_fin_attestation_ligne']);
