//! CDI (socle 45) : routes `/cdi/*` d'`ent-api`. Droits, états, plafonds de prêt, dérogations et verrous de version sont
//! décidés par le serveur ; ce client n'en suppose aucun. Les jetons de carte ne sont jamais journalisés ni affichés.

use ent_types::cdi::{
    AttribuerExemplaireDto, AutoriteDto, CarteEmiseDto, CategorieDto, ChangerStatutDto,
    CreerAutoriteDto, CreerExemplairesDto, EmprunteurDto, EnregistrerRetourDto, ExemplaireDto,
    FaitExemplaireDto, LocalisationDto, MesPretsDto, ModifierExemplaireDto, NoticeDto,
    NoticeSaisieDto, OuvrirPretDto, ParametresCdiDto, PersonneCarteDto, PoserLocalisationDto,
    PretDto, PreterSerieDto, PretsEnfantDto, ReglerCategorieDto, ReglerParametresCdiDto,
    ReservationDto, ResultatRetourDto, RetirerExemplaireDto, SerieBilanDto, SerieClasseDto,
    SerieEditorialeDto, SujetDto,
};
use ent_types::cdi_campagne::*;
use ent_types::cdi_demande::*;
use ent_types::cdi_vie::*;
use serde_json::json;
use uuid::Uuid;

use crate::voyages::encoder;
use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Adresse de la recherche de notices : seuls les filtres renseignés partent.
pub fn adresse_recherche(
    q: &str,
    nature: &str,
    avec_retirees: bool,
    limite: i64,
    decalage: i64,
) -> String {
    let mut p: Vec<String> = Vec::new();
    if !q.trim().is_empty() {
        p.push(format!("q={}", encoder(q.trim())));
    }
    if !nature.trim().is_empty() {
        p.push(format!("nature={}", encoder(nature.trim())));
    }
    if avec_retirees {
        p.push("avec_retirees=true".to_string());
    }
    p.push(format!("limite={limite}"));
    if decalage > 0 {
        p.push(format!("decalage={decalage}"));
    }
    format!("/cdi/notices?{}", p.join("&"))
}

impl ApiClient {
    // ----- Réglages -----

    /// `GET /cdi/parametres`.
    pub async fn cdi_parametres(&self) -> Result<ParametresCdiDto, ApiError> {
        self.appel(Methode::Get, "/cdi/parametres", None).await
    }

    /// `PUT /cdi/parametres` (version lue pour une modification).
    pub async fn cdi_regler_parametres(
        &self,
        p: &ReglerParametresCdiDto,
    ) -> Result<ParametresCdiDto, ApiError> {
        self.appel(Methode::Put, "/cdi/parametres", Some(corps(p)?))
            .await
    }

