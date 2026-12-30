//! Socle 48 (comptabilité), lots **CG20** (pièces entrantes) et **CG21** réduit sans OCR (lecture par règles, validation humaine) —
//! migration 3100.
//!
//! **Dépôt** (`factures_fournisseurs.deposer`) : le type se déduit des octets (PDF, PNG, JPEG, WebP seulement), l'antivirus passe
//! **avant** toute écriture et échoue fermé ; un fichier refusé devient une pièce en **quarantaine** (empreinte et motif, jamais
//! l'objet : il n'est ni lu ni indexé) ; le même fichier déposé deux fois est refusé et désigne la première pièce (CCG-95). L'**original**
//! est écrit tel quel dans le magasin (SHA-256, immuable) ; une **copie d'affichage désarmée** (PDF sans JavaScript ni lancement, JPEG
//! sans métadonnées) est la seule servie, par lien pré-signé court. Le texte natif des PDF est extrait par page.
//!
//! **Scans** : image ou PDF sans texte, lus par le programme isolé `ent-ocr` quand il est configuré et que l'établissement le laisse
//! activé (`comptabilite_ocr`) ; les champs portent alors la source `ocr_regle` et une confiance plafonnée. Un échec de lecture ne
//! bloque jamais le dépôt : la pièce se saisit à la main.
//!
//! **Lecture** : règles déterministes sur le texte (`comptabilite_lecture`), ancres du fournisseur d'abord, contrôles de cohérence qui
//! annotent. Chaque lecture est une **passe** ; les passes précédentes restent. **Validation** : seule une personne la fait ; elle saisit
//! la facture (comme au dépôt manuel, CG6), la valeur validée est une **autre ligne** que la valeur machine (R-CG81), et les libellés qui
//! précédaient les valeurs deviennent les ancres du fournisseur (R-CG86). L'IBAN imprimé ne sort jamais en clair (masque seulement) et ne
//! sert jamais à payer.

use crate::comptabilite::{entite_id, geste};
use crate::comptabilite_demandes::introuvable;
use crate::comptabilite_fournisseurs::{jour_paris_db, parametres};
use crate::comptabilite_lecture as lec;
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::paie_rh::{iban_masque, iban_valide};
use ent_auth::Action;
use ent_object::presign::{Disposition, LinkSpec, PresignError};
use ent_object::upload::{ErreurFichier, TypeFichier, UsageFichier};
use ent_object::ObjectStore;
use ent_types::comptabilite_achats::FactureDetailDto;
use ent_types::comptabilite_pieces::*;
use sqlx::PgConnection;
use uuid::Uuid;

const CANAUX: &[&str] = &["web", "mobile"];
/// Pas de note de frais ici : R-CG54 les réserve au comptable et au valideur, elles ont leur propre circuit (CG6b).
const TYPES: &[&str] = &["facture", "releve", "autre"];
const ACTIONS_LECTURE: &[Action] = &[
    Action::FacturesFournisseursDeposer,
    Action::FacturesFournisseursGerer,
    Action::FacturesFournisseursValider,
];
const MAX_PIECES_ATTENTE: i64 = 2000;

/// Nom d'affichage assaini : dernier segment, sans caractère de contrôle, 120 caractères au plus.
fn nom_affiche(nom: &str) -> String {
    let base = nom.rsplit(['/', '\\']).next().unwrap_or("").trim();
    let propre: String = base.chars().filter(|c| !c.is_control()).take(120).collect();
    let propre = propre.trim().to_string();
    if propre.is_empty() {
        "piece".to_string()
    } else {
        propre
    }
}

/// Champs lus sur un scan : source `ocr_regle` (le texte a pu être mal reconnu) et confiance plafonnée, sous le seuil « à revoir ».
fn comptabilite_scan(lecture: &mut lec::Lecture) {
    for c in &mut lecture.champs {
        if c.source == lec::SOURCE_TEXTE {
            c.source = lec::SOURCE_OCR;
        }
        c.confiance = c.confiance.min(850);
    }
}

