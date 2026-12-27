//! Conventions de mise à disposition de locaux à des tiers et entretien préventif (socle 44, lot RM9). L'écran n'ajoute
//! aucune règle : signature, réservations et droits viennent du serveur.

mod preventif;

use chrono::{NaiveDate, NaiveTime};
use ent_web_ui::{Bouton, ChampTexte, EnTetePage, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use ent_types::materiel_conventions::*;

const JOURS: [(&str, &str); 7] = [
    ("1", "Lundi"),
    ("2", "Mardi"),
    ("3", "Mercredi"),
    ("4", "Jeudi"),
    ("5", "Vendredi"),
    ("6", "Samedi"),
    ("7", "Dimanche"),
];

pub(super) fn date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

fn heure(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s.trim(), "%H:%M").ok()
}

fn vide(s: String) -> Option<String> {
    Some(s).filter(|x| !x.trim().is_empty())
}

fn compte_rendu(r: &ConventionRapportDto) -> String {
    let mut m = format!("{} réservation(s) enregistrée(s).", r.reservees);
    for c in &r.conflits {
        let jour = c
            .jour
            .map(|d| format!(" le {}", d.format("%d/%m/%Y")))
            .unwrap_or_default();
        m.push_str(&format!(
            " Non réservée : {}{jour} ({}).",
            c.salle_libelle, c.motif
        ));
    }
    m
}

#[component]
pub fn PageConventions() -> impl IntoView {
    let tableau = LocalResource::new(|| async { session::client().conventions_tableau().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| tableau.refetch()));
    view! {
        <Title text="Locaux prêtés et entretien"/>
        <EnTetePage
            surtitre="Matériel".to_string()
            titre="Locaux prêtés et entretien".to_string()
            sous_titre="Conventions avec des tiers et entretien préventif.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match tableau.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des conventions…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
            Some(Ok(t)) => view! { <Contenu t=t ecriture=ecriture/> }.into_any(),
        }}
        <preventif::Preventif/>
    }
}

