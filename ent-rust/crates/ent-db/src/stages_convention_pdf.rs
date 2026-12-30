//! Mise en page de la **convention de stage** (socle 39, lot ST1 (c)) : les données viennent du dossier (liste plate de
//! [`DonneeRendu`]), les treize articles sont ceux de la convention-type déjà en usage, l'habillage est celui de
//! l'établissement. Rien n'est interprété : une donnée reste du texte.

use ent_pdf::{
    rendre_document, Align, Bloc, Colonne, Contenu, Couleur, Gabarit, Habillage, Ligne, Meta,
    Signature, Style, Tableau,
};

use crate::documents::{DemandeRendu, ErreurRendu};

fn toutes<'a>(d: &'a DemandeRendu<'_>, cle: &str) -> Vec<&'a str> {
    d.donnees
        .iter()
        .filter(|x| x.cle == cle)
        .map(|x| x.valeur.as_str())
        .collect()
}

/// Les éléments d'une liste (`horaire.012`, …), dans l'ordre de saisie.
fn liste<'a>(d: &'a DemandeRendu<'_>, prefixe: &str) -> Vec<&'a str> {
    d.donnees
        .iter()
        .filter(|x| {
            x.cle
                .strip_prefix(prefixe)
                .is_some_and(|r| r.starts_with('.'))
        })
        .map(|x| x.valeur.as_str())
        .collect()
}

fn une<'a>(d: &'a DemandeRendu<'_>, cle: &str) -> &'a str {
    toutes(d, cle).first().copied().unwrap_or("")
}

fn champs(d: &DemandeRendu<'_>, paires: &[(&str, &str)]) -> Bloc {
    Bloc::Champs(
        paires
            .iter()
            .filter(|(_, c)| !une(d, c).trim().is_empty())
            .map(|(l, c)| (l.to_string(), une(d, c).to_string()))
            .collect(),
    )
}

fn article(blocs: &mut Vec<Bloc>, numero: u8, titre: &str, paragraphes: &[String]) {
    blocs.push(Bloc::SousTitre(format!("Article {numero} - {titre}")));
    blocs.extend(paragraphes.iter().map(|p| Bloc::Paragraphe(p.clone())));
}

