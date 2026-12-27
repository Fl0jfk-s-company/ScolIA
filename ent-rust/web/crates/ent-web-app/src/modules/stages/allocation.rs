//! Allocation de PFMP en mode suivi (socle 39, lot ST6) : tableau du gestionnaire (échéances, attestations, calcul,
//! contrôle, report, versement), décisions annuelles et pièces, barème ; et l'état vu par l'élève et ses
//! responsables. Le serveur décide de tous les droits et de tous les montants. Aucune coordonnée bancaire.

use chrono::NaiveDate;
use ent_types::stages_allocation::*;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::date_en_phrase;

const NIVEAUX: [(&str, &str); 13] = [
    ("cap_1", "CAP, 1re année"),
    ("cap_2", "CAP, 2e année"),
    ("cap_un_an", "CAP en un an"),
    ("bac_2de", "Bac pro, seconde"),
    ("bac_1re", "Bac pro, première"),
    ("bac_tle", "Bac pro, terminale"),
    ("bac_un_an", "Bac pro en un an"),
    ("bma_1", "BMA / DTMS, 1re année"),
    ("bma_2", "BMA / DTMS, 2e année"),
    ("cs_3", "Certificat de spécialisation, niveau 3"),
    ("cs_4", "Certificat de spécialisation, niveau 4"),
    ("fcil_3", "FCIL, niveau 3"),
    ("fcil_4", "FCIL, niveau 4"),
];

const PIECES: [(&str, &str); 8] = [
    ("identite", "Pièce d'identité"),
    ("filiation", "Justificatif de filiation"),
    ("rib", "RIB (saisi dans ApLyPro, jamais ici)"),
    ("autorisation", "Autorisation des responsables"),
    ("convention", "Convention"),
    ("avenant", "Avenant"),
    ("attestation", "Attestation"),
    ("autre", "Autre pièce"),
];

fn options(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(c, n)| (c.to_string(), n.to_string()))
        .collect()
}

fn libelle_piece(code: &str) -> String {
    PIECES
        .iter()
        .find(|p| p.0 == code)
        .map_or(code, |p| p.1)
        .to_string()
}

pub(crate) fn euros(c: u32) -> String {
    format!("{},{:02} €", c / 100, c % 100)
}

/// « 40 », « 40,5 » ou « 40.50 » en centimes.
fn lire_euros(t: &str) -> Option<u32> {
    let t = t.trim().replace(',', ".");
    let (e, c) = t.split_once('.').unwrap_or((t.as_str(), ""));
    if e.is_empty() || c.len() > 2 || !c.chars().all(|x| x.is_ascii_digit()) {
        return None;
    }
    let euros: u32 = e.parse().ok()?;
    let cents: u32 = if c.is_empty() {
        0
    } else {
        format!("{c:0<2}").parse().ok()?
    };
    euros.checked_mul(100)?.checked_add(cents)
}

fn etat_allocation(etat: &str) -> (&'static str, TonEtat) {
    match etat {
        "calculee" => ("Calculée, à contrôler", TonEtat::Neutre),
        "controlee" => ("Contrôlée, à reporter dans ApLyPro", TonEtat::Neutre),
        "reportee_aplypro" => ("Reportée dans ApLyPro", TonEtat::Ok),
        "versement_constate" => ("Versement constaté", TonEtat::Ok),
        _ => ("À calculer", TonEtat::Neutre),
    }
}

fn libelle_signal(code: &str) -> &'static str {
    match code {
        "titulaire_a_choisir" => "Désigner le responsable qui reçoit",
        "beneficiaire_a_traiter" => "Bénéficiaire à traiter à la main",
        "autorisation_absente" => "Pas d'autorisation : versement au responsable",
        "plafond_non_renseigne" => "Plafond non renseigné au barème : à vérifier",
        "plafond_atteint" => "Plafond annuel atteint",
        "aucun_montant" => "Aucun montant dû",
        "absence_hors_attestation" => "Une absence signalée ne figure pas à l'attestation",
        "contestation_ouverte" => "Jours contestés",
        "prescription" => "Période prescrite (quatre ans)",
        "attestation_modifiee" => "Attestation remplacée : recalculer",
        "ecart_aplypro" => "Écart avec le montant d'ApLyPro",
        _ => "Point à vérifier",
    }
}