#[component]
fn Contenu(t: ConventionsTableauDto, ecriture: Ecriture) -> impl IntoView {
    let s = |v: &str| RwSignal::new(v.to_string());
    let (nom, contact, objet, du, au) = (s(""), s(""), s(""), s(""), s(""));
    let (coll, avis, ass, ass_fin, cond, doc) = (s(""), s(""), s(""), s(""), s(""), s(""));
    let (secteur, assur, fin, anticip) = (
        s(&t.reglage.secteur),
        s(if t.reglage.assurance_obligatoire {
            "oui"
        } else {
            "non"
        }),
        s(&t.reglage.fin_rappel_jours.to_string()),
        s(&t.reglage.preventif_anticipation_jours.to_string()),
    );
    let erreur = RwSignal::new(None::<String>);
    let salles: Vec<(String, String)> = std::iter::once((String::new(), "Choisir".to_string()))
        .chain(
            t.salles
                .iter()
                .map(|x| (x.id.to_string(), x.libelle.clone())),
        )
        .collect();
    let secteurs = vec![
        ("public".to_string(), "Public".to_string()),
        ("prive".to_string(), "Privé".to_string()),
    ];
    let oui_non = vec![
        ("oui".to_string(), "Oui".to_string()),
        ("non".to_string(), "Non".to_string()),
    ];
    view! {
        <section aria-labelledby="conv-liste">
            <h2 id="conv-liste" class="vs-section-titre">"Conventions de mise à disposition"</h2>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            {t.conventions.is_empty().then(|| view! { <p class="texte-attenue">"Aucune convention."</p> })}
            <ul class="voy-liste voy-liste--simple">
                {t.conventions.into_iter().map(|c| view! { <Convention c=c salles=salles.clone() ecriture=ecriture/> }).collect_view()}
            </ul>
            <details class="fiche-urgence__actions">
                <summary>"Nouvelle convention"</summary>
                <ChampTexte id="conv-nom" libelle="Organisme accueilli" valeur=nom/>
                <ChampTexte id="conv-contact" libelle="Contact" valeur=contact/>
                <ChampTexte id="conv-objet" libelle="Activité" valeur=objet/>
                <ChampTexte id="conv-du" libelle="Du" valeur=du genre="date"/>
                <ChampTexte id="conv-au" libelle="Au (un an au plus)" valeur=au genre="date"/>
                <ChampTexte id="conv-coll" libelle="Collectivité signataire" valeur=coll/>
                <ChampTexte id="conv-avis" libelle="Avis du conseil d'administration (référence)" valeur=avis/>
                <ChampTexte id="conv-ass" libelle="Attestation d'assurance (référence)" valeur=ass/>
                <ChampTexte id="conv-ass-fin" libelle="Assurance valable jusqu'au" valeur=ass_fin genre="date"/>
                <ZoneTexte id="conv-cond" libelle="Sécurité, responsabilités, conditions financières" valeur=cond/>
                <ChampTexte id="conv-doc" libelle="Référence du document signé" valeur=doc/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let (Some(d), Some(f)) = (date(&du.get_untracked()), date(&au.get_untracked())) else {
                        erreur.set(Some("Indiquez la période.".into()));
                        return;
                    };
                    erreur.set(None);
                    let x = ConventionSaisieDto {
                        tiers_nom: nom.get_untracked(),
                        tiers_contact: vide(contact.get_untracked()),
                        objet: objet.get_untracked(),
                        du: d,
                        au: f,
                        collectivite: vide(coll.get_untracked()),
                        avis_ca_reference: vide(avis.get_untracked()),
                        assurance_reference: vide(ass.get_untracked()),
                        assurance_fin: date(&ass_fin.get_untracked()),
                        conditions: vide(cond.get_untracked()),
                        document_ref: vide(doc.get_untracked()),
                    };
                    ecriture.lancer(async move {
                        session::client().convention_creer(&x).await?;
                        Ok("Convention enregistrée en brouillon : ajoutez ses créneaux.".to_string())
                    })
                })>"Créer"</Bouton>
            </details>
            <details class="fiche-urgence__actions">
                <summary>"Réglages"</summary>
                <Selection id="conv-g-secteur" libelle="Établissement" valeur=secteur options=secteurs/>
                <Selection id="conv-g-assur" libelle="Assurance exigée pour signer" valeur=assur options=oui_non/>
                <ChampTexte id="conv-g-fin" libelle="Rappeler la fin d'une convention avant (jours)" valeur=fin genre="number"/>
                <ChampTexte id="conv-g-ant" libelle="Créer les demandes d'entretien avant l'échéance (jours)" valeur=anticip genre="number"/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let (Ok(fin_rappel_jours), Ok(preventif_anticipation_jours)) =
                        (fin.get_untracked().trim().parse::<i32>(), anticip.get_untracked().trim().parse::<i32>())
                    else {
                        erreur.set(Some("Saisissez des nombres.".into()));
                        return;
                    };
                    erreur.set(None);
                    let x = ConventionsReglageDto {
                        secteur: secteur.get_untracked(),
                        assurance_obligatoire: assur.get_untracked() == "oui",
                        fin_rappel_jours,
                        preventif_anticipation_jours,
                    };
                    ecriture.lancer(async move {
                        session::client().conventions_regler(&x).await?;
                        Ok("Réglages enregistrés.".to_string())
                    })
                })>"Enregistrer"</Bouton>
            </details>
        </section>
    }
}