pub(crate) fn rendre(d: &DemandeRendu<'_>) -> Result<Vec<u8>, ErreurRendu> {
    if une(d, "eleve.nom").is_empty()
        || une(d, "organisme.nom").is_empty()
        || une(d, "stage.du").is_empty()
    {
        return Err(ErreurRendu::Impossible(
            "élève, organisme ou dates absents de la convention".into(),
        ));
    }
    let observation = une(d, "stage.observation") == "oui";
    let mut h = match d.habillage {
        Some(h) => h.clone(),
        None => {
            let mut h = Habillage::simple(d.entite_raison_sociale);
            h.style = Style::depuis_code(d.style);
            h.couleur = d.couleur_principale.and_then(Couleur::depuis_hex);
            h.mentions_pied = d.mentions_pied.unwrap_or("").to_string();
            h
        }
    };
    h.etablissement = d.entite_raison_sociale.to_string();

    let mut blocs = vec![
        Bloc::SousTitre("L'élève".into()),
        champs(
            d,
            &[
                ("Nom et prénom", "eleve.nom"),
                ("Né(e) le", "eleve.naissance"),
                ("Classe", "eleve.classe"),
                ("Responsables légaux", "eleve.responsables"),
            ],
        ),
        Bloc::SousTitre("L'organisme d'accueil".into()),
        champs(
            d,
            &[
                ("Raison sociale", "organisme.nom"),
                ("SIRET", "organisme.siret"),
                ("Adresse", "organisme.adresse"),
                ("Lieu du stage", "organisme.site"),
                ("Représentant", "organisme.representant"),
                ("Tuteur", "organisme.tuteur"),
            ],
        ),
        Bloc::SousTitre("L'établissement".into()),
        champs(
            d,
            &[
                ("Adresse", "etablissement.adresse"),
                ("Signataire", "etablissement.signataire"),
                ("Professeur référent", "etablissement.referent"),
            ],
        ),
        Bloc::Encadre(format!(
            "{} du {} au {}",
            une(d, "stage.dispositif"),
            une(d, "stage.du"),
            une(d, "stage.au")
        )),
    ];

    let paragraphe = |t: &str| t.to_string();
    let nature = if observation {
        "séquence d'observation"
    } else {
        "période de formation en milieu professionnel"
    };
    article(&mut blocs, 1, "Objet de la convention", &[format!(
        "La présente convention a pour objet la mise en œuvre, au bénéfice de l'élève désigné, d'une {nature} réalisée \
         dans le cadre de sa formation scolaire."
    )]);
    if !une(d, "etablissement.deliberation").is_empty() {
        blocs.push(Bloc::Paragraphe(format!(
            "La convention type a été approuvée par le conseil d'administration ({}).",
            une(d, "etablissement.deliberation")
        )));
    }
    blocs.push(Bloc::SousTitre("Article 2 - Signataires".into()));
    blocs.push(Bloc::Paragraphe("La convention est signée par :".into()));
    blocs.push(Bloc::Liste(vec![
        "le chef d'établissement ;".into(),
        "le représentant de l'organisme d'accueil ;".into(),
        "l'élève ;".into(),
        "s'il est mineur, son représentant légal ;".into(),
        "le tuteur chargé du suivi de l'élève.".into(),
    ]));
    article(
        &mut blocs,
        3,
        "Finalité",
        &[paragraphe(if observation {
            "La séquence d'observation vise à sensibiliser l'élève à l'environnement technologique, économique et \
         professionnel, en lien avec les programmes d'enseignement et l'éducation à l'orientation."
        } else {
            "La période en milieu professionnel permet à l'élève d'acquérir et de mettre en œuvre les compétences prévues \
         par le référentiel de sa formation."
        })],
    );
    article(&mut blocs, 4, "Accueil et suivi de l'élève", &[paragraphe(
        "L'organisation est déterminée d'un commun accord entre le responsable de l'organisme d'accueil et le chef \
         d'établissement.",
    )]);
    let activites = liste(d, "activite");
    if !activites.is_empty() {
        blocs.push(Bloc::Paragraphe("Activités prévues :".into()));
        blocs.push(Bloc::Liste(
            activites.iter().map(|a| a.to_string()).collect(),
        ));
    }
    article(&mut blocs, 5, "Statut de l'élève", &[paragraphe(
        "Pendant toute la durée du stage, l'élève conserve son statut scolaire et reste sous l'autorité du chef \
         d'établissement. Il demeure soumis au règlement intérieur de l'établissement et ne peut prétendre à aucune \
         rémunération, sauf gratification prévue par les textes.",
    )]);
    if !une(d, "gratification").is_empty() {
        blocs.push(Bloc::Paragraphe(format!(
            "Gratification versée par l'organisme d'accueil : {}.",
            une(d, "gratification")
        )));
    }
    article(&mut blocs, 6, "Tâches confiées et obligations", &[
        paragraphe("L'élève n'a pas à concourir directement au travail de l'organisme."),
        paragraphe("Le tuteur et le professeur référent veillent au bon déroulement du stage."),
        paragraphe(
            "L'élève respecte les règles de sécurité, d'horaires et de discipline. Il est tenu au secret professionnel \
             et à la discrétion : aucun renseignement confidentiel ne figure dans son rapport.",
        ),
    ]);
    article(&mut blocs, 7, "Durée et horaires", &[
        paragraphe(
            "La durée hebdomadaire de présence ne dépasse pas 30 heures avant 15 ans et 35 heures à partir de 15 ans ; \
             la durée quotidienne ne dépasse pas 8 heures (7 heures avant 15 ans), avec une pause d'au moins 30 minutes au-delà de 4 h 30.",
        ),
        paragraphe(
            "Le repos quotidien est d'au moins 14 heures consécutives et le repos hebdomadaire de 2 jours, dimanche \
             compris. Le travail de nuit est interdit aux mineurs.",
        ),
    ]);
    let horaires = liste(d, "horaire");
    if !horaires.is_empty() {
        let mut t = Tableau::new(vec![
            Colonne::new("Jour", 1.0, Align::Gauche),
            Colonne::new("Horaires", 3.0, Align::Gauche),
        ]);
        for l in horaires {
            let (jour, plages) = l.split_once('|').unwrap_or((l, ""));
            t.lignes
                .push(Ligne::new(vec![jour.to_string(), plages.to_string()]));
        }
        blocs.push(Bloc::Tableau(t));
    }
    article(&mut blocs, 8, "Sécurité et travaux interdits", &[paragraphe(
        "L'élève ne peut en aucun cas accéder aux machines, appareils ou produits interdits aux mineurs par le Code du \
         travail (articles L4153-8 et D4153-15 à D4153-37). Il peut participer à des activités pédagogiques encadrées \
         avec des équipements de protection conformes.",
    )]);
    if !une(d, "travaux.description").is_empty() {
        blocs.push(Bloc::Paragraphe(format!(
            "Travaux réglementés prévus : {}. Ils relèvent d'une dérogation déclarée par l'établissement et par \
             l'organisme d'accueil (déclaration de l'organisme : {}), avec avis d'aptitude et encadrement.",
            une(d, "travaux.description"),
            une(d, "travaux.derogation")
        )));
    }
    article(&mut blocs, 9, "Assurances et responsabilité civile", &[
        paragraphe("L'organisme d'accueil garantit sa responsabilité civile vis-à-vis de l'élève."),
        paragraphe(
            "Le chef d'établissement assure la couverture de la responsabilité civile de l'élève pour les dommages qu'il \
             pourrait causer. Les parents complètent cette couverture par leur propre contrat.",
        ),
        format!("Assurance de l'établissement : {}.", une(d, "assurance")),
    ]);
    article(&mut blocs, 10, "Lieu, accidents et trajets", &[
        paragraphe("Le stage se déroule dans les locaux de l'organisme d'accueil et, le cas échéant, sur d'autres lieux précisés en annexe."),
        paragraphe("En cas d'accident, l'organisme d'accueil le déclare au chef d'établissement dans les 24 heures."),
        paragraphe("L'élève emprunte l'itinéraire le plus court et des moyens de transport sûrs."),
    ]);
    article(&mut blocs, 11, "Difficultés en cours de stage", &[paragraphe(
        "Tout problème (discipline, absentéisme, santé, sécurité) est signalé sans délai. En cas de danger pour l'élève, \
         le chef d'établissement peut rompre immédiatement la convention.",
    )]);
    article(
        &mut blocs,
        12,
        "Durée de validité",
        &[paragraphe(
            "La présente convention est conclue uniquement pour la durée du stage mentionné.",
        )],
    );
    article(&mut blocs, 13, "Protection des données personnelles (RGPD)", &[
        paragraphe(
            "Les données recueillies pour l'organisation du stage sont traitées par l'établissement, responsable du \
             traitement ; elles sont strictement nécessaires au suivi et peuvent être partagées avec l'organisme d'accueil.",
        ),
        paragraphe(
            "Chaque personne dispose d'un droit d'accès, de rectification, d'effacement, de limitation et d'opposition, \
             exercé auprès de la direction ; une réclamation peut être adressée à la CNIL.",
        ),
    ]);

    let signatures = liste(d, "signataire")
        .iter()
        .map(|s| {
            let (qualite, nom) = s.split_once('|').unwrap_or((s, ""));
            Signature {
                qualite: qualite.to_string(),
                nom: (!nom.is_empty()).then(|| nom.to_string()),
            }
        })
        .collect();

    Ok(rendre_document(
        Meta {
            titre: "Convention de stage".into(),
            auteur: d.entite_raison_sociale.to_string(),
            creation: None,
        },
        &h,
        &Contenu {
            gabarit: Gabarit::Contrat,
            titre: "Convention de stage".into(),
            reference: Some(format!("N° {}", d.numero_affiche)),
            blocs,
            signatures,
            ..Contenu::default()
        },
    ))
}