fn periode_fr(du: Option<NaiveDate>, au: Option<NaiveDate>) -> String {
    match du.zip(au) {
        Some((d, a)) => format!("Du {} au {}", date_en_phrase(d), date_en_phrase(a)),
        None => String::new(),
    }
}

// ───────────────────────── Page du gestionnaire ─────────────────────────

#[component]
pub fn PageAllocation() -> impl IntoView {
    let moteur = use_droits_moteur();
    let annee = RwSignal::new(String::new());
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        // Une année en cours de frappe (« 20 ») ne part pas au serveur.
        let choisie = annee
            .get()
            .trim()
            .parse::<i32>()
            .ok()
            .filter(|a| (2000..=2100).contains(a));
        async move {
            let t = session::client().allocation_tableau(choisie).await?;
            // Les décisions de l'année précédente servent aux rattrapages.
            let avant = session::client()
                .allocation_tableau(Some(t.annee_debut - 1))
                .await?
                .attributions;
            Ok::<_, ent_web_api::ApiError>((t, avant))
        }
    });
    let gerer = move || moteur.get().a("stages.allocation.gerer");
    view! {
        <Title text="Allocation de PFMP"/>
        <EnTetePage
            surtitre="Stages".to_string()
            titre="Allocation de PFMP".to_string()
            sous_titre="Suivi seul : ScolIA calcule et prépare, rien n'est transmis. L'état se reporte à la main dans ApLyPro, au plus tard deux mois après la période.".to_string()
        />
        <ChampTexte id="all-annee" libelle="Année de rentrée (vide : année en cours)" valeur=annee genre="number"/>
        <RetourEcriture ecriture=ecriture/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de l'allocation…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok((t, avant))) => view! { <Tableau t=t avant=avant ecriture=ecriture/> }.into_any(),
        }}
        {move || gerer().then(|| view! { <Baremes ecriture=ecriture version=version/> })}
    }
}

