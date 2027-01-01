//! Rapports aux instances et campagnes d'enquête. Les chiffres et les droits viennent du serveur ; un chiffre calculé ne se corrige pas ici.

use chrono::NaiveDate;
use ent_types::pilotage::{
    CreerRapportBody, EtapeCampagneBody, OuvrirCampagneBody, SaisirLigneBody, SectionBody,
    SectionRapportDto, SuiteRapportBody,
};
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

const TRAMES: [(&str, &str); 4] = [
    ("pedagogique", "Rapport annuel pédagogique"),
    ("tutelle", "Bilan à l'OGEC et à la tutelle"),
    ("absenteisme", "Bilan de l'absentéisme"),
    ("rentree", "Bilan de rentrée"),
];

const MODELES: [(&str, &str); 4] = [
    ("EQ-01", "Constat de rentrée"),
    ("EQ-02", "Absentéisme (DEPP)"),
    ("EQ-07", "Absentéisme au conseil"),
    ("EQ-12", "Enquête ponctuelle"),
];

fn options(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(v, t)| (v.to_string(), t.to_string()))
        .collect()
}

fn libelle_etat(e: &str) -> &'static str {
    match e {
        "en_preparation" => "en préparation",
        "a_valider" => "à valider",
        "validee" => "validée",
        "transmise" => "transmise",
        "close_sans_reponse" => "close sans réponse",
        "fige" => "figé",
        _ => "brouillon",
    }
}

#[component]
pub fn Rapports(periode: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    let rapports = LocalResource::new(|| async { session::client().pil_rapports().await });
    let choisi = RwSignal::new(None::<Uuid>);
    let detail = LocalResource::new(move || {
        let r = choisi.get();
        async move {
            match r {
                Some(id) => session::client().pil_rapport(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        rapports.refetch();
        detail.refetch();
    }));
    let trame = RwSignal::new("pedagogique".to_string());
    let instance = RwSignal::new(String::new());
    let seance = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let erratum = RwSignal::new(String::new());
    let creer = Callback::new(move |_| {
        let b = CreerRapportBody {
            trame: trame.get_untracked(),
            periode_id: periode,
        };
        ecriture.lancer(async move {
            session::client().pil_creer_rapport(&b).await?;
            Ok("Rapport créé.".to_string())
        });
    });
    view! {
        <section aria-labelledby="pil-rapports">
            <h2 id="pil-rapports" class="vs-section-titre">"Rapports aux instances"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || moteur.get().a_etablissement("pilotage.rapports.rediger").then(|| view! {
                <Selection id="pil-trame" libelle="Trame (chiffres de la période affichée)" valeur=trame options=options(&TRAMES)/>
                <Bouton en_cours=ecriture.en_cours on_click=creer>"Créer le rapport"</Bouton>
            })}
            {move || match rapports.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des rapports…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| rapports.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun rapport."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|r| {
                            let id = r.id;
                            view! { <li>
                                <span>{format!("{} ({})", r.titre, libelle_etat(&r.etat))}</span>
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisi.set(Some(id)))>"Ouvrir"</Bouton>
                            </li> }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || match detail.get() {
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
                Some(Ok(Some(d))) => {
                    let id = d.rapport.id;
                    let fige = d.rapport.etat == "fige";
                    let redige = !fige && moteur.get_untracked().a_etablissement("pilotage.rapports.rediger");
                    let valide = moteur.get_untracked().a_etablissement("pilotage.rapports.valider");
                    let imprimer = Callback::new(move |_| {
                        ecriture.lancer(async move {
                            let octets = session::client().pil_document_rapport(id).await?;
                            enregistrer_telechargement("rapport.html", "text/html", &octets)
                                .map_err(ent_web_api::ApiError::Invalide)?;
                            Ok("Document téléchargé : ouvrez-le puis imprimez-le ou enregistrez-le en PDF.".to_string())
                        });
                    });
                    let seance_texte = d.rapport.instance_libelle.clone().map(|i| format!(
                        "Présenté à : {i}{}{}",
                        d.rapport.seance_le.map(|s| format!(", le {}", s.format("%d/%m/%Y"))).unwrap_or_default(),
                        d.rapport.reference_deliberation.clone().map(|r| format!(" ({r})")).unwrap_or_default(),
                    ));
                    view! {
                        <h3>{d.rapport.titre.clone()}</h3>
                        <p>{if fige { "Figé : les chiffres ne changeront plus." } else { "Brouillon : les chiffres sont ceux du moment." }}</p>
                        {seance_texte.map(|t| view! { <p>{t}</p> })}
                        {d.sections.into_iter().map(|s| view! { <Section rapport=id section=s redige=redige ecriture=ecriture/> }).collect_view()}
                        {d.errata.into_iter().map(|(date, t)| view! { <p><strong>{format!("Erratum du {date} : ")}</strong>{t}</p> }).collect_view()}
                        {redige.then(|| view! {
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                let b = SectionBody { id: None, titre: "Nouvelle section".into(), texte: String::new(), indicateur_code: None, retirer: false };
                                ecriture.lancer(async move {
                                    session::client().pil_section(id, &b).await?;
                                    Ok("Section ajoutée.".to_string())
                                });
                            })>"Ajouter une section"</Bouton>
                        })}
                        <Bouton variante=Variante::Secondaire on_click=imprimer>"Télécharger pour impression"</Bouton>
                        {(!fige && valide).then(|| view! {
                            <Bouton on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().pil_figer_rapport(id).await?;
                                    Ok("Rapport figé.".to_string())
                                });
                            })>"Valider et figer (définitif)"</Bouton>
                        })}
                        {(fige && valide).then(|| view! {
                            <ChampTexte id="pil-instance" libelle="Instance (conseil d'établissement, CA…)" valeur=instance/>
                            <ChampTexte id="pil-seance" libelle="Date de la séance" genre="date" valeur=seance/>
                            <ChampTexte id="pil-reference" libelle="Référence de la délibération" valeur=reference/>
                            <ChampTexte id="pil-erratum" libelle="Erratum (facultatif)" valeur=erratum/>
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                let b = SuiteRapportBody {
                                    instance_libelle: Some(instance.get_untracked()),
                                    seance_le: seance.get_untracked().parse::<NaiveDate>().ok(),
                                    reference_deliberation: Some(reference.get_untracked()),
                                    erratum: Some(erratum.get_untracked()),
                                };
                                ecriture.lancer(async move {
                                    session::client().pil_suite_rapport(id, &b).await?;
                                    erratum.set(String::new());
                                    Ok("Enregistré.".to_string())
                                });
                            })>"Enregistrer la séance ou l'erratum"</Bouton>
                        })}
                    }.into_any()
                }
                _ => ().into_any(),
            }}
        </section>
    }
}