fn fin_de_texte(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

#[derive(sqlx::FromRow)]
struct LignePiece {
    id: Uuid,
    numero: String,
    canal: String,
    type_piece: String,
    etat: String,
    nom_affiche: String,
    mime: String,
    taille_octets: i64,
    nb_pages: i32,
    sha256: String,
    neutralises: Option<String>,
    quarantaine_motif: Option<String>,
    texte_natif: bool,
    texte_ocr: bool,
    fournisseur_id: Option<Uuid>,
    fournisseur_numero: Option<String>,
    fournisseur_nom: Option<String>,
    facture_id: Option<Uuid>,
    facture_numero: Option<String>,
    motif_rejet: Option<String>,
    alertes: i64,
    depose_le: DateTime<Utc>,
}

const COLONNES_PIECE: &str = "p.id, p.numero, p.canal, p.type_piece, p.etat, p.nom_affiche, p.mime, p.taille_octets, p.nb_pages, p.sha256, \
    p.neutralises, p.quarantaine_motif, p.texte_natif, p.texte_ocr, p.fournisseur_id, f.numero AS fournisseur_numero, f.raison_sociale AS fournisseur_nom, \
    p.facture_id, ff.numero AS facture_numero, p.motif_rejet, \
    (SELECT count(*) FROM ent_cg_lecture_controle c WHERE c.etablissement_id = p.etablissement_id AND c.piece_id = p.id AND c.gravite IN ('alerte', 'fraude') \
        AND c.passe = (SELECT max(c2.passe) FROM ent_cg_lecture_controle c2 WHERE c2.etablissement_id = p.etablissement_id AND c2.piece_id = p.id)) AS alertes, \
    p.depose_le";
const JOINTURES_PIECE: &str = "FROM ent_cg_piece_entrante p \
    LEFT JOIN ent_cg_fournisseur f ON f.etablissement_id = p.etablissement_id AND f.id = p.fournisseur_id \
    LEFT JOIN ent_cg_facture_fournisseur ff ON ff.etablissement_id = p.etablissement_id AND ff.id = p.facture_id";

fn vers_dto(r: LignePiece) -> PieceEntranteDto {
    PieceEntranteDto {
        id: r.id,
        numero: r.numero,
        canal: r.canal,
        type_piece: r.type_piece,
        etat: r.etat,
        nom_affiche: r.nom_affiche,
        mime: r.mime,
        taille_octets: r.taille_octets,
        nb_pages: r.nb_pages,
        sha256: r.sha256,
        neutralises: r.neutralises,
        quarantaine_motif: r.quarantaine_motif,
        texte_natif: r.texte_natif,
        texte_ocr: r.texte_ocr,
        fournisseur_id: r.fournisseur_id,
        fournisseur_numero: r.fournisseur_numero,
        fournisseur_nom: r.fournisseur_nom,
        facture_id: r.facture_id,
        facture_numero: r.facture_numero,
        motif_rejet: r.motif_rejet,
        alertes: i32::try_from(r.alertes).unwrap_or(i32::MAX),
        depose_le: r.depose_le,
    }
}

async fn piece_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<PieceEntranteDto, EntDbError> {
    let r: Option<LignePiece> = sqlx::query_as(&format!(
        "SELECT {COLONNES_PIECE} {JOINTURES_PIECE} WHERE p.etablissement_id = $1 AND p.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    r.map(vers_dto).ok_or_else(introuvable)
}

fn empreinte_iban(iban: &str) -> Result<String, EntDbError> {
    Ok(ent_auth::SecretBox::from_env()?.hmac_hex("fournisseur-iban-v1", iban.as_bytes())?)
}

fn valeur_champ_ok(champ: &str, valeur: &str) -> Result<String, EntDbError> {
    let v = valeur.trim();
    if !lec::CHAMPS.contains(&champ) {
        return Err(refus("champ inconnu"));
    }
    if v.is_empty() || v.chars().count() > 80 {
        return Err(refus("valeur d'un champ : 1 à 80 caractères"));
    }
    match champ {
        "date_facture" | "date_echeance" => {
            NaiveDate::parse_from_str(v, "%Y-%m-%d")
                .map_err(|_| refus("date attendue au format AAAA-MM-JJ"))?;
            Ok(v.to_string())
        }
        "total_ht" | "total_tva" | "total_ttc" => {
            v.parse::<i64>()
                .ok()
                .filter(|n| *n >= 0)
                .ok_or_else(|| refus("montant attendu en centimes"))?;
            Ok(v.to_string())
        }
        "taux_tva" => {
            v.parse::<i32>()
                .ok()
                .filter(|n| (0..=3000).contains(n))
                .ok_or_else(|| refus("taux attendu en points de base"))?;
            Ok(v.to_string())
        }
        "siren" => {
            if v.len() == 9 && v.chars().all(|c| c.is_ascii_digit()) {
                Ok(v.to_string())
            } else {
                Err(refus("SIREN : neuf chiffres"))
            }
        }
        // L'IBAN ne se conserve que masqué.
        "iban" => Ok(iban_masque(&iban_valide(v).map_err(refus)?)),
        "reference" | "numero_commande" | "tva_intracom" => Ok(v.to_string()),
        _ => Err(refus("champ inconnu")),
    }
}

fn est_meme(champ: &str, a: &str, b: &str) -> bool {
    if matches!(champ, "reference" | "numero_commande" | "tva_intracom") {
        let n = |s: &str| {
            s.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_uppercase)
                .collect::<String>()
        };
        n(a) == n(b)
    } else {
        a == b
    }
}

impl PgEnt {
    async fn exiger_lecture_pieces(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.cg_exiger_un(etab, actor, role, ACTIONS_LECTURE).await
    }

    async fn exiger_saisie_pieces(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::FacturesFournisseursDeposer,
                Action::FacturesFournisseursGerer,
            ],
        )
        .await
    }

    /// Dépose une pièce (`factures_fournisseurs.deposer`). Une pièce infectée est mise en quarantaine : elle est retournée avec son état.
    #[allow(clippy::too_many_arguments)]
    pub async fn cg_deposer_piece_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        nom: &str,
        octets: Vec<u8>,
        canal: Option<&str>,
        type_piece: Option<&str>,
        fournisseur_id: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<PieceEntranteDto, EntDbError> {
        self.exiger_saisie_pieces(etab, actor, role).await?;
        let canal = canal.unwrap_or("web");
        if !CANAUX.contains(&canal) {
            return Err(refus("canal : web ou mobile"));
        }
        self.cg_enregistrer_piece(
            etab,
            actor,
            nom,
            octets,
            canal,
            type_piece,
            fournisseur_id,
            maintenant,
        )
        .await
    }

    /// Dépôt une fois les droits et le canal vérifiés (`courriel` n'est atteint que par la réception, jamais par l'API de dépôt).
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn cg_enregistrer_piece(
        &self,
        etab: Uuid,
        actor: Uuid,
        nom: &str,
        octets: Vec<u8>,
        canal: &str,
        type_piece: Option<&str>,
        fournisseur_id: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<PieceEntranteDto, EntDbError> {
        let type_piece = type_piece.unwrap_or("facture");
        if !TYPES.contains(&type_piece) {
            return Err(refus("type de pièce : facture, relevé ou autre (une note de frais se dépose dans les notes de frais)"));
        }
        let empreinte = ent_object::sha256_hex(&octets);
        // Facture électronique structurée (UBL, CII) : lue sans OCR, jamais affichée ni servie en ligne (CG21).
        if ent_echanges::facture_xml::ressemble(&octets) {
            if type_piece != "facture" {
                return Err(refus("un XML de facture se dépose comme facture"));
            }
            // Antivirus avant toute lecture, même règle que pour un PDF : menace en quarantaine, analyse indisponible refusée.
            match self
                .politique_fichiers()
                .analyser_texte(UsageFichier::Document, nom, &octets)
            {
                Ok(()) => {}
                Err(ErreurFichier::Infecte(menace)) => {
                    return self
                        .mettre_en_quarantaine(
                            etab,
                            actor,
                            nom,
                            &octets,
                            canal,
                            type_piece,
                            "application/xml",
                            &empreinte,
                            &menace,
                            maintenant,
                        )
                        .await;
                }
                Err(e) => return Err(EntDbError::Fichier(e)),
            }
            let structuree = ent_echanges::facture_xml::lire(&octets).map_err(refus)?;
            let texte = lec::texte_structure(&lec::depuis_structuree(&structuree));
            return self
                .deposer_piece_xml(
                    etab,
                    actor,
                    nom,
                    octets,
                    canal,
                    fournisseur_id,
                    &empreinte,
                    &texte,
                    maintenant,
                )
                .await;
        }
        // Contrôle de forme et antivirus (échec fermé) : une menace devient une quarantaine, tout autre refus est renvoyé.
        let verdict = self
            .politique_fichiers()
            .valider(UsageFichier::Document, nom, None, &octets);
        let (type_fichier, mime) = match verdict {
            Ok(v) => {
                if !matches!(
                    v.type_fichier,
                    TypeFichier::Pdf | TypeFichier::Png | TypeFichier::Jpeg | TypeFichier::Webp
                ) {
                    return Err(refus("pièce comptable : PDF, PNG, JPEG ou WebP seulement"));
                }
                (Some(v.type_fichier), v.mime)
            }
            Err(ErreurFichier::Infecte(menace)) => {
                let mime = ent_object::upload::detecter(&octets)
                    .map(|t| t.mime())
                    .unwrap_or("application/octet-stream");
                return self
                    .mettre_en_quarantaine(
                        etab, actor, nom, &octets, canal, type_piece, mime, &empreinte, &menace,
                        maintenant,
                    )
                    .await;
            }
            Err(e) => return Err(EntDbError::Fichier(e)),
        };
        let type_fichier = type_fichier.ok_or_else(|| refus("type de fichier non reconnu"))?;
        // Désarmement et texte natif (avant toute écriture).
        let mut neutralises: Option<String> = None;
        let mut nb_pages = 1usize;
        let (affichage, pages_texte): (Option<Vec<u8>>, Vec<String>) = match type_fichier {
            TypeFichier::Pdf => {
                let d = ent_pdf::piece::desarmer_pdf(&octets)
                    .map_err(|e| EntDbError::ConflitDossierDetail(e.to_string()))?;
                if !d.neutralises.is_empty() {
                    neutralises = Some(fin_de_texte(&d.neutralises.join(", "), 300));
                }
                nb_pages = d.nb_pages.clamp(1, 500);
                let texte = ent_pdf::texte_natif::texte_natif_des_pages(&d.octets);
                (Some(d.octets), texte)
            }
            TypeFichier::Jpeg => {
                let j = ent_pdf::piece::jpeg_nettoye(&octets)
                    .map_err(|e| EntDbError::ConflitDossierDetail(e.to_string()))?;
                (Some(j.octets), Vec::new())
            }
            _ => (None, Vec::new()),
        };
        let avec_texte = pages_texte.iter().any(|p| p.trim().chars().count() >= 20);
        // Factur-X : le XML incorporé au PDF, lu sans OCR et conservé à part ; illisible ou refusé, le PDF se lit par son texte.
        // Le XML extrait passe par l'antivirus comme tout fichier : menace, le PDF entier part en quarantaine ; analyse indisponible, refus.
        let mut structure_facturx: Option<String> = None;
        if type_fichier == TypeFichier::Pdf && type_piece == "facture" {
            if let Some(xml) = ent_pdf::facturx::xml_incorpore(&octets) {
                match self
                    .politique_fichiers()
                    .analyser_texte(UsageFichier::Document, nom, &xml)
                {
                    Ok(()) => {}
                    Err(ErreurFichier::Infecte(menace)) => {
                        return self
                            .mettre_en_quarantaine(
                                etab, actor, nom, &octets, canal, type_piece, mime, &empreinte,
                                &menace, maintenant,
                            )
                            .await;
                    }
                    Err(e) => return Err(EntDbError::Fichier(e)),
                }
                structure_facturx = ent_echanges::facture_xml::lire(&xml)
                    .ok()
                    .map(|f| lec::texte_structure(&lec::depuis_structuree(&f)));
            }
        }
        // Scan (image, ou PDF sans texte ni XML) : lecture par le programme isolé, hors transaction. L'échec ne bloque pas le dépôt.
        let mut scan: Option<Result<Vec<String>, String>> = None;
        if type_piece == "facture" && !avec_texte && structure_facturx.is_none() {
            scan = self
                .lire_scan(
                    etab,
                    &empreinte,
                    affichage.as_deref().unwrap_or(&octets),
                    type_fichier.extension(),
                )
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        if let Some(f) = fournisseur_id {
            crate::comptabilite_demandes::fournisseur_actif(&mut tx, etab, f).await?;
        }
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('cg_piece:' || $1::TEXT, 0))")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if let Some(n) = self
            .piece_existante(&mut tx, etab, entite, &empreinte)
            .await?
        {
            return Err(EntDbError::ConflitDossierDetail(format!(
                "ce fichier est déjà déposé : pièce {n}"
            )));
        }
        let (en_attente,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_cg_piece_entrante WHERE etablissement_id = $1 AND entite_id = $2 AND etat IN ('a_lire', 'a_valider')")
            .bind(etab)
            .bind(entite)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if en_attente >= MAX_PIECES_ATTENTE {
            return Err(conflit(
                "trop de pièces en attente de validation : validez, classez ou rejetez d'abord",
            ));
        }
        let id = Uuid::new_v4();
        let numero = self.numero_piece(&mut tx, etab, entite, maintenant).await?;
        let cle = ObjectStore::key_for(etab, "cg_piece", id, type_fichier.extension());
        let cle_affichage = affichage.as_ref().map(|_| {
            ObjectStore::key_for(etab, "cg_piece_affichage", id, type_fichier.extension())
        });
        let etat = if type_piece == "facture" {
            "a_valider"
        } else {
            "classee"
        };
        sqlx::query(
            "INSERT INTO ent_cg_piece_entrante (id, etablissement_id, entite_id, numero, canal, type_piece, etat, nom_affiche, mime, taille_octets, nb_pages, \
                sha256, cle_objet, cle_affichage, neutralises, texte_natif, fournisseur_id, depose_par_user_id, depose_le, maj_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$19)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(&numero)
        .bind(canal)
        .bind(type_piece)
        .bind(etat)
        .bind(nom_affiche(nom))
        .bind(mime)
        .bind(octets.len() as i64)
        .bind(nb_pages as i32)
        .bind(&empreinte)
        .bind(&cle)
        .bind(cle_affichage.as_deref().unwrap_or(&cle))
        .bind(neutralises.as_deref())
        .bind(avec_texte)
        .bind(fournisseur_id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Ligne d'abord, objets ensuite, dans la même transaction : un échec du stockage annule la ligne.
        let info = self.objet_put(&cle, &octets).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some(mime)).await?;
        if let (Some(c), Some(o)) = (&cle_affichage, &affichage) {
            let info = self.objet_put(c, o).await?;
            crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some(mime)).await?;
        }
        if let Some(texte) = &structure_facturx {
            sqlx::query("INSERT INTO ent_cg_piece_structure (etablissement_id, piece_id, texte, cree_le) VALUES ($1,$2,$3,$4)")
                .bind(etab)
                .bind(id)
                .bind(texte)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        if type_piece == "facture" {
            let par_ocr = matches!(&scan, Some(Ok(p)) if p.iter().any(|t| !t.trim().is_empty()));
            let pages: Vec<String> = match scan {
                Some(Ok(p)) if par_ocr => p,
                // Lecture du scan tentée sans résultat : aucune page vide enregistrée, « relire » pourra réessayer.
                Some(_) => Vec::new(),
                None if avec_texte || structure_facturx.is_some() => pages_texte,
                // Scan non lu (pas de lecteur, ou lecture désactivée) : même chose, la pièce pourra être relue plus tard.
                None => Vec::new(),
            };
            self.enregistrer_pages(&mut tx, etab, id, &pages, maintenant)
                .await?;
            if par_ocr {
                sqlx::query("UPDATE ent_cg_piece_entrante SET texte_ocr = TRUE WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?;
            }
            self.lire_dans(
                &mut tx,
                etab,
                entite,
                id,
                fournisseur_id,
                &pages,
                maintenant,
            )
            .await?;
        }
        geste(
            &mut tx,
            etab,
            actor,
            "piece_entrante_deposee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let dto = piece_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Dépôt d'un XML de facture déjà contrôlé : l'original est écrit tel quel (immuable, jamais servi en ligne), le texte stocké est la
    /// lecture structurée (une ligne par champ), la pièce passe à valider comme toute facture.
    #[allow(clippy::too_many_arguments)]
    async fn deposer_piece_xml(
        &self,
        etab: Uuid,
        actor: Uuid,
        nom: &str,
        octets: Vec<u8>,
        canal: &str,
        fournisseur_id: Option<Uuid>,
        empreinte: &str,
        texte: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<PieceEntranteDto, EntDbError> {
        let mime = "application/xml";
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        if let Some(f) = fournisseur_id {
            crate::comptabilite_demandes::fournisseur_actif(&mut tx, etab, f).await?;
        }
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('cg_piece:' || $1::TEXT, 0))")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if let Some(n) = self
            .piece_existante(&mut tx, etab, entite, empreinte)
            .await?
        {
            return Err(EntDbError::ConflitDossierDetail(format!(
                "ce fichier est déjà déposé : pièce {n}"
            )));
        }
        let (en_attente,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_cg_piece_entrante WHERE etablissement_id = $1 AND entite_id = $2 AND etat IN ('a_lire', 'a_valider')")
            .bind(etab)
            .bind(entite)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if en_attente >= MAX_PIECES_ATTENTE {
            return Err(conflit(
                "trop de pièces en attente de validation : validez, classez ou rejetez d'abord",
            ));
        }
        let id = Uuid::new_v4();
        let numero = self.numero_piece(&mut tx, etab, entite, maintenant).await?;
        let cle = ObjectStore::key_for(etab, "cg_piece", id, "xml");
        sqlx::query(
            "INSERT INTO ent_cg_piece_entrante (id, etablissement_id, entite_id, numero, canal, type_piece, etat, nom_affiche, mime, taille_octets, nb_pages, \
                sha256, cle_objet, cle_affichage, neutralises, texte_natif, fournisseur_id, depose_par_user_id, depose_le, maj_le) \
             VALUES ($1,$2,$3,$4,$5,'facture','a_valider',$6,$7,$8,1,$9,$10,NULL,NULL,FALSE,$11,$12,$13,$13)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(&numero)
        .bind(canal)
        .bind(nom_affiche(nom))
        .bind(mime)
        .bind(octets.len() as i64)
        .bind(empreinte)
        .bind(&cle)
        .bind(fournisseur_id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let info = self.objet_put(&cle, &octets).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some(mime)).await?;
        sqlx::query("INSERT INTO ent_cg_piece_texte (id, etablissement_id, piece_id, page, texte, cree_le) VALUES ($1,$2,$3,1,$4,$5)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(texte)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        self.lire_dans(
            &mut tx,
            etab,
            entite,
            id,
            fournisseur_id,
            &[texte.to_string()],
            maintenant,
        )
        .await?;
        geste(
            &mut tx,
            etab,
            actor,
            "piece_entrante_deposee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let dto = piece_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    async fn enregistrer_pages(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        piece: Uuid,
        pages: &[String],
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        for (k, t) in pages.iter().enumerate().take(500) {
            sqlx::query("INSERT INTO ent_cg_piece_texte (id, etablissement_id, piece_id, page, texte, cree_le) VALUES ($1,$2,$3,$4,$5,$6)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(piece)
                .bind(k as i32 + 1)
                .bind(t)
                .bind(maintenant)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
        }
        Ok(())
    }

    /// `None` : pas de lecteur, lecture des scans désactivée, ou fichier déjà déposé (inutile de le lire).
    async fn lire_scan(
        &self,
        etab: Uuid,
        empreinte: &str,
        octets: &[u8],
        extension: &str,
    ) -> Result<Option<Result<Vec<String>, String>>, EntDbError> {
        let Some(lecteur) = self.lecteur_scans() else {
            return Ok(None);
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let actif = crate::comptabilite_courriel::reglage_reception(&mut tx, etab)
            .await?
            .lecture_scans;
        let deja = self
            .piece_existante(&mut tx, etab, entite, empreinte)
            .await?
            .is_some();
        tx.commit().await.map_err(db)?;
        if !actif || deja {
            return Ok(None);
        }
        let resultat = lecteur.lire(octets, extension).await;
        if let Err(motif) = &resultat {
            tracing::warn!(motif, "lecture d'un scan impossible");
        }
        Ok(Some(resultat))
    }

    async fn piece_existante(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        entite: Uuid,
        empreinte: &str,
    ) -> Result<Option<String>, EntDbError> {
        sqlx::query_scalar("SELECT numero FROM ent_cg_piece_entrante WHERE etablissement_id = $1 AND entite_id = $2 AND sha256 = $3")
            .bind(etab)
            .bind(entite)
            .bind(empreinte)
            .fetch_optional(conn)
            .await
            .map_err(db)
    }

    async fn numero_piece(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        entite: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<String, EntDbError> {
        use chrono::Datelike;
        let annee = jour_paris_db(conn, maintenant).await?.year();
        let n = crate::comptabilite_fournisseurs::compteur(
            conn,
            etab,
            entite,
            &format!("piece_entrante:{annee}"),
        )
        .await?;
        Ok(format!("PE-{annee}-{n:05}"))
    }

    /// Enregistre un fichier refusé par l'antivirus : empreinte et motif, jamais l'objet, jamais de texte (ni lu, ni indexé).
    #[allow(clippy::too_many_arguments)]
    async fn mettre_en_quarantaine(
        &self,
        etab: Uuid,
        actor: Uuid,
        nom: &str,
        octets: &[u8],
        canal: &str,
        type_piece: &str,
        mime: &str,
        empreinte: &str,
        menace: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<PieceEntranteDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('cg_piece:' || $1::TEXT, 0))")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if let Some(n) = self
            .piece_existante(&mut tx, etab, entite, empreinte)
            .await?
        {
            return Err(EntDbError::ConflitDossierDetail(format!(
                "ce fichier est déjà enregistré : pièce {n}"
            )));
        }
        let id = Uuid::new_v4();
        let numero = self.numero_piece(&mut tx, etab, entite, maintenant).await?;
        let motif = format!("antivirus : {}", fin_de_texte(menace, 200));
        sqlx::query(
            "INSERT INTO ent_cg_piece_entrante (id, etablissement_id, entite_id, numero, canal, type_piece, etat, nom_affiche, mime, taille_octets, nb_pages, \
                sha256, quarantaine_motif, depose_par_user_id, depose_le, maj_le) \
             VALUES ($1,$2,$3,$4,$5,$6,'quarantaine',$7,$8,$9,1,$10,$11,$12,$13,$13)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(&numero)
        .bind(canal)
        .bind(type_piece)
        .bind(nom_affiche(nom))
        .bind(mime)
        .bind(octets.len() as i64)
        .bind(empreinte)
        .bind(&motif)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "piece_entrante_quarantaine",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let dto = piece_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Une passe de lecture : champs, contrôles ; propose le fournisseur d'après le SIREN, la TVA ou l'IBAN. Jamais sur une quarantaine.
    #[allow(clippy::too_many_arguments)]
    async fn lire_dans(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        entite: Uuid,
        piece: Uuid,
        fournisseur: Option<Uuid>,
        pages: &[String],
        maintenant: DateTime<Utc>,
    ) -> Result<i16, EntDbError> {
        let (etat, mime, par_ocr): (String, String, bool) = sqlx::query_as("SELECT etat, mime, texte_ocr FROM ent_cg_piece_entrante WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(piece)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if etat == "quarantaine" {
            return Err(conflit("pièce en quarantaine : jamais lue"));
        }
        let ancres_de = |lignes: Vec<(String, String)>| {
            lignes
                .into_iter()
                .map(|(champ, libelle)| lec::Ancre { champ, libelle })
                .collect::<Vec<_>>()
        };
        // XML structuré : le texte de la pièce est celui du serveur (marqueur) ; ni ancres ni règles, rien n'est deviné.
        let structuree = if mime == "application/xml" {
            lec::lire_structure(pages)
        } else {
            None
        };
        // Factur-X : la lecture du XML incorporé prime ; celle du texte imprimé la complète et sert à détecter un écart.
        let mut facturx: Option<lec::Lecture> = None;
        if structuree.is_none() {
            let texte: Option<String> = sqlx::query_scalar("SELECT texte FROM ent_cg_piece_structure WHERE etablissement_id = $1 AND piece_id = $2")
                .bind(etab)
                .bind(piece)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?;
            facturx = texte.and_then(|t| lec::lire_structure(&[t]));
        }
        let mut lecture_texte = if structuree.is_some() {
            lec::Lecture::default()
        } else {
            lec::lire(pages, &[])
        };
        let assembler = |texte: &lec::Lecture| match (&structuree, &facturx) {
            (Some(s), _) => s.clone(),
            (None, Some(x)) => lec::completer_par_texte(x, texte),
            (None, None) => texte.clone(),
        };
        let mut lecture = assembler(&lecture_texte);
        let mut fournisseur = fournisseur;
        if fournisseur.is_none() {
            fournisseur = self.fournisseur_reconnu(conn, etab, &lecture).await?;
        }
        if let (Some(f), None) = (fournisseur, &structuree) {
            let a: Vec<(String, String)> = sqlx::query_as("SELECT champ, libelle FROM ent_cg_ancre_fournisseur WHERE etablissement_id = $1 AND fournisseur_id = $2 ORDER BY utilisations, derniere_le")
                .bind(etab)
                .bind(f)
                .fetch_all(&mut *conn)
                .await
                .map_err(db)?;
            if !a.is_empty() {
                lecture_texte = lec::lire(pages, &ancres_de(a));
                lecture = assembler(&lecture_texte);
            }
        }
        let passe: i16 = sqlx::query_scalar(
            "SELECT (COALESCE(GREATEST((SELECT max(passe) FROM ent_cg_lecture_champ WHERE etablissement_id = $1 AND piece_id = $2), \
                                       (SELECT max(passe) FROM ent_cg_lecture_controle WHERE etablissement_id = $1 AND piece_id = $2)), 0) + 1)::SMALLINT",
        )
        .bind(etab)
        .bind(piece)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if par_ocr {
            comptabilite_scan(&mut lecture);
        }
        for c in &lecture.champs {
            // L'IBAN imprimé ne se conserve que masqué.
            let valeur = if c.champ == "iban" {
                iban_masque(&c.valeur)
            } else {
                c.valeur.clone()
            };
            sqlx::query(
                "INSERT INTO ent_cg_lecture_champ (id, etablissement_id, piece_id, passe, champ, valeur, source, confiance, page, debut, fin, moteur, cree_le) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(piece)
            .bind(passe)
            .bind(c.champ)
            .bind(valeur)
            .bind(c.source)
            .bind(c.confiance)
            .bind((c.page > 0).then_some(c.page as i32))
            .bind((c.page > 0).then_some(c.debut as i32))
            .bind((c.page > 0).then_some(c.fin as i32))
            .bind(match c.source {
                lec::SOURCE_STRUCTURE => "structure-1",
                _ if par_ocr => crate::comptabilite_ocr::MOTEUR_SCAN,
                _ => lec::MOTEUR,
            })
            .bind(maintenant)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        }
        // Contexte des contrôles.
        let jour = jour_paris_db(conn, maintenant).await?;
        let tolerance = parametres(conn, etab, entite)
            .await?
            .tolerance_ecart_centimes;
        let doublon = match (fournisseur, lecture.valeur("reference")) {
            (Some(f), Some(r)) => {
                let norm: String = r
                    .chars()
                    .filter(|c| c.is_alphanumeric())
                    .flat_map(char::to_uppercase)
                    .collect();
                sqlx::query_scalar(
                    "SELECT numero FROM ent_cg_facture_fournisseur WHERE etablissement_id = $1 AND fournisseur_id = $2 AND etat <> 'annulee' \
                        AND (reference_normalisee = $3 OR (date_facture = $4 AND total_ttc_centimes = $5)) ORDER BY depose_le LIMIT 1",
                )
                .bind(etab)
                .bind(f)
                .bind(norm)
                .bind(lecture.date("date_facture").unwrap_or_else(|| NaiveDate::from_ymd_opt(1900, 1, 1).unwrap_or_default()))
                .bind(lecture.montant("total_ttc").unwrap_or(-1))
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?
            }
            _ => None,
        };
        let statut_iban = match (fournisseur, lecture.valeur("iban")) {
            (None, _) | (_, None) => lec::StatutIban::SansFournisseur,
            (Some(f), Some(i)) => {
                let emp = empreinte_iban(i)?;
                let valides: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_fournisseur_banque WHERE etablissement_id = $1 AND fournisseur_id = $2 AND etat = 'valide'")
                    .bind(etab)
                    .bind(f)
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(db)?;
                let connu: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cg_fournisseur_banque WHERE etablissement_id = $1 AND fournisseur_id = $2 AND etat = 'valide' AND iban_empreinte = $3)")
                    .bind(etab)
                    .bind(f)
                    .bind(emp)
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(db)?;
                if valides == 0 {
                    lec::StatutIban::AucunValide
                } else if connu {
                    lec::StatutIban::Connu
                } else {
                    lec::StatutIban::Different
                }
            }
        };
        let mediane = match fournisseur {
            Some(f) => {
                let v: Vec<i64> = sqlx::query_scalar(
                    "SELECT total_ttc_centimes FROM ent_cg_facture_fournisseur WHERE etablissement_id = $1 AND fournisseur_id = $2 AND nature = 'facture' AND etat <> 'annulee' \
                       ORDER BY depose_le DESC LIMIT 20",
                )
                .bind(etab)
                .bind(f)
                .fetch_all(&mut *conn)
                .await
                .map_err(db)?;
                if v.len() >= 3 {
                    lec::mediane(v)
                } else {
                    None
                }
            }
            None => None,
        };
        let controles = lec::controler(
            &lecture,
            &lec::ContexteControle {
                jour,
                tolerance_centimes: tolerance.max(0),
                doublon,
                iban: statut_iban,
                fournisseur_connu: fournisseur.is_some(),
                mediane_ttc: mediane,
            },
        );
        let mut controles = controles;
        if let Some(x) = &facturx {
            controles.extend(lec::controle_ecart_structure(&lec::ecarts_structure(
                x,
                &lecture_texte,
            )));
        }
        for k in &controles {
            sqlx::query("INSERT INTO ent_cg_lecture_controle (id, etablissement_id, piece_id, passe, code, gravite, message, cree_le) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(piece)
                .bind(passe)
                .bind(k.code)
                .bind(k.gravite)
                .bind(&k.message)
                .bind(maintenant)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
        }
        if let Some(f) = fournisseur {
            sqlx::query("UPDATE ent_cg_piece_entrante SET fournisseur_id = $3, maj_le = $4 WHERE etablissement_id = $1 AND id = $2 AND (fournisseur_id IS DISTINCT FROM $3)")
                .bind(etab)
                .bind(piece)
                .bind(f)
                .bind(maintenant)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
        }
        Ok(passe)
    }

    /// Fournisseur actif reconnu d'après le SIREN, la TVA intracommunautaire ou un IBAN validé imprimés sur la pièce.
    async fn fournisseur_reconnu(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        l: &lec::Lecture,
    ) -> Result<Option<Uuid>, EntDbError> {
        if let Some(s) = l.valeur("siren") {
            let r: Option<Uuid> = sqlx::query_scalar("SELECT id FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND etat = 'actif' AND siren = $2 ORDER BY numero LIMIT 1")
                .bind(etab)
                .bind(s)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?;
            if r.is_some() {
                return Ok(r);
            }
        }
        if let Some(t) = l.valeur("tva_intracom") {
            let r: Option<Uuid> = sqlx::query_scalar("SELECT id FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND etat = 'actif' AND tva_intracom = $2 ORDER BY numero LIMIT 1")
                .bind(etab)
                .bind(t)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?;
            if r.is_some() {
                return Ok(r);
            }
        }
        if let Some(i) = l.valeur("iban") {
            let emp = empreinte_iban(i)?;
            let r: Option<Uuid> = sqlx::query_scalar(
                "SELECT b.fournisseur_id FROM ent_cg_fournisseur_banque b JOIN ent_cg_fournisseur f ON f.etablissement_id = b.etablissement_id AND f.id = b.fournisseur_id \
                  WHERE b.etablissement_id = $1 AND b.etat = 'valide' AND b.iban_empreinte = $2 AND f.etat = 'actif' ORDER BY f.numero LIMIT 1",
            )
            .bind(etab)
            .bind(emp)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
            return Ok(r);
        }
        Ok(None)
    }

    async fn pages_de(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        piece: Uuid,
    ) -> Result<Vec<(i32, String)>, EntDbError> {
        sqlx::query_as("SELECT page, texte FROM ent_cg_piece_texte WHERE etablissement_id = $1 AND piece_id = $2 ORDER BY page")
            .bind(etab)
            .bind(piece)
            .fetch_all(conn)
            .await
            .map_err(db)
    }

    /// Scan jamais lu (lecteur absent ou en échec au dépôt) : nouvelle tentative. `None` : rien à lire, ou rien de lu.
    async fn scan_a_relire(&self, etab: Uuid, id: Uuid) -> Result<Option<Vec<String>>, EntDbError> {
        let Some(lecteur) = self.lecteur_scans() else {
            return Ok(None);
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let cle: Option<String> = sqlx::query_scalar(
            "SELECT p.cle_affichage FROM ent_cg_piece_entrante p \
              WHERE p.etablissement_id = $1 AND p.id = $2 AND p.entite_id = $3 AND p.etat = 'a_valider' AND p.type_piece = 'facture' \
                AND NOT EXISTS (SELECT 1 FROM ent_cg_piece_texte t WHERE t.etablissement_id = p.etablissement_id AND t.piece_id = p.id) \
                AND NOT EXISTS (SELECT 1 FROM ent_cg_piece_structure s WHERE s.etablissement_id = p.etablissement_id AND s.piece_id = p.id)",
        )
        .bind(etab)
        .bind(id)
        .bind(entite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .flatten();
        let actif = crate::comptabilite_courriel::reglage_reception(&mut tx, etab)
            .await?
            .lecture_scans;
        tx.commit().await.map_err(db)?;
        let (Some(cle), true) = (cle, actif) else {
            return Ok(None);
        };
        let extension = cle.rsplit('.').next().unwrap_or("bin").to_string();
        match lecteur.lire(&self.objet_get(&cle).await?, &extension).await {
            Ok(lues) if lues.iter().any(|t| !t.trim().is_empty()) => Ok(Some(lues)),
            Ok(_) => Ok(None),
            Err(motif) => {
                tracing::warn!(motif, "lecture d'un scan impossible");
                Ok(None)
            }
        }
    }

    /// Relit une pièce à valider (nouvelle passe), par exemple après le choix du fournisseur : ses ancres s'appliquent.
    pub async fn cg_relire_piece_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &RelirePieceBody,
        maintenant: DateTime<Utc>,
    ) -> Result<PieceDetailDto, EntDbError> {
        self.exiger_saisie_pieces(etab, actor, role).await?;
        // Avant la transaction : la lecture d'un scan peut durer, elle ne doit retenir ni verrou ni connexion.
        let scan = self.scan_a_relire(etab, id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (etat, type_piece, fournisseur): (String, String, Option<Uuid>) =
            sqlx::query_as("SELECT etat, type_piece, fournisseur_id FROM ent_cg_piece_entrante WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 FOR UPDATE")
                .bind(etab)
                .bind(id)
                .bind(entite)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
        if etat != "a_valider" || type_piece != "facture" {
            return Err(conflit("seule une facture à valider se relit"));
        }
        if let Some(f) = b.fournisseur_id {
            crate::comptabilite_demandes::fournisseur_actif(&mut tx, etab, f).await?;
        }
        let mut pages: Vec<String> = self
            .pages_de(&mut tx, etab, id)
            .await?
            .into_iter()
            .map(|(_, t)| t)
            .collect();
        if let (true, Some(lues)) = (pages.is_empty(), scan) {
            self.enregistrer_pages(&mut tx, etab, id, &lues, maintenant)
                .await?;
            sqlx::query("UPDATE ent_cg_piece_entrante SET texte_ocr = TRUE WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?;
            pages = lues;
        }
        self.lire_dans(
            &mut tx,
            etab,
            entite,
            id,
            b.fournisseur_id.or(fournisseur),
            &pages,
            maintenant,
        )
        .await?;
        geste(
            &mut tx,
            etab,
            actor,
            "piece_entrante_lue",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.cg_piece_a(etab, actor, role, id).await
    }

    pub async fn cg_pieces_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        f: &FiltrePieces,
    ) -> Result<Vec<PieceEntranteDto>, EntDbError> {
        self.exiger_lecture_pieces(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let q =
            f.q.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| {
                    let plie: String = s
                        .chars()
                        .take(80)
                        .map(|c| match c.to_lowercase().next().unwrap_or(c) {
                            'à' | 'â' | 'ä' => 'a',
                            'é' | 'è' | 'ê' | 'ë' => 'e',
                            'î' | 'ï' => 'i',
                            'ô' | 'ö' => 'o',
                            'ù' | 'û' | 'ü' => 'u',
                            'ç' => 'c',
                            autre => autre,
                        })
                        .collect();
                    format!(
                        "%{}%",
                        plie.replace('\\', "\\\\")
                            .replace('%', "\\%")
                            .replace('_', "\\_")
                    )
                });
        let rows: Vec<LignePiece> = sqlx::query_as(&format!(
            "SELECT {COLONNES_PIECE} {JOINTURES_PIECE} WHERE p.etablissement_id = $1 AND p.entite_id = $2 \
               AND ($3::TEXT IS NULL OR p.etat = $3) AND ($4::TEXT IS NULL OR p.type_piece = $4) \
               AND ($5::TEXT IS NULL OR (p.etat <> 'quarantaine' AND EXISTS (SELECT 1 FROM ent_cg_piece_texte t WHERE t.etablissement_id = p.etablissement_id AND t.piece_id = p.id \
                    AND translate(lower(t.texte), 'àâäéèêëîïôöùûüç', 'aaaeeeeiioouuuc') LIKE $5 ESCAPE '\\'))) \
             ORDER BY p.depose_le DESC, p.id LIMIT 500"
        ))
        .bind(etab)
        .bind(entite)
        .bind(f.etat.as_deref())
        .bind(f.type_piece.as_deref())
        .bind(q)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows.into_iter().map(vers_dto).collect())
    }

    pub async fn cg_piece_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<PieceDetailDto, EntDbError> {
        self.exiger_lecture_pieces(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let appartient: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cg_piece_entrante WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3)")
            .bind(etab)
            .bind(id)
            .bind(entite)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !appartient {
            return Err(introuvable());
        }
        let piece = piece_dto(&mut tx, etab, id).await?;
        let structure = piece.mime == "application/xml";
        let pages = self
            .pages_de(&mut tx, etab, id)
            .await?
            .into_iter()
            .map(|(page, texte)| PageTexteDto {
                page,
                texte: if structure {
                    lec::texte_structure_masque(&texte)
                } else {
                    texte
                },
            })
            .collect();
        let passe: i16 = sqlx::query_scalar(
            "SELECT COALESCE(GREATEST((SELECT max(passe) FROM ent_cg_lecture_champ WHERE etablissement_id = $1 AND piece_id = $2), \
                                      (SELECT max(passe) FROM ent_cg_lecture_controle WHERE etablissement_id = $1 AND piece_id = $2)), 0)::SMALLINT",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        type LigneChamp = (
            String,
            String,
            String,
            i16,
            Option<i32>,
            Option<i32>,
            Option<i32>,
            String,
        );
        let champs: Vec<LigneChamp> = sqlx::query_as(
            "SELECT champ, valeur, source, confiance, page, debut, fin, moteur FROM ent_cg_lecture_champ WHERE etablissement_id = $1 AND piece_id = $2 AND passe = $3 ORDER BY champ",
        )
        .bind(etab)
        .bind(id)
        .bind(passe)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let controles: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT code, gravite, message FROM ent_cg_lecture_controle WHERE etablissement_id = $1 AND piece_id = $2 AND passe = $3 \
              ORDER BY CASE gravite WHEN 'fraude' THEN 0 WHEN 'alerte' THEN 1 ELSE 2 END, code",
        )
        .bind(etab)
        .bind(id)
        .bind(passe)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let validees: Vec<(String, String, bool, bool, DateTime<Utc>)> =
            sqlx::query_as("SELECT champ, valeur, propose_par_machine, identique_machine, valide_le FROM ent_cg_lecture_validee WHERE etablissement_id = $1 AND piece_id = $2 ORDER BY champ")
                .bind(etab)
                .bind(id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        Ok(PieceDetailDto {
            piece,
            pages,
            passe: i32::from(passe),
            champs: champs
                .into_iter()
                .map(
                    |(champ, valeur, source, confiance, page, debut, fin, moteur)| ChampLuDto {
                        champ,
                        valeur,
                        source,
                        confiance: i32::from(confiance),
                        page,
                        debut,
                        fin,
                        moteur,
                    },
                )
                .collect(),
            controles: controles
                .into_iter()
                .map(|(code, gravite, message)| ControleLectureDto {
                    code,
                    gravite,
                    message,
                })
                .collect(),
            validees: validees
                .into_iter()
                .map(
                    |(champ, valeur, propose_par_machine, identique_machine, valide_le)| {
                        ChampValideDto {
                            champ,
                            valeur,
                            propose_par_machine,
                            identique_machine,
                            valide_le,
                        }
                    },
                )
                .collect(),
        })
    }

    /// Lien pré-signé court vers la **copie d'affichage désarmée** (jamais l'original). Refusé pour une quarantaine.
    pub async fn cg_lien_piece_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<LienAffichageDto, EntDbError> {
        self.exiger_lecture_pieces(etab, actor, role).await?;
        if !self.presigner().is_enabled() {
            return Err(EntDbError::LiensIndisponibles);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (cle, mime, etat, num): (Option<String>, String, String, String) =
            sqlx::query_as("SELECT cle_affichage, mime, etat, numero FROM ent_cg_piece_entrante WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3")
                .bind(etab)
                .bind(id)
                .bind(entite)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
        let cle = cle
            .filter(|_| etat != "quarantaine")
            .ok_or(EntDbError::FichierAbsent)?;
        let ext = cle
            .rsplit_once('.')
            .map(|(_, e)| e.to_string())
            .unwrap_or_else(|| "bin".into());
        let link = self
            .presigner()
            .issue(
                &LinkSpec {
                    key: cle.clone(),
                    user_id: actor,
                    etablissement_id: etab,
                    disposition: if mime == "application/xml" {
                        Disposition::Attachment
                    } else {
                        Disposition::Inline
                    },
                    filename: format!("{num}.{ext}"),
                    mime,
                },
                ent_object::presign::now_unix(),
            )
            .map_err(|e| match e {
                PresignError::Disabled => EntDbError::LiensIndisponibles,
                _ => EntDbError::FichierAbsent,
            })?;
        if !self.objet_existe(&cle).await? {
            return Err(EntDbError::FichierAbsent);
        }
        Ok(LienAffichageDto {
            url: link.url,
            expires_at: link.expires_at,
        })
    }

    /// Classe sans écriture une pièce qui n'est pas une facture (relevé, autre).
    pub async fn cg_classer_piece_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ClasserPieceBody,
        maintenant: DateTime<Utc>,
    ) -> Result<PieceEntranteDto, EntDbError> {
        self.exiger_saisie_pieces(etab, actor, role).await?;
        if !["releve", "autre"].contains(&b.type_piece.as_str()) {
            return Err(refus(
                "classer en relevé ou autre (une note de frais se dépose dans les notes de frais)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let n = sqlx::query("UPDATE ent_cg_piece_entrante SET etat = 'classee', type_piece = $4, maj_le = $5 WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 AND etat IN ('a_lire', 'a_valider')")
            .bind(etab)
            .bind(id)
            .bind(entite)
            .bind(&b.type_piece)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(conflit("pièce introuvable ou déjà traitée"));
        }
        geste(
            &mut tx,
            etab,
            actor,
            "piece_entrante_classee",
            Some(id),
            Some(&b.type_piece),
            maintenant,
        )
        .await?;
        let dto = piece_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    pub async fn cg_rejeter_piece_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &RejeterPieceBody,
        maintenant: DateTime<Utc>,
    ) -> Result<PieceEntranteDto, EntDbError> {
        self.exiger_saisie_pieces(etab, actor, role).await?;
        let motif = b.motif.trim();
        if motif.is_empty() || motif.chars().count() > 300 {
            return Err(refus("motif du rejet : 1 à 300 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let n = sqlx::query("UPDATE ent_cg_piece_entrante SET etat = 'rejetee', motif_rejet = $4, maj_le = $5 WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 AND etat IN ('a_lire', 'a_valider')")
            .bind(etab)
            .bind(id)
            .bind(entite)
            .bind(motif)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(conflit("pièce introuvable ou déjà traitée"));
        }
        geste(
            &mut tx,
            etab,
            actor,
            "piece_entrante_rejetee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let dto = piece_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Valide une pièce : la personne saisit la facture (règles de CG6), confirme les champs ; la valeur validée est une autre ligne que
    /// la valeur machine. Les libellés qui précédaient les valeurs deviennent les ancres du fournisseur.
    pub async fn cg_valider_piece_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ValiderPieceBody,
        maintenant: DateTime<Utc>,
    ) -> Result<FactureDetailDto, EntDbError> {
        self.exiger_saisie_pieces(etab, actor, role).await?;
        let mut confirmes: Vec<(&'static str, String)> = Vec::new();
        for c in &b.champs {
            let nom = lec::CHAMPS
                .iter()
                .find(|x| **x == c.champ)
                .copied()
                .ok_or_else(|| refus("champ inconnu"))?;
            if confirmes.iter().any(|(n, _)| *n == nom) {
                return Err(refus("un champ ne se valide qu'une fois"));
            }
            confirmes.push((nom, valeur_champ_ok(nom, &c.valeur)?));
        }
        // Une seule transaction : la pièce est verrouillée, la facture naît et la pièce la désigne ensemble, ou rien n'est écrit.
        self.cg_exiger_un(etab, actor, role, &[Action::FacturesFournisseursDeposer])
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (numero, etat, type_piece): (String, String, String) =
            sqlx::query_as("SELECT numero, etat, type_piece FROM ent_cg_piece_entrante WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 FOR UPDATE")
                .bind(etab)
                .bind(id)
                .bind(entite)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
        if etat != "a_valider" || type_piece != "facture" {
            return Err(conflit("seule une facture à valider se valide"));
        }
        // Le dépôt de la facture suit les règles de CG6 (doublon, IBAN, rapprochement) ; la pièce en est la référence.
        let mut facture = b.facture.clone();
        facture.piece_reference = Some(numero.clone());
        let detail = self
            .deposer_facture_conn(&mut tx, etab, actor, &facture, maintenant)
            .await?;
        let f = &detail.facture;
        // Valeurs validées : celles de la facture créée, plus les champs que la personne a confirmés explicitement.
        let mut validees: Vec<(&'static str, String)> = vec![
            ("reference", f.reference_fournisseur.clone()),
            (
                "date_facture",
                f.date_facture.format("%Y-%m-%d").to_string(),
            ),
            ("total_ht", f.total_ht_centimes.to_string()),
            ("total_tva", f.total_tva_centimes.to_string()),
            ("total_ttc", f.total_ttc_centimes.to_string()),
        ];
        if facture.date_echeance.is_some() {
            validees.push((
                "date_echeance",
                f.date_echeance.format("%Y-%m-%d").to_string(),
            ));
        }
        for (n, v) in confirmes {
            match validees.iter_mut().find(|(x, _)| *x == n) {
                Some(e) => e.1 = v,
                None => validees.push((n, v)),
            }
        }
        let n = sqlx::query(
            "UPDATE ent_cg_piece_entrante SET etat = 'validee', facture_id = $3, fournisseur_id = $4, maj_le = $5 WHERE etablissement_id = $1 AND id = $2 AND etat = 'a_valider'",
        )
        .bind(etab)
        .bind(id)
        .bind(f.id)
        .bind(f.fournisseur_id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("la pièce a été traitée entre-temps"));
        }
        let passe: i16 = sqlx::query_scalar("SELECT COALESCE(max(passe), 0)::SMALLINT FROM ent_cg_lecture_champ WHERE etablissement_id = $1 AND piece_id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let machine: Vec<(String, String, Option<i32>, Option<i32>)> =
            sqlx::query_as("SELECT champ, valeur, page, debut FROM ent_cg_lecture_champ WHERE etablissement_id = $1 AND piece_id = $2 AND passe = $3")
                .bind(etab)
                .bind(id)
                .bind(passe)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        let pages: Vec<String> = self
            .pages_de(&mut tx, etab, id)
            .await?
            .into_iter()
            .map(|(_, t)| t)
            .collect();
        let a_structure: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cg_piece_structure WHERE etablissement_id = $1 AND piece_id = $2)")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        for (champ, valeur) in &validees {
            let m = machine.iter().find(|(c, ..)| c == champ);
            let identique = m.is_some_and(|(_, v, ..)| est_meme(champ, v, valeur));
            sqlx::query(
                "INSERT INTO ent_cg_lecture_validee (id, etablissement_id, piece_id, fournisseur_id, champ, valeur, propose_par_machine, identique_machine, valide_par_user_id, valide_le) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(f.fournisseur_id)
            .bind(champ)
            .bind(valeur)
            .bind(m.is_some())
            .bind(identique)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            // Ancre : le libellé qui précédait la valeur, là où la machine l'a lue (si elle a juste) ou là où la valeur s'écrit.
            // Pas d'ancre pour une pièce XML structurée : il n'y a pas de libellé imprimé à mémoriser.
            if lec::CHAMPS_A_ANCRE.contains(champ)
                && !pages
                    .first()
                    .is_some_and(|p| p.starts_with(lec::MARQUEUR_STRUCTURE))
                && !a_structure
            {
                let zone = match m {
                    Some((_, _, Some(p), Some(d))) if identique => Some((*p as usize, *d as usize)),
                    _ => lec::localiser(champ, valeur, &pages).map(|(p, d, _)| (p, d)),
                };
                if let Some(libelle) = zone.and_then(|(p, d)| lec::libelle_avant(&pages, p, d)) {
                    sqlx::query(
                        "INSERT INTO ent_cg_ancre_fournisseur (id, etablissement_id, fournisseur_id, champ, libelle, utilisations, cree_le, derniere_le) VALUES ($1,$2,$3,$4,$5,1,$6,$6) \
                         ON CONFLICT (etablissement_id, fournisseur_id, champ, libelle) DO UPDATE SET utilisations = ent_cg_ancre_fournisseur.utilisations + 1, derniere_le = EXCLUDED.derniere_le",
                    )
                    .bind(Uuid::new_v4())
                    .bind(etab)
                    .bind(f.fournisseur_id)
                    .bind(champ)
                    .bind(libelle)
                    .bind(maintenant)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                }
            }
        }
        geste(
            &mut tx,
            etab,
            actor,
            "piece_entrante_validee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(detail)
    }

    /// Exactitude de la lecture par fournisseur et par champ, sur les validations humaines.
    pub async fn cg_exactitude_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ExactitudeFournisseurDto>, EntDbError> {
        self.exiger_lecture_pieces(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<(Uuid, String, String, String, i64, i64, i64)> = sqlx::query_as(
            "SELECT v.fournisseur_id, f.numero, f.raison_sociale, v.champ, count(*)::BIGINT, count(*) FILTER (WHERE v.identique_machine)::BIGINT, \
                    (SELECT count(*) FROM ent_cg_ancre_fournisseur a WHERE a.etablissement_id = v.etablissement_id AND a.fournisseur_id = v.fournisseur_id AND a.champ = v.champ)::BIGINT \
               FROM ent_cg_lecture_validee v JOIN ent_cg_fournisseur f ON f.etablissement_id = v.etablissement_id AND f.id = v.fournisseur_id \
              WHERE v.etablissement_id = $1 GROUP BY v.etablissement_id, v.fournisseur_id, f.numero, f.raison_sociale, v.champ ORDER BY f.raison_sociale, v.champ",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    fournisseur_id,
                    fournisseur_numero,
                    fournisseur_nom,
                    champ,
                    validations,
                    identiques,
                    ancres,
                )| ExactitudeFournisseurDto {
                    fournisseur_id,
                    fournisseur_numero,
                    fournisseur_nom,
                    champ,
                    validations,
                    identiques,
                    ancres,
                },
            )
            .collect())
    }
}
