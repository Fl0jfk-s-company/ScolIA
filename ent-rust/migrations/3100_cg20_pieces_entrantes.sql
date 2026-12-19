-- 3100 — Socle 48 (comptabilité), lots CG20 et CG21 (réduit, sans OCR) : pièces entrantes (cloud factures) et lecture par règles.
-- Une pièce déposée (web ou photo mobile) devient un ORIGINAL IMMUABLE (empreinte SHA-256, objet du magasin, jamais de BYTEA : D-036),
-- reconnu par son contenu, passé à l'antivirus (échec fermé), désarmé pour l'aperçu (PDF, JPEG), mis en QUARANTAINE si refusé
-- (jamais lu, jamais indexé), refusé en doublon par empreinte (CCG-95). Le texte natif des PDF est extrait par page. La lecture
-- propose des champs (valeur machine, source, confiance, zone), annotés par des contrôles de cohérence ; la valeur VALIDÉE par un
-- humain est une autre ligne (R-CG81). Les ancres par fournisseur gardent le libellé qui précédait chaque valeur validée (R-CG86).
-- Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_cg_piece_entrante (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^PE-[0-9]{4}-[0-9]{5,}$'),
    canal TEXT NOT NULL CHECK (canal IN ('web', 'mobile')),
    type_piece TEXT NOT NULL DEFAULT 'facture' CHECK (type_piece IN ('facture', 'releve', 'note_de_frais', 'autre')),
    etat TEXT NOT NULL CHECK (etat IN ('quarantaine', 'a_lire', 'a_valider', 'validee', 'classee', 'rejetee')),
    -- Nom d'affichage assaini ; jamais utilisé comme chemin.
    nom_affiche TEXT NOT NULL CHECK (length(btrim(nom_affiche)) BETWEEN 1 AND 120),
    mime TEXT NOT NULL CHECK (length(mime) BETWEEN 3 AND 80),
    taille_octets BIGINT NOT NULL CHECK (taille_octets > 0),
    nb_pages INTEGER NOT NULL DEFAULT 1 CHECK (nb_pages BETWEEN 1 AND 500),
    sha256 TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    -- Original (NULL en quarantaine : le fichier refusé n'est jamais conservé) et copie d'affichage désarmée.
    cle_objet TEXT,
    cle_affichage TEXT,
    neutralises TEXT CHECK (neutralises IS NULL OR length(neutralises) <= 300),
    quarantaine_motif TEXT CHECK (quarantaine_motif IS NULL OR length(btrim(quarantaine_motif)) BETWEEN 1 AND 300),
    texte_natif BOOLEAN NOT NULL DEFAULT FALSE,
    fournisseur_id UUID,
    facture_id UUID,
    motif_rejet TEXT CHECK (motif_rejet IS NULL OR length(btrim(motif_rejet)) BETWEEN 1 AND 300),
    depose_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    depose_le TIMESTAMPTZ NOT NULL,
    maj_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_piece_entrante_etab_id_uq UNIQUE (etablissement_id, id),
    -- Même fichier = une seule pièce (CCG-95).
    CONSTRAINT ent_cg_piece_entrante_empreinte_uq UNIQUE (etablissement_id, entite_id, sha256),
    CONSTRAINT ent_cg_piece_entrante_objet_chk CHECK ((etat = 'quarantaine') = (cle_objet IS NULL)),
    CONSTRAINT ent_cg_piece_entrante_quarantaine_chk CHECK ((etat = 'quarantaine') = (quarantaine_motif IS NOT NULL)),
    CONSTRAINT ent_cg_piece_entrante_validee_chk CHECK ((etat = 'validee') = (facture_id IS NOT NULL)),
    CONSTRAINT ent_cg_piece_entrante_rejet_chk CHECK ((etat = 'rejetee') = (motif_rejet IS NOT NULL)),
    CONSTRAINT ent_cg_piece_entrante_fournisseur_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_piece_entrante_facture_fk FOREIGN KEY (etablissement_id, facture_id)
        REFERENCES public.ent_cg_facture_fournisseur (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_piece_entrante_etat_idx ON public.ent_cg_piece_entrante (etablissement_id, entite_id, etat, depose_le DESC);

-- Original immuable : l'empreinte, l'objet, le canal, la taille, le déposant et la date ne changent jamais ; une pièce n'est jamais
-- supprimée ; une pièce validée, classée ou rejetée est définitive.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_piece_entrante_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'pièce entrante : jamais supprimée';
    END IF;
    IF NEW.numero <> OLD.numero OR NEW.entite_id <> OLD.entite_id OR NEW.canal <> OLD.canal OR NEW.sha256 <> OLD.sha256
       OR NEW.taille_octets <> OLD.taille_octets OR NEW.mime <> OLD.mime OR NEW.cle_objet IS DISTINCT FROM OLD.cle_objet
       OR NEW.depose_par_user_id <> OLD.depose_par_user_id OR NEW.depose_le <> OLD.depose_le THEN
        RAISE EXCEPTION 'pièce entrante : l''original est immuable';
    END IF;
    IF OLD.etat IN ('quarantaine', 'validee', 'classee', 'rejetee') AND NEW.etat <> OLD.etat THEN
        RAISE EXCEPTION 'pièce entrante : état % définitif', OLD.etat;
    END IF;
    IF NOT (NEW.etat = OLD.etat
         OR (OLD.etat = 'a_lire' AND NEW.etat IN ('a_valider', 'classee', 'rejetee'))
         OR (OLD.etat = 'a_valider' AND NEW.etat IN ('validee', 'classee', 'rejetee'))) THEN
        RAISE EXCEPTION 'pièce entrante : transition % vers % refusée', OLD.etat, NEW.etat;
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_piece_entrante_garde ON public.ent_cg_piece_entrante;
CREATE TRIGGER ent_cg_piece_entrante_garde BEFORE UPDATE OR DELETE ON public.ent_cg_piece_entrante
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_piece_entrante_garde();

-- Texte natif d'une page (jamais pour une pièce en quarantaine).
CREATE TABLE IF NOT EXISTS public.ent_cg_piece_texte (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    piece_id UUID NOT NULL,
    page INTEGER NOT NULL CHECK (page BETWEEN 1 AND 500),
    texte TEXT NOT NULL CHECK (length(texte) <= 60000),
    cree_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_piece_texte_page_uq UNIQUE (etablissement_id, piece_id, page),
    CONSTRAINT ent_cg_piece_texte_piece_fk FOREIGN KEY (etablissement_id, piece_id)
        REFERENCES public.ent_cg_piece_entrante (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_cg_piece_texte_ajout_seul ON public.ent_cg_piece_texte;
CREATE TRIGGER ent_cg_piece_texte_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_piece_texte
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

-- Champs proposés par la machine (une passe = une lecture ; les passes précédentes restent). La zone est la page et l'intervalle de
-- caractères du texte natif (aucun OCR : pas de rectangle d'image).
CREATE TABLE IF NOT EXISTS public.ent_cg_lecture_champ (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    piece_id UUID NOT NULL,
    passe SMALLINT NOT NULL CHECK (passe >= 1),
    champ TEXT NOT NULL CHECK (champ IN ('reference', 'date_facture', 'date_echeance', 'total_ht', 'total_tva', 'total_ttc', 'taux_tva',
                                         'siren', 'tva_intracom', 'iban', 'numero_commande')),
    valeur TEXT NOT NULL CHECK (length(valeur) BETWEEN 1 AND 80),
    source TEXT NOT NULL CHECK (source IN ('structure', 'texte_natif', 'ocr_regle', 'modele_fournisseur', 'ia')),
    confiance SMALLINT NOT NULL CHECK (confiance BETWEEN 0 AND 1000),
    page INTEGER CHECK (page IS NULL OR page BETWEEN 1 AND 500),
    debut INTEGER CHECK (debut IS NULL OR debut >= 0),
    fin INTEGER CHECK (fin IS NULL OR fin >= 0),
    moteur TEXT NOT NULL CHECK (length(moteur) BETWEEN 1 AND 40),
    cree_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_lecture_champ_uq UNIQUE (etablissement_id, piece_id, passe, champ),
    CONSTRAINT ent_cg_lecture_champ_zone_chk CHECK ((page IS NULL) = (debut IS NULL) AND (debut IS NULL) = (fin IS NULL) AND (fin IS NULL OR fin >= debut)),
    CONSTRAINT ent_cg_lecture_champ_piece_fk FOREIGN KEY (etablissement_id, piece_id)
        REFERENCES public.ent_cg_piece_entrante (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_cg_lecture_champ_ajout_seul ON public.ent_cg_lecture_champ;
CREATE TRIGGER ent_cg_lecture_champ_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_lecture_champ
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

-- Contrôles de cohérence d'une passe : ils annotent, ils n'empêchent rien (sauf la fraude, qui interdit d'utiliser l'IBAN imprimé).
CREATE TABLE IF NOT EXISTS public.ent_cg_lecture_controle (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    piece_id UUID NOT NULL,
    passe SMALLINT NOT NULL CHECK (passe >= 1),
    code TEXT NOT NULL CHECK (code IN ('total_incoherent', 'taux_tva_inhabituel', 'date_future', 'date_ancienne', 'echeance_avant_date',
                                       'siren_invalide', 'iban_invalide', 'doublon', 'iban_different', 'montant_inhabituel', 'fournisseur_inconnu',
                                       'texte_suspect')),
    gravite TEXT NOT NULL CHECK (gravite IN ('info', 'alerte', 'fraude')),
    message TEXT NOT NULL CHECK (length(btrim(message)) BETWEEN 1 AND 300),
    cree_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_lecture_controle_piece_fk FOREIGN KEY (etablissement_id, piece_id)
        REFERENCES public.ent_cg_piece_entrante (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_lecture_controle_idx ON public.ent_cg_lecture_controle (etablissement_id, piece_id, passe);
DROP TRIGGER IF EXISTS ent_cg_lecture_controle_ajout_seul ON public.ent_cg_lecture_controle;
CREATE TRIGGER ent_cg_lecture_controle_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_lecture_controle
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

-- Valeur VALIDÉE par un humain : une autre ligne que la valeur machine (R-CG81). `identique_machine` alimente l'exactitude par fournisseur.
CREATE TABLE IF NOT EXISTS public.ent_cg_lecture_validee (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    piece_id UUID NOT NULL,
    fournisseur_id UUID NOT NULL,
    champ TEXT NOT NULL CHECK (champ IN ('reference', 'date_facture', 'date_echeance', 'total_ht', 'total_tva', 'total_ttc', 'taux_tva',
                                         'siren', 'tva_intracom', 'iban', 'numero_commande')),
    valeur TEXT NOT NULL CHECK (length(valeur) BETWEEN 1 AND 80),
    propose_par_machine BOOLEAN NOT NULL,
    identique_machine BOOLEAN NOT NULL,
    valide_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    valide_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_lecture_validee_uq UNIQUE (etablissement_id, piece_id, champ),
    CONSTRAINT ent_cg_lecture_validee_piece_fk FOREIGN KEY (etablissement_id, piece_id)
        REFERENCES public.ent_cg_piece_entrante (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_lecture_validee_four_idx ON public.ent_cg_lecture_validee (etablissement_id, fournisseur_id, champ);
DROP TRIGGER IF EXISTS ent_cg_lecture_validee_ajout_seul ON public.ent_cg_lecture_validee;
CREATE TRIGGER ent_cg_lecture_validee_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_lecture_validee
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

-- Ancres par fournisseur : le libellé qui précédait la valeur validée sur la pièce (« Total TTC », « N° de facture »…). Compteur seul mutable.
CREATE TABLE IF NOT EXISTS public.ent_cg_ancre_fournisseur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fournisseur_id UUID NOT NULL,
    champ TEXT NOT NULL CHECK (champ IN ('reference', 'date_facture', 'date_echeance', 'total_ht', 'total_tva', 'total_ttc', 'numero_commande')),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 2 AND 60),
    utilisations INTEGER NOT NULL DEFAULT 1 CHECK (utilisations >= 1),
    cree_le TIMESTAMPTZ NOT NULL,
    derniere_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_ancre_fournisseur_uq UNIQUE (etablissement_id, fournisseur_id, champ, libelle),
    CONSTRAINT ent_cg_ancre_fournisseur_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT
);

SELECT ent_rls_poser(ARRAY['ent_cg_piece_entrante', 'ent_cg_piece_texte', 'ent_cg_lecture_champ', 'ent_cg_lecture_controle',
                           'ent_cg_lecture_validee', 'ent_cg_ancre_fournisseur']);

DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['piece_entrante_deposee', 'piece_entrante_quarantaine', 'piece_entrante_lue', 'piece_entrante_validee',
                                    'piece_entrante_classee', 'piece_entrante_rejetee'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
