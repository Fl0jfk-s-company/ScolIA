//! CDI (socle 45) : les types JSON de `ent-types::cdi` (utilisés par les écrans web) sont **identiques** à ceux
//! d'`ent-db` (que sert `ent-api`), et les listes fermées proposées à l'écran sont celles de `domain-eleve`.
//! Sans base de données : on sérialise un exemple côté serveur, on le relit côté écran, on compare le JSON.

use chrono::{NaiveDate, TimeZone, Utc};
use domain_eleve::{
    Adaptation, DevenirRetrait, EtatExemplaire, ModeAcquisition, NatureNotice, NiveauLecture,
    RoleAuteur, StatutExemplaire,
};
use ent_db::cdi as db;
use ent_db::cdi_pret as pret;
use ent_db::cdi_reservation as resa;
use ent_db::cdi_serie as serie;
use ent_types::cdi as dto;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

/// Le JSON du serveur se relit en type d'écran et se re-sérialise à l'identique (mêmes clés, mêmes valeurs).
fn identique<S: Serialize, D: DeserializeOwned + Serialize>(serveur: &S) {
    let v: Value = serde_json::to_value(serveur).unwrap();
    let d: D = serde_json::from_value(v.clone())
        .unwrap_or_else(|e| panic!("le type d'écran refuse le JSON du serveur : {e} ; {v}"));
    assert_eq!(
        serde_json::to_value(&d).unwrap(),
        v,
        "le type d'écran perd ou ajoute un champ"
    );
}

/// Le JSON de l'écran se relit côté serveur (aucun champ obligatoire manquant).
fn acceptee<D: Serialize, S: DeserializeOwned>(ecran: &D) {
    let v = serde_json::to_value(ecran).unwrap();
    serde_json::from_value::<S>(v.clone())
        .unwrap_or_else(|e| panic!("le serveur refuserait l'envoi de l'écran : {e} ; {v}"));
}

fn id() -> Uuid {
    Uuid::from_u128(7)
}