#[component]
fn Convention(
    c: ConventionDto,
    salles: Vec<(String, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = c.id;
    let version = c.version;
    let etat = match c.etat.as_str() {
        "brouillon" => "brouillon",
        "signee" => "signée",
        "resiliee" => "résiliée",
        _ => "expirée",
    };
    let titre = format!(
        "{} · {} · du {} au {} · {} · {} réservation(s) à venir",
        c.saisie.tiers_nom,
        c.saisie.objet,
        c.saisie.du.format("%d/%m/%Y"),
        c.saisie.au.format("%d/%m/%Y"),
        etat,
        c.reservations_a_venir
    );
    let creneaux: Vec<String> = c
        .creneaux
        .iter()
        .map(|k| {
            let jour = JOURS
                .iter()
                .find(|j| j.0 == k.jour_semaine.to_string())
                .map_or("", |j| j.1);
            format!(
                "{jour} {}-{}, {}",
                k.heure_debut.format("%H:%M"),
                k.heure_fin.format("%H:%M"),
                k.salle_libelle
            )
        })
        .collect();
    let brouillon = c.etat == "brouillon";
    let signee = c.etat == "signee";
    let resiliable = brouillon || signee;
    let manques = (!c.manques.is_empty())
        .then(|| format!("Pour signer, il manque : {}.", c.manques.join(", ")));
    let s = |v: &str| RwSignal::new(v.to_string());
    let (salle, jour, debut, fin, motif) = (s(""), s("1"), s("18:00"), s("20:00"), s(""));
    let (p_salle, p_date, p_debut, p_fin) = (s(""), s(""), s("18:00"), s("20:00"));
    let erreur = RwSignal::new(None::<String>);
    let jours: Vec<(String, String)> = JOURS
        .iter()
        .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
        .collect();
    let salles_ponctuelle = salles.clone();
    view! {
        <li class="voy-ligne">
            <span>{titre}</span>
            <ul>{creneaux.into_iter().map(|x| view! { <li>{x}</li> }).collect_view()}</ul>
            {manques.map(|m| view! { <p class="texte-attenue">{m}</p> })}
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            {brouillon.then(|| view! {
                <details class="fiche-urgence__actions">
                    <summary>"Ajouter un créneau"</summary>
                    <Selection id=format!("conv-salle-{id}") libelle="Salle" valeur=salle options=salles/>
                    <Selection id=format!("conv-jour-{id}") libelle="Jour" valeur=jour options=jours/>
                    <ChampTexte id=format!("conv-debut-{id}") libelle="De" valeur=debut genre="time"/>
                    <ChampTexte id=format!("conv-fin-{id}") libelle="À" valeur=fin genre="time"/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let (Ok(salle_id), Ok(jour_semaine), Some(heure_debut), Some(heure_fin)) = (
                            Uuid::parse_str(&salle.get_untracked()),
                            jour.get_untracked().parse::<i16>(),
                            heure(&debut.get_untracked()),
                            heure(&fin.get_untracked()),
                        ) else {
                            erreur.set(Some("Choisissez la salle, le jour et les heures.".into()));
                            return;
                        };
                        erreur.set(None);
                        let x = ConventionCreneauSaisieDto { salle_id, jour_semaine, heure_debut, heure_fin };
                        ecriture.lancer(async move {
                            session::client().convention_creneau_ajouter(id, &x).await?;
                            Ok("Créneau ajouté.".to_string())
                        })
                    })>"Ajouter"</Bouton>
                </details>
                <div class="fiche-urgence__actions">
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            let r = session::client().convention_signer(id, &ConventionVersionDto { version, motif: None }).await?;
                            Ok(compte_rendu(&r))
                        })
                    })>"Marquer signée et réserver"</Bouton>
                </div>
            })}
            {signee.then(|| view! {
                <div class="fiche-urgence__actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            let r = session::client().convention_reserver(id).await?;
                            Ok(compte_rendu(&r))
                        })
                    })>"Réserver ce qui manque"</Bouton>
                </div>
                <details class="fiche-urgence__actions">
                    <summary>"Réservation ponctuelle pour cet organisme"</summary>
                    <Selection id=format!("conv-p-salle-{id}") libelle="Salle" valeur=p_salle options=salles_ponctuelle/>
                    <ChampTexte id=format!("conv-p-date-{id}") libelle="Date" valeur=p_date genre="date"/>
                    <ChampTexte id=format!("conv-p-debut-{id}") libelle="De" valeur=p_debut genre="time"/>
                    <ChampTexte id=format!("conv-p-fin-{id}") libelle="À" valeur=p_fin genre="time"/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let (Ok(salle_id), Some(jour), Some(heure_debut), Some(heure_fin)) = (
                            Uuid::parse_str(&p_salle.get_untracked()),
                            date(&p_date.get_untracked()),
                            heure(&p_debut.get_untracked()),
                            heure(&p_fin.get_untracked()),
                        ) else {
                            erreur.set(Some("Choisissez la salle, la date et les heures.".into()));
                            return;
                        };
                        erreur.set(None);
                        let x = ConventionPonctuelleDto { salle_id, jour, heure_debut, heure_fin };
                        ecriture.lancer(async move {
                            session::client().convention_ponctuelle(id, &x).await?;
                            Ok("Salle réservée.".to_string())
                        })
                    })>"Réserver"</Bouton>
                </details>
            })}
            {resiliable.then(|| view! {
                <details class="fiche-urgence__actions">
                    <summary>"Résilier"</summary>
                    <ChampTexte id=format!("conv-motif-{id}") libelle="Motif" valeur=motif/>
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let x = ConventionVersionDto { version, motif: Some(motif.get_untracked()) };
                        ecriture.lancer(async move {
                            session::client().convention_resilier(id, &x).await?;
                            Ok("Convention résiliée, réservations à venir annulées.".to_string())
                        })
                    })>"Résilier"</Bouton>
                </details>
            })}
        </li>
    }
}