#[component]
fn Tableau(
    t: TableauAllocationDto,
    avant: Vec<AttributionDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let gerer = t.peut_gerer;
    let valider = t.peut_valider;
    let annee = t.annee_debut;
    let retard = t.lignes.iter().filter(|l| l.en_retard).count();
    let manquantes = t
        .lignes
        .iter()
        .filter(|l| l.attestation != "signee")
        .count();
    let exporter = move |_| {
        ecriture.lancer(async move {
            let octets = session::client().allocation_exporter(annee).await?;
            enregistrer_telechargement("allocation-pfmp.csv", "text/csv", &octets)
                .map_err(ent_web_api::ApiError::Invalide)?;
            Ok("État téléchargé. Reportez-le dans ApLyPro.".to_string())
        });
    };
    let decisions = t.attributions.clone();
    let toutes: Vec<AttributionDto> = t.attributions.iter().cloned().chain(avant).collect();
    view! {
        <p>{format!("Année {annee}-{} : {} période(s), {manquantes} sans attestation signée, {retard} en retard.", annee + 1, t.lignes.len())}</p>
        {(retard > 0).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="Des états dépassent l'échéance de deux mois."/>
        })}
        {gerer.then(|| view! {
            <Bouton variante=Variante::Secondaire on_click=Callback::new(exporter)>"Exporter les états contrôlés"</Bouton>
        })}
        {if t.lignes.is_empty() {
            view! { <EtatVide titre="Aucune période" message="Les PFMP terminées apparaîtront ici."/> }.into_any()
        } else {
            view! {
                <ul class="stg-liste">
                    {t.lignes.into_iter().map(|l| {
                        let siennes: Vec<AttributionDto> = toutes.iter().filter(|a| a.eleve_id == l.eleve_id).cloned().collect();
                        view! { <Periode l=l annee=annee decisions=siennes gerer=gerer ecriture=ecriture/> }
                    }).collect_view()}
                </ul>
            }.into_any()
        }}
        {(!decisions.is_empty()).then(|| view! {
            <section class="stg-groupe" aria-labelledby="all-h-decisions">
                <h2 id="all-h-decisions">"Décisions d'attribution de l'année"</h2>
                <ul class="stg-liste">
                    {decisions.into_iter().map(|a| view! {
                        <Decision a=a gerer=gerer valider=valider ecriture=ecriture/>
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[component]
fn Periode(
    l: LigneAllocationDto,
    annee: i32,
    decisions: Vec<AttributionDto>,
    gerer: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let stage = l.stage_id;
    let eleve_id = l.eleve_id;
    let (libelle, ton) = etat_allocation(&l.etat);
    let attestation = match l.attestation.as_str() {
        "signee" => "Attestation signée",
        "a_signer" => "Attestation en attente de signature",
        _ => "Attestation manquante",
    };
    let echeance = l
        .echeance
        .map(|e| format!("Échéance ApLyPro : {}", date_en_phrase(e)))
        .unwrap_or_default();
    let montant = l.montant_centimes.map(|m| {
        format!(
            "{} jours payés, {}{} au bénéfice de {}.",
            l.jours_payes.unwrap_or(0),
            euros(m),
            if l.rattrapage { " (rattrapage)" } else { "" },
            l.beneficiaire
                .clone()
                .unwrap_or_else(|| "à déterminer".into())
        )
    });
    let decision = RwSignal::new(
        l.attribution_id
            .or_else(|| decisions.first().map(|a| a.id))
            .map(|i| i.to_string())
            .unwrap_or_default(),
    );
    let choix: Vec<(String, String)> = decisions
        .iter()
        .map(|a| {
            (
                a.id.to_string(),
                format!(
                    "{}-{} : {}",
                    a.annee_debut,
                    a.annee_debut + 1,
                    a.niveau_libelle
                ),
            )
        })
        .collect();
    let sans_decision = choix.is_empty();
    let non_ouvrant = RwSignal::new("0".to_string());
    let niveau = RwSignal::new("bac_tle".to_string());
    let entree = RwSignal::new(annee.to_string());
    let cas = RwSignal::new(String::new());
    let saisi = RwSignal::new(String::new());
    let verse = RwSignal::new(String::new());

    let preparer = move |_| {
        let b = AttributionBody {
            eleve_id,
            annee_debut: annee,
            niveau: niveau.get_untracked(),
            annee_entree: entree.get_untracked().trim().parse().unwrap_or(0),
            cas_particulier: Some(cas.get_untracked()).filter(|c| !c.is_empty()),
        };
        ecriture.lancer(async move {
            session::client().allocation_preparer(&b).await?;
            Ok("Décision préparée. Le chef d'établissement la valide.".to_string())
        });
    };
    let calculer = move |_| {
        let id = Uuid::parse_str(&decision.get_untracked()).ok();
        let jours = non_ouvrant.get_untracked().trim().parse::<u32>().ok();
        ecriture.lancer(async move {
            let (attribution_id, jours_non_ouvrant) = id.zip(jours).ok_or_else(|| {
                ent_web_api::ApiError::Invalide(
                    "Choisissez la décision et le nombre de jours.".into(),
                )
            })?;
            session::client()
                .allocation_calculer(
                    stage,
                    &CalculAllocationBody {
                        attribution_id,
                        jours_non_ouvrant,
                    },
                )
                .await?;
            Ok("État calculé.".to_string())
        });
    };
    let controler = move |_| {
        ecriture.lancer(async move {
            session::client().allocation_controler(stage).await?;
            Ok("État contrôlé.".to_string())
        });
    };
    let reporter = move |_| {
        let texte = saisi.get_untracked();
        let montant = lire_euros(&texte);
        ecriture.lancer(async move {
            if !texte.trim().is_empty() && montant.is_none() {
                return Err(ent_web_api::ApiError::Invalide("Montant illisible.".into()));
            }
            session::client()
                .allocation_reporter(
                    stage,
                    &ReportAllocationBody {
                        montant_aplypro_centimes: montant,
                    },
                )
                .await?;
            Ok("Report enregistré.".to_string())
        });
    };
    let comparer = move |_| {
        let montant = lire_euros(&saisi.get_untracked());
        ecriture.lancer(async move {
            let montant_aplypro_centimes = montant
                .ok_or_else(|| ent_web_api::ApiError::Invalide("Montant illisible.".into()))?;
            session::client()
                .allocation_comparer(
                    stage,
                    &ComparaisonAllocationBody {
                        montant_aplypro_centimes,
                    },
                )
                .await?;
            Ok("Comparaison enregistrée.".to_string())
        });
    };
    let constater = move |_| {
        let le = NaiveDate::parse_from_str(verse.get_untracked().trim(), "%Y-%m-%d").ok();
        ecriture.lancer(async move {
            let verse_le =
                le.ok_or_else(|| ent_web_api::ApiError::Invalide("Date illisible.".into()))?;
            session::client()
                .allocation_versement(stage, &VersementAllocationBody { verse_le })
                .await?;
            Ok("Versement constaté.".to_string())
        });
    };
    let calculable = matches!(l.etat.as_str(), "a_calculer" | "calculee" | "controlee");
    view! {
        <li class="stg-carte">
            <strong>{l.eleve.clone()}</strong>{l.classe.clone().map(|c| format!(" · {c}"))}" "
            <Badge libelle=libelle.to_string() ton=ton/>
            {l.en_retard.then(|| view! { " "<Badge libelle="En retard".to_string() ton=TonEtat::Mal/> })}
            <p class="texte-attenue">{format!("{}. {attestation}. {echeance}", periode_fr(l.du, l.au))}</p>
            {montant.map(|m| view! { <p>{m}</p> })}
            {l.signaux.iter().map(|s| view! { <p class="texte-attenue">{libelle_signal(s)}</p> }).collect_view()}
            {gerer.then(|| view! {
                <details>
                    <summary>"Traiter"</summary>
                    {sans_decision.then(|| view! {
                        <Selection id=format!("all-niv-{stage}") libelle="Niveau" valeur=niveau options=options(&NIVEAUX)/>
                        <ChampTexte id=format!("all-ent-{stage}") libelle="Rentrée d'entrée dans ce niveau" valeur=entree genre="number"/>
                        <Selection id=format!("all-cas-{stage}") libelle="Situation particulière" valeur=cas options=options(&[
                            ("", "Aucune"),
                            ("ase", "Aide sociale à l'enfance"),
                            ("mna", "Mineur non accompagné"),
                            ("tutelle", "Tutelle ou curatelle"),
                            ("mandat", "Mandat ou tiers digne de confiance"),
                            ("autre", "Autre situation"),
                        ])/>
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(preparer)>"Préparer la décision annuelle"</Bouton>
                    })}
                    {(!sans_decision && calculable).then(|| view! {
                        <Selection id=format!("all-dec-{stage}") libelle="Décision (l'année d'origine pour un rattrapage)" valeur=decision options=choix/>
                        <ChampTexte id=format!("all-non-{stage}") libelle="Jours sans droit (poursuite d'études)" valeur=non_ouvrant genre="number"/>
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(calculer)>"Calculer"</Bouton>
                    })}
                    {(l.etat == "calculee").then(|| view! {
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(controler)>"Contrôler"</Bouton>
                    })}
                    {(l.etat != "a_calculer").then(|| view! {
                        <ChampTexte id=format!("all-apl-{stage}") libelle="Montant affiché par ApLyPro (€)" valeur=saisi inputmode="decimal"/>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(comparer)>"Comparer"</Bouton>
                    })}
                    {(l.etat == "controlee").then(|| view! {
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(reporter)>"Reporté dans ApLyPro"</Bouton>
                    })}
                    {(l.etat == "reportee_aplypro").then(|| view! {
                        <ChampTexte id=format!("all-ver-{stage}") libelle="Date du versement" valeur=verse genre="date"/>
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(constater)>"Constater le versement"</Bouton>
                    })}
                </details>
            })}
        </li>
    }
}

#[component]
fn Decision(a: AttributionDto, gerer: bool, valider: bool, ecriture: Ecriture) -> impl IntoView {
    let id = a.id;
    let ouvert = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let valide = a.etat == "validee";
    let valider_decision = move |_| {
        ecriture.lancer(async move {
            session::client().allocation_valider(id).await?;
            Ok("Décision validée.".to_string())
        });
    };
    let retirer = move |_| {
        ecriture.lancer(async move {
            session::client()
                .allocation_retirer(
                    id,
                    &MotifAllocationBody {
                        motif: motif.get_untracked(),
                    },
                )
                .await?;
            Ok("Décision retirée.".to_string())
        });
    };
    let plafond = a
        .plafond_centimes
        .map_or_else(|| "non renseigné".to_string(), euros);
    view! {
        <li class="stg-carte">
            <strong>{a.eleve.clone()}</strong>" "
            <Badge
                libelle=if valide { "Validée".to_string() } else { "À valider".to_string() }
                ton=if valide { TonEtat::Ok } else { TonEtat::Neutre }
            />
            <p class="texte-attenue">{format!(
                "{}, entrée {} : {} par jour, plafond {plafond}, déjà retenu {}.",
                a.niveau_libelle, a.annee_entree, euros(a.forfait_centimes), euros(a.retenu_centimes)
            )}</p>
            {(valider && !valide).then(|| view! {
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(valider_decision)>"Valider la décision"</Bouton>
            })}
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
                "Dossier de preuve"
            </Bouton>
            {move || ouvert.get().then(|| view! { <Preuve id=id gerer=gerer ecriture=ecriture/> })}
            {(valider || (gerer && !valide)).then(|| view! {
                <details>
                    <summary>"Retirer la décision"</summary>
                    <ChampTexte id=format!("all-motif-{id}") libelle="Pourquoi" valeur=motif/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(retirer)>"Retirer"</Bouton>
                </details>
            })}
        </li>
    }
}

#[component]
fn Preuve(id: Uuid, gerer: bool, ecriture: Ecriture) -> impl IntoView {
    let dossier =
        LocalResource::new(move || async move { session::client().allocation_dossier(id).await });
    view! {
        {move || match dossier.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du dossier…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossier.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <Contenu d=d gerer=gerer ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(d: DossierAllocationDto, gerer: bool, ecriture: Ecriture) -> impl IntoView {
    let id = d.attribution.id;
    let type_piece = RwSignal::new("identite".to_string());
    let recue = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let titulaire = RwSignal::new(
        d.titulaire_choisi
            .or_else(|| d.titulaires.first().map(|t| t.personne_id))
            .map(|i| i.to_string())
            .unwrap_or_default(),
    );
    let autorise_le = RwSignal::new(String::new());
    let personnes: Vec<(String, String)> = d
        .titulaires
        .iter()
        .map(|t| (t.personne_id.to_string(), t.nom.clone()))
        .collect();
    let ajouter = move |_| {
        let le = NaiveDate::parse_from_str(recue.get_untracked().trim(), "%Y-%m-%d").ok();
        ecriture.lancer(async move {
            let recue_le =
                le.ok_or_else(|| ent_web_api::ApiError::Invalide("Date illisible.".into()))?;
            session::client()
                .allocation_piece(
                    id,
                    &PieceAllocationBody {
                        type_piece: type_piece.get_untracked(),
                        recue_le,
                        reference: Some(reference.get_untracked()).filter(|r| !r.trim().is_empty()),
                    },
                )
                .await?;
            Ok("Pièce enregistrée.".to_string())
        });
    };
    let designer = move |_| {
        let p = Uuid::parse_str(&titulaire.get_untracked()).ok();
        ecriture.lancer(async move {
            let personne_id = p.ok_or_else(|| {
                ent_web_api::ApiError::Invalide("Choisissez un responsable.".into())
            })?;
            session::client()
                .allocation_titulaire(id, &TitulaireAllocationBody { personne_id })
                .await?;
            Ok("Responsable désigné.".to_string())
        });
    };
    let autorisation = move |_| {
        let p = Uuid::parse_str(&titulaire.get_untracked()).ok();
        let le = NaiveDate::parse_from_str(autorise_le.get_untracked().trim(), "%Y-%m-%d").ok();
        ecriture.lancer(async move {
            let (titulaire_personne_id, recue_le) = p.zip(le).ok_or_else(|| {
                ent_web_api::ApiError::Invalide("Choisissez le responsable et la date.".into())
            })?;
            session::client()
                .allocation_autorisation(
                    id,
                    &AutorisationAllocationBody {
                        recue_le,
                        titulaire_personne_id,
                    },
                )
                .await?;
            Ok("Autorisation enregistrée.".to_string())
        });
    };
    let manquantes = d
        .pieces_manquantes
        .iter()
        .map(|p| libelle_piece(p))
        .collect::<Vec<_>>()
        .join(", ");
    view! {
        <div class="stg-groupe">
            {d.attribution.autorisation_le.map(|le| view! {
                <p>{format!("Autorisation des responsables reçue le {}.", date_en_phrase(le))}</p>
            })}
            {(!manquantes.is_empty()).then(|| view! { <p>{format!("Pièces attendues : {manquantes}.")}</p> })}
            <ul>
                {d.pieces.into_iter().map(|p| {
                    let piece = p.id;
                    let retirer = move |_| {
                        ecriture.lancer(async move {
                            session::client().allocation_retirer_piece(id, piece).await?;
                            Ok("Pièce retirée.".to_string())
                        });
                    };
                    view! {
                        <li>
                            {format!(
                                "{} reçue le {} {}",
                                libelle_piece(&p.type_piece),
                                date_en_phrase(p.recue_le),
                                p.reference.clone().unwrap_or_default()
                            )}
                            {gerer.then(|| view! {
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(retirer)>"Retirer"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            <h3>"Périodes"</h3>
            <ul>
                {d.periodes.into_iter().map(|p| view! {
                    <li>{format!(
                        "{} : {}, {}",
                        periode_fr(p.du, p.au),
                        etat_allocation(&p.etat).0,
                        p.montant_centimes.map(euros).unwrap_or_default()
                    )}</li>
                }).collect_view()}
            </ul>
            <h3>"Historique"</h3>
            <ul>
                {d.faits.into_iter().map(|f| view! {
                    <li>{format!("{} : {} {}", date_en_phrase(f.le), f.nature.replace('_', " "), f.detail.unwrap_or_default())}</li>
                }).collect_view()}
            </ul>
            {gerer.then(|| view! {
                <Selection id=format!("all-type-{id}") libelle="Pièce reçue" valeur=type_piece options=options(&PIECES)/>
                <ChampTexte id=format!("all-recue-{id}") libelle="Reçue le" valeur=recue genre="date"/>
                <ChampTexte id=format!("all-ref-{id}") libelle="Où elle est rangée (jamais de numéro de compte)" valeur=reference/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(ajouter)>"Enregistrer la pièce"</Bouton>
                {(!personnes.is_empty()).then(|| view! {
                    <Selection id=format!("all-tit-{id}") libelle="Responsable" valeur=titulaire options=personnes/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(designer)>
                        "Désigner comme bénéficiaire"
                    </Bouton>
                    <ChampTexte id=format!("all-aut-{id}") libelle="Autorisation papier reçue le" valeur=autorise_le genre="date"/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(autorisation)>
                        "Enregistrer l'autorisation"
                    </Bouton>
                })}
            })}
        </div>
    }
}

#[component]
fn Baremes(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().allocation_baremes().await }
    });
    let niveau = RwSignal::new("bac_tle".to_string());
    let entree = RwSignal::new(String::new());
    let forfait = RwSignal::new(String::new());
    let plafond = RwSignal::new(String::new());
    let source = RwSignal::new(String::new());
    let ajouter = move |_| {
        let annee_entree = entree.get_untracked().trim().parse::<i32>().ok();
        let f = lire_euros(&forfait.get_untracked());
        let texte = plafond.get_untracked();
        let p = lire_euros(&texte);
        ecriture.lancer(async move {
            let (annee_entree, forfait_centimes) = annee_entree
                .zip(f)
                .filter(|_| texte.trim().is_empty() || p.is_some())
                .ok_or_else(|| {
                    ent_web_api::ApiError::Invalide("Année ou montant illisible.".into())
                })?;
            session::client()
                .allocation_ajouter_bareme(&NouveauBaremeBody {
                    niveau: niveau.get_untracked(),
                    annee_entree,
                    forfait_centimes,
                    plafond_centimes: p,
                    source: source.get_untracked(),
                })
                .await?;
            Ok("Nouvelle version du barème enregistrée.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Barème en vigueur"</summary>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du barème…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|b| view! {
                            <li>{format!(
                                "{}, entrée {}{} : {} par jour, plafond {}. {}",
                                b.libelle,
                                b.annee_entree,
                                if b.version > 0 { format!(" (version {} de l'établissement)", b.version) } else { String::new() },
                                euros(b.forfait_centimes),
                                b.plafond_centimes.map_or_else(|| "à vérifier".to_string(), euros),
                                b.source
                            )}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <Selection id="all-b-niv" libelle="Niveau" valeur=niveau options=options(&NIVEAUX)/>
            <ChampTexte id="all-b-ent" libelle="À partir de la rentrée d'entrée" valeur=entree genre="number"/>
            <ChampTexte id="all-b-for" libelle="Forfait par jour (€)" valeur=forfait inputmode="decimal"/>
            <ChampTexte id="all-b-pla" libelle="Plafond annuel (€, vide si inconnu)" valeur=plafond inputmode="decimal"/>
            <ChampTexte id="all-b-src" libelle="Texte officiel" valeur=source/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(ajouter)>"Ajouter cette version"</Bouton>
        </details>
    }
}

// ───────────────────────── Élève et responsables ─────────────────────────

/// Sous les conventions : où en est l'allocation, et l'autorisation annuelle d'un responsable.
#[component]
pub fn MesAllocations(ecriture: Ecriture) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().mes_allocations().await }
    });
    view! {
        {move || donnees.get().and_then(Result::ok).filter(|d| !d.periodes.is_empty() || !d.autorisations.is_empty()).map(|d| view! {
            <h2>"Allocation de PFMP"</h2>
            <ul class="stg-liste">
                {d.autorisations.into_iter().map(|a| {
                    let id = a.attribution_id;
                    let autoriser = move |_| {
                        ecriture.lancer(async move {
                            session::client().mon_allocation_autoriser(id).await?;
                            version.update(|v| *v += 1);
                            Ok("Autorisation enregistrée.".to_string())
                        });
                    };
                    view! {
                        <li class="stg-carte">
                            <strong>{a.eleve.clone()}</strong>{format!(" · {}-{}", a.annee_debut, a.annee_debut + 1)}
                            {a.autorisation_le.map(|le| view! {
                                <p>{format!("Versement sur le compte de votre enfant autorisé le {}.", date_en_phrase(le))}</p>
                            })}
                            {a.peut_autoriser.then(|| view! {
                                <p class="texte-attenue">"Sans autorisation, l'allocation est versée à un responsable."</p>
                                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(autoriser)>
                                    "J'autorise le versement sur le compte de mon enfant pour cette année"
                                </Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
                {d.periodes.into_iter().map(|p| {
                    let (libelle, ton) = etat_allocation(&p.etat);
                    view! {
                        <li class="stg-carte">
                            <strong>{p.eleve.clone()}</strong>{format!(" · {}", p.organisme)}" "
                            <Badge libelle=libelle.to_string() ton=ton/>
                            <p class="texte-attenue">{periode_fr(p.du, p.au)}</p>
                            {p.montant_centimes.map(|m| view! {
                                <p>{format!("{} jours, {}.", p.jours_payes.unwrap_or(0), euros(m))}</p>
                            })}
                            {p.verse_le.map(|le| view! { <p>{format!("Versement constaté le {}.", date_en_phrase(le))}</p> })}
                        </li>
                    }
                }).collect_view()}
            </ul>
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn montants() {
        assert_eq!(lire_euros("40"), Some(4000));
        assert_eq!(lire_euros("40,5"), Some(4050));
        assert_eq!(lire_euros("40.05"), Some(4005));
        assert_eq!(lire_euros("4,005"), None);
        assert_eq!(lire_euros(""), None);
        assert_eq!(euros(4005), "40,05 €");
    }
}