#[test]
fn reponses_du_serveur_lues_par_l_ecran() {
    let instant = Utc.with_ymd_and_hms(2027, 3, 1, 9, 30, 0).unwrap();
    let jour = NaiveDate::from_ymd_opt(2027, 3, 12);
    identique::<_, dto::ParametresCdiDto>(&db::ParametresCdi {
        actif: true,
        catalogue_public: false,
        delai_deliement_jours: 30,
        mode: "sigb".into(),
        version: 2,
    });
    identique::<_, dto::LocalisationDto>(&db::LocalisationVue {
        id: id(),
        libelle: "Salle du CDI".into(),
        site_id: None,
        salle_id: Some(id()),
        actif: true,
    });
    identique::<_, dto::AutoriteDto>(&db::AutoriteVue {
        id: id(),
        nom: "Hugo".into(),
        prenom: Some("Victor".into()),
    });
    identique::<_, dto::SujetDto>(&db::SujetVue {
        id: id(),
        libelle: "Histoire".into(),
        parent_id: None,
    });
    identique::<_, dto::SerieEditorialeDto>(&db::SerieVue {
        id: id(),
        titre: "Rougon-Macquart".into(),
    });
    identique::<_, dto::NoticeDto>(&db::NoticeVue {
        id: id(),
        nature: "livre".into(),
        titre: "Germinal".into(),
        sous_titre: None,
        serie_id: Some(id()),
        rang_serie: Some(13),
        editeur: Some("Gallimard".into()),
        collection: None,
        annee: Some(1885),
        isbn13: Some("9782070360024".into()),
        issn: None,
        langue: "fr".into(),
        pages: Some(600),
        niveau: "lycee".into(),
        genre_code: None,
        resume: Some("Les mines.".into()),
        cote: Some("R ZOL".into()),
        adaptation: "aucune".into(),
        avertissement: None,
        lien_ressource: None,
        origine: "achat".into(),
        date_parution: jour,
        etat: "active".into(),
        version: 3,
        auteurs: vec![db::AuteurNotice {
            autorite_id: id(),
            nom: "Zola".into(),
            prenom: Some("Émile".into()),
            role: "auteur".into(),
        }],
        sujets: vec![db::SujetVue {
            id: id(),
            libelle: "Naturalisme".into(),
            parent_id: None,
        }],
        exemplaires: 3,
        disponibles: 1,
    });
    identique::<_, dto::ExemplaireDto>(&db::ExemplaireVue {
        id: id(),
        notice_id: Some(id()),
        titre: Some("Germinal".into()),
        domaine: "cdi".into(),
        code_barres: "CDI00000012".into(),
        cote: None,
        localisation_id: id(),
        localisation: "Rayon romans".into(),
        etat: "bon".into(),
        statut: "disponible".into(),
        acquisition_mode: "achat".into(),
        acquis_le: jour,
        prix_centimes: Some(1250),
        retire_le: Some(instant),
        retrait_devenir: Some("pilon".into()),
        version: 1,
    });
    identique::<_, dto::FaitExemplaireDto>(&db::FaitExemplaire {
        a: instant,
        type_: "statut".into(),
        avant: Some("disponible".into()),
        apres: Some("perdu".into()),
        acteur_user_id: Some(id()),
        motif: Some("disparu".into()),
    });
    identique::<_, dto::CategorieDto>(&pret::CategorieVue {
        id: id(),
        code: "eleve_college".into(),
        libelle: "Élève de collège".into(),
        max_documents: 3,
        duree_jours: 14,
        prolongations: 1,
        reservation: true,
        version: 1,
    });
    identique::<_, dto::PersonneCarteDto>(&pret::PersonneCarteVue {
        personne_id: id(),
        nom: "Martin".into(),
        prenom: Some("Léa".into()),
        a_carte: true,
    });
    identique::<_, dto::CarteEmiseDto>(&pret::CarteEmise {
        carte_id: id(),
        jeton: "jeton".into(),
        categorie: "personnel".into(),
    });
    identique::<_, dto::EmprunteurDto>(&pret::EmprunteurVue {
        personne_id: id(),
        nom: "Martin".into(),
        prenom: None,
        categorie: "eleve_lycee".into(),
        max_documents: 5,
        en_cours: 2,
        en_retard: 1,
    });
    let un_pret = pret::PretVue {
        id: id(),
        exemplaire_id: id(),
        code_barres: "CDI00000012".into(),
        titre: Some("Germinal".into()),
        ouvert_le: instant,
        echeance: jour.unwrap(),
        prolongations: 1,
        en_retard: true,
    };
    identique::<_, dto::PretDto>(&un_pret);
    identique::<_, dto::ResultatRetourDto>(&pret::ResultatRetour {
        resultat: "rendu",
        exemplaire_id: id(),
        pret_id: Some(id()),
        en_retard: false,
    });
    let une_resa = resa::ReservationVue {
        id: id(),
        notice_id: id(),
        titre: Some("Dune".into()),
        etat: "disponible".into(),
        rang: None,
        expire_le: Some(instant),
    };
    identique::<_, dto::ReservationDto>(&une_resa);
    identique::<_, dto::MesPretsDto>(&resa::MesPrets {
        prets: vec![un_pret],
        reservations: vec![une_resa],
    });
    identique::<_, dto::PretsEnfantDto>(&resa::PretsEnfant {
        en_cours: 2,
        en_retard: 0,
        prochaine_echeance: jour,
    });
    let une_serie = serie::SerieVue {
        id: id(),
        notice_id: id(),
        titre: Some("Germinal".into()),
        professeur_nom: "Mme Roux".into(),
        ouverte_le: instant,
        close_le: None,
        total: 30,
        rendus: 12,
        a_rendre: 18,
        attribues: 20,
    };
    identique::<_, dto::SerieClasseDto>(&une_serie);
    identique::<_, dto::SerieBilanDto>(&serie::SerieBilan {
        serie: une_serie,
        manquants: vec![serie::ManquantVue {
            exemplaire_id: id(),
            code_barres: "CDI00000013".into(),
            eleve_id: Some(id()),
            eleve_nom: Some("Martin".into()),
            eleve_prenom: Some("Léa".into()),
            hors_cours: false,
        }],
    });
}