    /// `GET /cdi/localisations`.
    pub async fn cdi_localisations(&self) -> Result<Vec<LocalisationDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/localisations", None).await
    }

    /// `POST /cdi/localisations` : crée (sans `id`) ou modifie un lieu de rangement.
    pub async fn cdi_poser_localisation(
        &self,
        l: &PoserLocalisationDto,
    ) -> Result<LocalisationDto, ApiError> {
        self.appel(Methode::Post, "/cdi/localisations", Some(corps(l)?))
            .await
    }

    /// `GET /cdi/categories`.
    pub async fn cdi_categories(&self) -> Result<Vec<CategorieDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/categories", None).await
    }

    /// `POST /cdi/categories` : amorce les catégories d'emprunteurs par défaut.
    pub async fn cdi_amorcer_categories(&self) -> Result<Vec<CategorieDto>, ApiError> {
        self.appel(Methode::Post, "/cdi/categories", None).await
    }

    /// `PUT /cdi/categories/{id}`.
    pub async fn cdi_regler_categorie(
        &self,
        id: Uuid,
        r: &ReglerCategorieDto,
    ) -> Result<CategorieDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/cdi/categories/{id}"),
            Some(corps(r)?),
        )
        .await
    }

    // ----- Référentiels du catalogue -----

    /// `GET /cdi/autorites?q=`.
    pub async fn cdi_autorites(&self, q: &str) -> Result<Vec<AutoriteDto>, ApiError> {
        let chemin = if q.trim().is_empty() {
            "/cdi/autorites".to_string()
        } else {
            format!("/cdi/autorites?q={}", encoder(q.trim()))
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /cdi/autorites`.
    pub async fn cdi_creer_autorite(&self, a: &CreerAutoriteDto) -> Result<AutoriteDto, ApiError> {
        self.appel(Methode::Post, "/cdi/autorites", Some(corps(a)?))
            .await
    }

    /// `GET /cdi/sujets`.
    pub async fn cdi_sujets(&self) -> Result<Vec<SujetDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/sujets", None).await
    }

    /// `POST /cdi/sujets`.
    pub async fn cdi_creer_sujet(
        &self,
        libelle: &str,
        parent_id: Option<Uuid>,
    ) -> Result<SujetDto, ApiError> {
        self.appel(
            Methode::Post,
            "/cdi/sujets",
            Some(json!({ "libelle": libelle, "parent_id": parent_id })),
        )
        .await
    }

    /// `GET /cdi/series` : séries éditoriales (titres de collection).
    pub async fn cdi_series_editoriales(&self) -> Result<Vec<SerieEditorialeDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/series", None).await
    }

    /// `POST /cdi/series`.
    pub async fn cdi_creer_serie_editoriale(
        &self,
        titre: &str,
    ) -> Result<SerieEditorialeDto, ApiError> {
        self.appel(
            Methode::Post,
            "/cdi/series",
            Some(json!({ "titre": titre })),
        )
        .await
    }

    // ----- Catalogue -----

    /// `GET /cdi/notices` (voir [`adresse_recherche`]).
    pub async fn cdi_notices(
        &self,
        q: &str,
        nature: &str,
        avec_retirees: bool,
        limite: i64,
        decalage: i64,
    ) -> Result<Vec<NoticeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &adresse_recherche(q, nature, avec_retirees, limite, decalage),
            None,
        )
        .await
    }

    /// `GET /cdi/notices/{id}`.
    pub async fn cdi_notice(&self, id: Uuid) -> Result<NoticeDto, ApiError> {
        self.appel(Methode::Get, &format!("/cdi/notices/{id}"), None)
            .await
    }

    /// `POST /cdi/notices`.
    pub async fn cdi_creer_notice(&self, n: &NoticeSaisieDto) -> Result<NoticeDto, ApiError> {
        self.appel(Methode::Post, "/cdi/notices", Some(corps(n)?))
            .await
    }

    /// `PUT /cdi/notices/{id}` (version lue obligatoire).
    pub async fn cdi_modifier_notice(
        &self,
        id: Uuid,
        n: &NoticeSaisieDto,
    ) -> Result<NoticeDto, ApiError> {
        self.appel(Methode::Put, &format!("/cdi/notices/{id}"), Some(corps(n)?))
            .await
    }

    /// `POST /cdi/notices/{id}/fusion`.
    pub async fn cdi_fusionner_notices(
        &self,
        garder: Uuid,
        d: &FusionCdiDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/notices/{garder}/fusion"),
            Some(json!(d)),
        )
        .await
    }

    /// `POST /cdi/autorites/{id}/fusion`.
    pub async fn cdi_fusionner_autorites(
        &self,
        garder: Uuid,
        d: &FusionCdiDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/autorites/{garder}/fusion"),
            Some(json!(d)),
        )
        .await
    }

    /// `POST /cdi/notices/{id}/retrait`.
    pub async fn cdi_retirer_notice(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/notices/{id}/retrait"),
            Some(json!({})),
        )
        .await
    }

    // ----- Exemplaires -----

    /// `GET /cdi/notices/{id}/exemplaires`.
    pub async fn cdi_exemplaires(&self, notice: Uuid) -> Result<Vec<ExemplaireDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/cdi/notices/{notice}/exemplaires"),
            None,
        )
        .await
    }

    /// `POST /cdi/exemplaires` : crée un lot d'exemplaires (codes-barres issus du compteur).
    pub async fn cdi_creer_exemplaires(
        &self,
        c: &CreerExemplairesDto,
    ) -> Result<Vec<ExemplaireDto>, ApiError> {
        self.appel(Methode::Post, "/cdi/exemplaires", Some(corps(c)?))
            .await
    }

    /// `GET /cdi/exemplaires/par-code/{code}` : le « scan » d'un code-barres.
    pub async fn cdi_exemplaire_par_code(&self, code: &str) -> Result<ExemplaireDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/cdi/exemplaires/par-code/{}", encoder(code.trim())),
            None,
        )
        .await
    }

    /// `PUT /cdi/exemplaires/{id}` : lieu, état, cote.
    pub async fn cdi_modifier_exemplaire(
        &self,
        id: Uuid,
        m: &ModifierExemplaireDto,
    ) -> Result<ExemplaireDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/cdi/exemplaires/{id}"),
            Some(corps(m)?),
        )
        .await
    }

    /// `POST /cdi/exemplaires/{id}/statut`.
    pub async fn cdi_statut_exemplaire(
        &self,
        id: Uuid,
        s: &ChangerStatutDto,
    ) -> Result<ExemplaireDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/exemplaires/{id}/statut"),
            Some(corps(s)?),
        )
        .await
    }

    /// `POST /cdi/exemplaires/{id}/retrait` : désherbage (motif et devenir obligatoires).
    pub async fn cdi_retirer_exemplaire(
        &self,
        id: Uuid,
        r: &RetirerExemplaireDto,
    ) -> Result<ExemplaireDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/exemplaires/{id}/retrait"),
            Some(corps(r)?),
        )
        .await
    }

    /// `GET /cdi/exemplaires/{id}/faits` : l'historique de l'exemplaire.
    pub async fn cdi_faits_exemplaire(&self, id: Uuid) -> Result<Vec<FaitExemplaireDto>, ApiError> {
        self.appel(Methode::Get, &format!("/cdi/exemplaires/{id}/faits"), None)
            .await
    }

    // ----- Cartes, comptoir -----

    /// `POST /cdi/cartes` : émet une carte ; le jeton n'est rendu qu'une fois.
    pub async fn cdi_emettre_carte(
        &self,
        personne_id: Uuid,
        categorie: &str,
    ) -> Result<CarteEmiseDto, ApiError> {
        self.appel(
            Methode::Post,
            "/cdi/cartes",
            Some(json!({ "personne_id": personne_id, "categorie": categorie })),
        )
        .await
    }

    /// `GET /cdi/cartes/personnes?q=` : cherche une personne pour lui émettre une carte (2 lettres au moins).
    pub async fn cdi_chercher_personnes(&self, q: &str) -> Result<Vec<PersonneCarteDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/cdi/cartes/personnes?q={}", encoder(q.trim())),
            None,
        )
        .await
    }

    /// `POST /cdi/cartes/{personne}/revocation`.
    pub async fn cdi_revoquer_carte(&self, personne_id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/cartes/{personne_id}/revocation"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /cdi/comptoir/emprunteur` : identité minimale lue sur une carte.
    pub async fn cdi_emprunteur(&self, jeton: &str) -> Result<EmprunteurDto, ApiError> {
        self.appel(
            Methode::Post,
            "/cdi/comptoir/emprunteur",
            Some(json!({ "jeton": jeton })),
        )
        .await
    }

    /// `POST /cdi/comptoir/prets-en-cours`.
    pub async fn cdi_prets_en_cours(&self, jeton: &str) -> Result<Vec<PretDto>, ApiError> {
        self.appel(
            Methode::Post,
            "/cdi/comptoir/prets-en-cours",
            Some(json!({ "jeton": jeton })),
        )
        .await
    }

    /// Emprunteur choisi par son nom (CDI-147) : identité, comptes et prêts.
    pub async fn cdi_emprunteur_personne(&self, personne: Uuid) -> Result<EmprunteurDto, ApiError> {
        self.appel(
            Methode::Post,
            "/cdi/comptoir/emprunteur",
            Some(json!({ "personne_id": personne })),
        )
        .await
    }

    pub async fn cdi_etiquettes(&self, f: &EtiquettesCdiDto) -> Result<PlancheCdiDto, ApiError> {
        self.appel(Methode::Post, "/cdi/exemplaires/etiquettes", Some(json!(f)))
            .await
    }

    pub async fn cdi_cartes_classe(&self, d: &CartesClasseDto) -> Result<PlancheCdiDto, ApiError> {
        self.appel(Methode::Post, "/cdi/cartes/classe", Some(json!(d)))
            .await
    }

    pub async fn cdi_campagne_retour(
        &self,
        d: &CampagneRetourDto,
    ) -> Result<BilanCampagneDto, ApiError> {
        self.appel(Methode::Post, "/cdi/campagne-retour", Some(json!(d)))
            .await
    }

    pub async fn cdi_prets_importer(
        &self,
        d: &ImportPretsDto,
    ) -> Result<ResultatImportPretsDto, ApiError> {
        self.appel(Methode::Post, "/cdi/prets/import", Some(json!(d)))
            .await
    }

    pub async fn cdi_prets_personne(&self, personne: Uuid) -> Result<Vec<PretDto>, ApiError> {
        self.appel(
            Methode::Post,
            "/cdi/comptoir/prets-en-cours",
            Some(json!({ "personne_id": personne })),
        )
        .await
    }

    /// `POST /cdi/prets`.
    pub async fn cdi_ouvrir_pret(&self, o: &OuvrirPretDto) -> Result<PretDto, ApiError> {
        self.appel(Methode::Post, "/cdi/prets", Some(corps(o)?))
            .await
    }

    /// `POST /cdi/prets/internat` : prêt à l'internat (mêmes règles, canal distinct).
    pub async fn cdi_ouvrir_pret_internat(&self, o: &OuvrirPretDto) -> Result<PretDto, ApiError> {
        self.appel(Methode::Post, "/cdi/prets/internat", Some(corps(o)?))
            .await
    }

    /// `POST /cdi/retours`.
    pub async fn cdi_retour(
        &self,
        r: &EnregistrerRetourDto,
    ) -> Result<ResultatRetourDto, ApiError> {
        self.appel(Methode::Post, "/cdi/retours", Some(corps(r)?))
            .await
    }

    /// `POST /cdi/prets/{id}/prolongation` (comptoir).
    pub async fn cdi_prolonger(&self, id: Uuid) -> Result<PretDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/prets/{id}/prolongation"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /cdi/prets/deliement` : délie les prêts des élèves partis (le serveur applique le délai réglé).
    pub async fn cdi_delier_prets(&self) -> Result<serde_json::Value, ApiError> {
        self.appel(Methode::Post, "/cdi/prets/deliement", Some(json!({})))
            .await
    }

    /// `POST /cdi/reservations/expiration` : libère les mises de côté échues.
    pub async fn cdi_expirer_reservations(&self) -> Result<serde_json::Value, ApiError> {
        self.appel(
            Methode::Post,
            "/cdi/reservations/expiration",
            Some(json!({})),
        )
        .await
    }

    // ----- Séries de classe -----

    /// `GET /cdi/series-classe`.
    pub async fn cdi_series_classe(&self) -> Result<Vec<SerieClasseDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/series-classe", None).await
    }

    /// `POST /cdi/series-classe`.
    pub async fn cdi_preter_serie(&self, p: &PreterSerieDto) -> Result<SerieClasseDto, ApiError> {
        self.appel(Methode::Post, "/cdi/series-classe", Some(corps(p)?))
            .await
    }

    /// `POST /cdi/series-classe/{id}/attributions`.
    pub async fn cdi_attribuer_serie(
        &self,
        id: Uuid,
        a: &AttribuerExemplaireDto,
    ) -> Result<SerieClasseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/series-classe/{id}/attributions"),
            Some(corps(a)?),
        )
        .await
    }

    /// `GET /cdi/infos` : règlement et liens utiles.
    pub async fn cdi_infos(&self) -> Result<InfosCdiDto, ApiError> {
        self.appel(Methode::Get, "/cdi/infos", None).await
    }

    pub async fn cdi_poser_reglement(&self, d: &ReglementCdiDto) -> Result<(), ApiError> {
        self.appel(Methode::Put, "/cdi/reglement", Some(json!(d)))
            .await
    }

    pub async fn cdi_ajouter_ressource(&self, n: &NouvelleRessourceCdiDto) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/cdi/ressources", Some(json!(n)))
            .await
    }

    pub async fn cdi_retirer_ressource(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/ressources/{id}/retrait"),
            Some(json!({})),
        )
        .await
    }

    pub async fn cdi_bilan_annuel(&self) -> Result<BilanAnnuelCdiDto, ApiError> {
        self.appel(Methode::Get, "/cdi/bilan-annuel", None).await
    }

    pub async fn cdi_controle_conservation(&self) -> Result<ControleConservationCdiDto, ApiError> {
        self.appel(Methode::Get, "/cdi/controle-conservation", None)
            .await
    }

    pub async fn cdi_appeler_adulte(&self) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/cdi/aide", Some(json!({})))
            .await
    }

    /// `GET /cdi/demandes-pret` : ce qui attend au comptoir.
    pub async fn cdi_demandes_pret(&self) -> Result<Vec<DemandePretDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/demandes-pret", None).await
    }

    pub async fn cdi_valider_demande(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/demandes-pret/{id}/validation"),
            Some(json!({})),
        )
        .await
    }

    pub async fn cdi_refuser_demande(
        &self,
        id: Uuid,
        d: &RefuserDemandeDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/demandes-pret/{id}/refus"),
            Some(json!(d)),
        )
        .await
    }

    pub async fn cdi_reglage_pret_mobile(&self) -> Result<ReglagePretMobileDto, ApiError> {
        self.appel(Methode::Get, "/cdi/pret-mobile", None).await
    }

    pub async fn cdi_regler_pret_mobile(&self, r: &ReglagePretMobileDto) -> Result<(), ApiError> {
        self.appel(Methode::Put, "/cdi/pret-mobile", Some(json!(r)))
            .await
    }

    /// `GET /cdi/export-unimarc`.
    pub async fn cdi_exporter_unimarc(&self) -> Result<ExportUnimarcDto, ApiError> {
        self.appel(Methode::Get, "/cdi/export-unimarc", None).await
    }

    /// `POST /cdi/series-classe/{id}/transfert`.
    pub async fn cdi_transferer_serie(
        &self,
        id: Uuid,
        d: &TransfertSerieDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/series-classe/{id}/transfert"),
            Some(json!(d)),
        )
        .await
    }

    /// `GET /cdi/series-classe/{id}/bilan`.
    pub async fn cdi_bilan_serie(&self, id: Uuid) -> Result<SerieBilanDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/cdi/series-classe/{id}/bilan"),
            None,
        )
        .await
    }

    // ----- Emprunteur et famille -----

    /// `GET /cdi/moi/prets` : mes prêts et mes réservations.
    pub async fn cdi_mes_prets(&self) -> Result<MesPretsDto, ApiError> {
        self.appel(Methode::Get, "/cdi/moi/prets", None).await
    }

    /// `POST /cdi/moi/reservations`.
    pub async fn cdi_reserver(&self, notice_id: Uuid) -> Result<ReservationDto, ApiError> {
        self.appel(
            Methode::Post,
            "/cdi/moi/reservations",
            Some(json!({ "notice_id": notice_id })),
        )
        .await
    }

    /// `POST /cdi/moi/reservations/{id}/annulation`.
    pub async fn cdi_annuler_reservation(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/moi/reservations/{id}/annulation"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /cdi/moi/prets/{id}/prolongation`.
    pub async fn cdi_prolonger_mon_pret(&self, id: Uuid) -> Result<PretDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/moi/prets/{id}/prolongation"),
            Some(json!({})),
        )
        .await
    }

    /// Demande au documentaliste les titres en prêt de son enfant.
    pub async fn cdi_demander_titres(&self, eleve: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/enfants/{eleve}/titres/demande"),
            Some(json!({})),
        )
        .await
    }

    /// Élèves partis ou sur le départ avec des documents.
    pub async fn cdi_departs(&self) -> Result<Vec<ent_types::cdi::DepartPretDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/departs", None).await
    }

    /// `GET /cdi/enfants/{eleve}/prets` : des nombres et une échéance, aucun titre (vue de la famille).
    pub async fn cdi_prets_enfant(&self, eleve: Uuid) -> Result<PretsEnfantDto, ApiError> {
        self.appel(Methode::Get, &format!("/cdi/enfants/{eleve}/prets"), None)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_recherche_n_envoie_que_les_filtres_renseignes() {
        assert_eq!(
            adresse_recherche("", "", false, 20, 0),
            "/cdi/notices?limite=20"
        );
        assert_eq!(
            adresse_recherche(" Hugo & fils ", "livre", true, 20, 40),
            "/cdi/notices?q=Hugo%20%26%20fils&nature=livre&avec_retirees=true&limite=20&decalage=40"
        );
    }
}
