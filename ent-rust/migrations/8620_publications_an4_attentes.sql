-- 8620 — Socle 17 (annonces), lot AN4 : attentes d'une campagne (§12), papier, relances J-7/J-3/J-1, rappel J-2.
--
-- Le 17 ne stocke aucune réponse (R-PB3) : une attente désigne ce que porte le socle propriétaire (formulaire du 18,
-- type de pièce du 7, rencontre du 19, libellé de ligne de facture du 25) ; l'état se lit à la demande. Seuls faits
-- propres : la demande de pièce créée pour l'élève, et « coupon papier rendu » (prise de connaissance seulement).
-- Additif et rejouable. Aucun JSON (D-036). Aucun acte de journal nouveau.

CREATE TABLE IF NOT EXISTS public.ent_pub_attente (
    id                  UUID PRIMARY KEY,
    etablissement_id    UUID NOT NULL,
    publication_id      UUID NOT NULL,
    type_attente        TEXT NOT NULL,
    libelle             TEXT NOT NULL,
    echeance            DATE NOT NULL,
    relances_auto       BOOLEAN NOT NULL DEFAULT true,
    formulaire_id       UUID,
    type_piece          TEXT,
    rencontre_id        UUID,
    facture_libelle     TEXT,
    ordre               SMALLINT NOT NULL DEFAULT 0,
    close_le            TIMESTAMPTZ,
    close_par_user_id   UUID REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    demandes_faites_le  TIMESTAMPTZ,
    derniere_relance_jour DATE,
    cree_le             TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pub_attente_type_chk CHECK (type_attente IN
        ('prise_connaissance', 'formulaire', 'document', 'creneau', 'paiement')),
    CONSTRAINT ent_pub_attente_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 3 AND 200),
    CONSTRAINT ent_pub_attente_reference_chk CHECK (
        (type_attente = 'formulaire') = (formulaire_id IS NOT NULL)
        AND (type_attente = 'document') = (type_piece IS NOT NULL)
        AND (type_attente = 'creneau') = (rencontre_id IS NOT NULL)
        AND (type_attente = 'paiement') = (facture_libelle IS NOT NULL)),
    CONSTRAINT ent_pub_attente_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_pub_attente_publication_fk FOREIGN KEY (etablissement_id, publication_id)
        REFERENCES public.ent_pub_publication (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_pub_attente_formulaire_fk FOREIGN KEY (etablissement_id, formulaire_id)
        REFERENCES public.ent_frm_formulaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_pub_attente_rencontre_fk FOREIGN KEY (rencontre_id)
        REFERENCES public.ent_rencontre (id) ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS ent_pub_attente_pub_idx
    ON public.ent_pub_attente (etablissement_id, publication_id, ordre);

CREATE TABLE IF NOT EXISTS public.ent_pub_attente_cible (
    etablissement_id  UUID NOT NULL,
    attente_id        UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    demande_piece_id  UUID,
    papier_le         DATE,
    papier_par_user_id UUID REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, attente_id, eleve_id),
    CONSTRAINT ent_pub_attente_cible_papier_chk CHECK ((papier_le IS NULL) = (papier_par_user_id IS NULL)),
    CONSTRAINT ent_pub_attente_cible_attente_fk FOREIGN KEY (etablissement_id, attente_id)
        REFERENCES public.ent_pub_attente (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_pub_attente_cible_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_pub_attente_cible_demande_fk FOREIGN KEY (etablissement_id, demande_piece_id)
        REFERENCES public.ent_doc_piece_demande (etablissement_id, id) ON DELETE RESTRICT
);

ALTER TABLE public.ent_pub_publication ADD COLUMN IF NOT EXISTS origine_socle TEXT;
ALTER TABLE public.ent_evt_invitation ADD COLUMN IF NOT EXISTS rappel_j2_le TIMESTAMPTZ;

SELECT ent_rls_poser(ARRAY['ent_pub_attente', 'ent_pub_attente_cible']);