#[test]
fn envois_de_l_ecran_acceptes_par_le_serveur() {
    acceptee::<_, db::ReglerParametresCdi>(&dto::ReglerParametresCdiDto {
        actif: true,
        catalogue_public: false,
        delai_deliement_jours: 30,
        mode: "sigb".into(),
        version: None,
    });
    acceptee::<_, db::PoserLocalisationCdi>(&dto::PoserLocalisationDto {
        id: None,
        libelle: "Salle".into(),
        site_id: None,
        salle_id: None,
        actif: true,
    });
    acceptee::<_, db::CreerAutorite>(&dto::CreerAutoriteDto {
        nom: "Hugo".into(),
        prenom: None,
    });
    acceptee::<_, db::NoticeSaisie>(&dto::NoticeSaisieDto {
        nature: "livre".into(),
        titre: "Germinal".into(),
        auteurs: vec![dto::AuteurSaisiDto {
            autorite_id: id(),
            role: "auteur".into(),
        }],
        sujets: vec![id()],
        ..Default::default()
    });
    acceptee::<_, db::CreerExemplaires>(&dto::CreerExemplairesDto {
        notice_id: id(),
        nombre: 2,
        localisation_id: id(),
        etat: None,
        acquisition_mode: None,
        acquis_le: None,
        prix_centimes: None,
        cote: None,
        code_barres: None,
    });
    acceptee::<_, db::ModifierExemplaire>(&dto::ModifierExemplaireDto {
        localisation_id: None,
        etat: Some("use".into()),
        cote: None,
        version: 1,
    });
    acceptee::<_, db::ChangerStatut>(&dto::ChangerStatutDto {
        statut: "perdu".into(),
        motif: Some("disparu".into()),
        version: 1,
    });
    acceptee::<_, db::RetirerExemplaire>(&dto::RetirerExemplaireDto {
        devenir: "pilon".into(),
        motif: "abîmé".into(),
        version: 1,
    });
    acceptee::<_, pret::ReglerCategorie>(&dto::ReglerCategorieDto {
        max_documents: 3,
        duree_jours: 14,
        prolongations: 1,
        reservation: true,
        version: 1,
    });
    acceptee::<_, pret::OuvrirPret>(&dto::OuvrirPretDto {
        jeton: "j".into(),
        personne_id: None,
        code_barres: "CDI00000012".into(),
        derogation_motif: None,
    });
    acceptee::<_, pret::EnregistrerRetour>(&dto::EnregistrerRetourDto {
        code_barres: "CDI00000012".into(),
        etat: None,
    });
    acceptee::<_, serie::PreterSerie>(&dto::PreterSerieDto {
        jeton: "j".into(),
        codes_barres: vec!["A".into()],
        derogation_motif: None,
    });
    acceptee::<_, serie::AttribuerExemplaire>(&dto::AttribuerExemplaireDto {
        code_barres: "A".into(),
        eleve_id: id(),
    });
}

fn codes_de(liste: &[(&str, &str)]) -> Vec<String> {
    liste.iter().map(|(c, _)| (*c).to_string()).collect()
}

#[test]
fn listes_fermees_alignees_sur_le_serveur() {
    macro_rules! aligne {
        ($ecran:expr, $type:ty) => {
            assert_eq!(
                codes_de($ecran),
                <$type>::TOUS
                    .iter()
                    .map(|x| x.code().to_string())
                    .collect::<Vec<_>>(),
                stringify!($type)
            );
        };
    }
    aligne!(dto::NATURES, NatureNotice);
    aligne!(dto::ROLES_AUTEUR, RoleAuteur);
    aligne!(dto::ADAPTATIONS, Adaptation);
    aligne!(dto::ETATS_EXEMPLAIRE, EtatExemplaire);
    aligne!(dto::STATUTS_EXEMPLAIRE, StatutExemplaire);
    aligne!(dto::MODES_ACQUISITION, ModeAcquisition);
    aligne!(dto::DEVENIRS_RETRAIT, DevenirRetrait);
    // Les niveaux sont proposés « Tous » d'abord : même ensemble, ordre d'écran.
    let mut a = codes_de(dto::NIVEAUX_LECTURE);
    let mut b: Vec<String> = NiveauLecture::TOUS
        .iter()
        .map(|x| x.code().to_string())
        .collect();
    a.sort();
    b.sort();
    assert_eq!(a, b, "NiveauLecture");
}