#[component]
fn Section(
    rapport: Uuid,
    section: SectionRapportDto,
    redige: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = section.id;
    let titre = RwSignal::new(section.titre.clone());
    let texte = RwSignal::new(section.texte.clone());
    let code = StoredValue::new(section.indicateur_code.clone());
    let envoyer = move |retirer: bool| {
        let b = SectionBody {
            id: Some(id),
            titre: titre.get_untracked(),
            texte: texte.get_untracked(),
            indicateur_code: code.get_value(),
            retirer,
        };
        ecriture.lancer(async move {
            session::client().pil_section(rapport, &b).await?;
            Ok(if retirer {
                "Section retirée."
            } else {
                "Section enregistrée."
            }
            .to_string())
        });
    };
    view! {
        <div>
            {if redige {
                view! {
                    <ChampTexte id=format!("pil-titre-{id}") libelle="Titre de la section" valeur=titre/>
                    <ZoneTexte id=format!("pil-texte-{id}") libelle="Texte" valeur=texte/>
                }.into_any()
            } else {
                view! { <h4>{section.titre.clone()}</h4><p>{section.texte.clone()}</p> }.into_any()
            }}
            {(!section.chiffres.is_empty()).then(|| view! {
                <table class="pil-tableau">
                    <caption class="ui-sr">{format!("Chiffres : {}", section.titre)}</caption>
                    <thead><tr><th scope="col">"Cellule"</th><th scope="col" class="pil-nombre">"Valeur"</th></tr></thead>
                    <tbody>{section.chiffres.into_iter().map(|(c, v)| view! { <tr><th scope="row">{c}</th><td class="pil-nombre">{v}</td></tr> }).collect_view()}</tbody>
                </table>
            })}
            {redige.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| envoyer(false))>"Enregistrer la section"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| envoyer(true))>"Retirer la section"</Bouton>
            })}
        </div>
    }
}

/// Contrôle d'écart avec la campagne précédente : signalé à partir de 10 %.
fn ecart_avec_precedent(valeur: Option<&str>, precedent: Option<&str>) -> Option<String> {
    let lire = |t: &str| {
        t.trim()
            .trim_end_matches('%')
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
    };
    let avant = precedent?;
    let (v, a) = (lire(valeur?)?, lire(avant)?);
    let fort = if a == 0.0 {
        v != 0.0
    } else {
        ((v - a) / a).abs() >= 0.10
    };
    Some(if fort {
        format!("À vérifier : la fois précédente, {avant}.")
    } else {
        format!("La fois précédente : {avant}.")
    })
}

#[component]
pub fn Enquetes(periode: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    let campagnes = LocalResource::new(|| async { session::client().pil_campagnes().await });
    let choisie = RwSignal::new(None::<(Uuid, String)>);
    let lignes = LocalResource::new(move || {
        let c = choisie.get();
        async move {
            match c {
                Some((id, _)) => session::client().pil_lignes_campagne(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        campagnes.refetch();
        lignes.refetch();
    }));
    let modele = RwSignal::new("EQ-01".to_string());
    let echeance = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let rubrique = RwSignal::new(String::new());
    let saisie = RwSignal::new(String::new());
    let explication = RwSignal::new(String::new());
    let droit = move |a: &str| moteur.get_untracked().a_etablissement(a);
    let ouvrir = move |precedent: Option<Uuid>, modele_code: String| {
        let Ok(e) = echeance.get_untracked().parse::<NaiveDate>() else {
            ecriture.lancer(async move {
                Err(ent_web_api::ApiError::Invalide(
                    "L'échéance est requise.".into(),
                ))
            });
            return;
        };
        let b = OuvrirCampagneBody {
            modele: modele_code,
            periode_id: periode,
            echeance: e,
            precedent_id: precedent,
            motif: Some(texte.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client().pil_ouvrir_campagne(&b).await?;
            Ok("Campagne ouverte et pré-remplie.".to_string())
        });
    };
    let etape = move |id: Uuid, nom: &'static str| {
        let b = EtapeCampagneBody {
            etape: nom.into(),
            date: date.get_untracked().parse().ok(),
            texte: Some(texte.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client().pil_etape_campagne(id, &b).await?;
            texte.set(String::new());
            Ok("Campagne mise à jour.".to_string())
        });
    };
    let saisir = move |ligne: Option<Uuid>| {
        let Some((id, _)) = choisie.get_untracked() else {
            ecriture.manque("Choisissez un document.");
            return;
        };
        let b = SaisirLigneBody {
            ligne_id: ligne,
            rubrique: Some(rubrique.get_untracked()),
            valeur: Some(saisie.get_untracked()),
            explication: Some(explication.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client().pil_saisir_ligne(id, &b).await?;
            rubrique.set(String::new());
            saisie.set(String::new());
            explication.set(String::new());
            Ok("Rubrique enregistrée.".to_string())
        });
    };
    view! {
        <section aria-labelledby="pil-enquetes">
            <h2 id="pil-enquetes" class="vs-section-titre">"Enquêtes et remontées"</h2>
            <p>"ScolIA prépare la réponse ; une personne la transmet par le canal officiel, puis note ici la date et le canal."</p>
            <RetourEcriture ecriture=ecriture/>
            <ChampTexte id="pil-echeance" libelle="Échéance (pour une nouvelle campagne)" genre="date" valeur=echeance/>
            <ChampTexte id="pil-enq-texte" libelle="Motif (renvoi, clôture, correction) ou canal de transmission" valeur=texte/>
            <ChampTexte id="pil-enq-date" libelle="Date de transmission" genre="date" valeur=date/>
            {move || moteur.get().a_etablissement("pilotage.enquetes.gerer").then(|| view! {
                <Selection id="pil-modele" libelle="Modèle (date de référence : la période affichée)" valeur=modele options=options(&MODELES)/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| ouvrir(None, modele.get_untracked()))>"Ouvrir la campagne"</Bouton>
            })}
            {move || match campagnes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des campagnes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| campagnes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune campagne."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|c| {
                            let id = c.id;
                            let etat = c.etat.clone();
                            let code = c.modele.clone();
                            let libelle = c.libelle.clone();
                            let suite = c.transmise_le.map(|d| format!(", transmise le {} par {}", d.format("%d/%m/%Y"), c.canal.clone().unwrap_or_default())).unwrap_or_default();
                            let reference = c.date_reference.map(|d| format!("Chiffres au {} ; depuis : {} arrivée(s), {} départ(s).", d.format("%d/%m/%Y"), c.entres_apres, c.sortis_apres));
                            view! { <li>
                                <span>{format!("{} v{}, échéance {}, {}{suite}", c.libelle, c.version, c.echeance.format("%d/%m/%Y"), libelle_etat(&c.etat))}</span>
                                {reference.map(|t| view! { <p class="champ-aide">{t}</p> })}
                                {(droit("pilotage.enquetes.preparer") || droit("pilotage.enquetes.valider")).then(|| view! {
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisie.set(Some((id, libelle.clone()))))>"Ouvrir les rubriques"</Bouton>
                                })}
                                {(etat == "en_preparation" && droit("pilotage.enquetes.preparer")).then(|| view! { <Bouton on_click=Callback::new(move |_| etape(id, "soumettre"))>"Soumettre à validation"</Bouton> })}
                                {(etat == "en_preparation" && droit("pilotage.enquetes.gerer")).then(|| view! { <Bouton variante=Variante::Discret on_click=Callback::new(move |_| etape(id, "clore"))>"Clore sans réponse"</Bouton> })}
                                {(etat == "a_valider" && droit("pilotage.enquetes.valider")).then(|| view! {
                                    <Bouton on_click=Callback::new(move |_| etape(id, "valider"))>"Valider"</Bouton>
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| etape(id, "renvoyer"))>"Renvoyer en préparation"</Bouton>
                                })}
                                {(etat == "validee" && droit("pilotage.enquetes.preparer")).then(|| view! { <Bouton on_click=Callback::new(move |_| etape(id, "transmettre"))>"Noter la transmission"</Bouton> })}
                                {(etat == "transmise" && droit("pilotage.enquetes.valider")).then(|| view! { <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvrir(Some(id), code.clone()))>"Corriger (nouvelle version)"</Bouton> })}
                            </li> }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || match lignes.get() {
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lignes.refetch())/> }.into_any(),
                Some(Ok(Some(l))) => {
                    let prepare = droit("pilotage.enquetes.preparer");
                    view! {
                        <h3>{move || choisie.get().map(|(_, n)| n).unwrap_or_default()}</h3>
                        {prepare.then(|| view! {
                            <ChampTexte id="pil-enq-valeur" libelle="Valeur à saisir" valeur=saisie/>
                            <ChampTexte id="pil-enq-explication" libelle="Explication" valeur=explication/>
                        })}
                        <ul class="voy-liste voy-liste--simple">
                            {l.into_iter().map(|x| {
                                let id = x.id;
                                let valeur = x.valeur.clone();
                                view! { <li>
                                    <p><strong>{x.rubrique}</strong>" : "{x.valeur.unwrap_or_else(|| "à remplir".into())}{if x.source == "calcul" { " (calculé)" } else { " (saisi)" }}</p>
                                    {x.explication.map(|t| view! { <p class="champ-aide">{t}</p> })}
                                    {ecart_avec_precedent(valeur.as_deref(), x.precedent.as_deref()).map(|t| view! { <p class="champ-aide">{t}</p> })}
                                    {prepare.then(|| view! { <Bouton variante=Variante::Discret on_click=Callback::new(move |_| saisir(Some(id)))>"Appliquer la saisie à cette rubrique"</Bouton> })}
                                </li> }
                            }).collect_view()}
                        </ul>
                        {prepare.then(|| view! {
                            <ChampTexte id="pil-enq-rubrique" libelle="Nouvelle rubrique" valeur=rubrique/>
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| saisir(None))>"Ajouter la rubrique"</Bouton>
                        })}
                    }.into_any()
                }
                _ => ().into_any(),
            }}
        </section>
    }
}
