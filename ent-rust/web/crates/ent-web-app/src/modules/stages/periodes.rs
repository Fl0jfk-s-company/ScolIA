//! Périodes de stage (STG-120 à STG-124) : liste par année et par état, planifier, modifier, publier, fermer.
//! Une période collective vise des classes ; une période individuelle vise des élèves et exige un motif. Le serveur
//! juge des dates dans l'année, de l'activation du dispositif, des transitions et du verrou de version.

use ent_types::stages::{DispositifStageDto, FiltrePeriodesStage, PeriodeStageDto};
use ent_web_api::{ApiError, ClasseApi};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, Dialogue, EtatVide, Selection, Squelette, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    corps_modifier_periode, corps_periode, libelle_etat_periode, libelle_type_periode, options,
    peut_fermer, peut_modifier_periode, peut_publier, phrase_publics, ton_etat_periode,
    SaisiePeriode, ETATS_PERIODE,
};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

fn ton(code: &str) -> TonEtat {
    match ton_etat_periode(code) {
        "ok" => TonEtat::Ok,
        "info" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

type Classes = LocalResource<Result<Vec<ClasseApi>, ApiError>>;

#[component]
pub fn SectionPeriodes() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let annee = RwSignal::new(String::new());
    let etat = RwSignal::new(String::new());
    let annees = LocalResource::new(|| async { session::client().stages_annees().await });
    let dispositifs = LocalResource::new(|| async { session::client().stages_dispositifs().await });
    // L'année courante est proposée dès que la liste est lue.
    Effect::new(move |_| {
        if let Some(Ok(l)) = annees.get() {
            if annee.get_untracked().is_empty() {
                if let Some(a) = l.iter().find(|a| a.courante).or(l.first()) {
                    annee.set(a.id.to_string());
                }
            }
        }
    });
    let periodes = LocalResource::new(move || {
        let _ = version.get();
        let f = FiltrePeriodesStage {
            annee_id: Uuid::parse_str(&annee.get()).ok(),
            etat: Some(etat.get()).filter(|e| !e.is_empty()),
        };
        async move { session::client().stages_periodes(&f).await }
    });
    let classes: Classes = LocalResource::new(move || {
        let a = Uuid::parse_str(&annee.get()).ok();
        async move {
            match a {
                Some(a) => session::client().classes_annee(a, aujourdhui()).await,
                None => Ok(Vec::new()),
            }
        }
    });
    let peut_gerer = move || moteur.get().a("stages.periodes.gerer");
    let ouvert = RwSignal::new(false);
    let mut options_etat = vec![(String::new(), "Toutes".to_string())];
    options_etat.extend(options(&ETATS_PERIODE));
    view! {
        <h2 class="stg-titre-section">"Périodes de stage"</h2>
        <RetourEcriture ecriture=ecriture/>
        <div class="stg-ligne">
            {move || match annees.get() {
                Some(Ok(l)) => {
                    let opts: Vec<(String, String)> = l.iter().map(|a| (a.id.to_string(), a.libelle.clone())).collect();
                    view! { <Selection id="stg-annee" libelle="Année scolaire".to_string() valeur=annee options=opts/> }.into_any()
                }
                _ => view! { <Squelette lignes=1 libelle="Chargement des années…"/> }.into_any(),
            }}
            <Selection id="stg-etat" libelle="État".to_string() valeur=etat options=options_etat/>
        </div>
        {move || peut_gerer().then(|| view! {
            <div class="stg-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert.set(true))>"Planifier une période"</Bouton>
            </div>
        })}
        {move || match (periodes.get(), dispositifs.get()) {
            (Some(Err(e)), _) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| periodes.refetch())/>
            }.into_any(),
            (Some(Ok(l)), d) if l.is_empty() => {
                let _ = d;
                view! { <EtatVide titre="Aucune période" message="Aucune période de stage ne correspond à ce filtre."/> }.into_any()
            }
            (Some(Ok(l)), d) => {
                let disp = d.and_then(Result::ok).unwrap_or_default();
                let noms: Vec<(Uuid, String)> = classes.get().and_then(Result::ok).unwrap_or_default()
                    .into_iter().map(|c| (c.id, c.libelle)).collect();
                view! {
                    <ul class="stg-liste">
                        {l.into_iter().map(|p| {
                            let libelle_disp = disp.iter().find(|x| x.code == p.dispositif_code)
                                .map_or_else(|| p.dispositif_code.clone(), |x| x.libelle.clone());
                            view! { <LignePeriode p=p dispositif=libelle_disp classes=noms.clone() ecriture=ecriture/> }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
            _ => view! { <Squelette lignes=4 libelle="Chargement des périodes…"/> }.into_any(),
        }}
        {move || peut_gerer().then(|| view! {
            <FormulairePlanifier ouvert=ouvert annee=annee dispositifs=dispositifs classes=classes ecriture=ecriture/>
        })}
    }
}

#[component]
fn LignePeriode(
    p: PeriodeStageDto,
    dispositif: String,
    classes: Vec<(Uuid, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = p.id;
    let v = p.version;
    let etat = p.etat.clone();
    let modif = RwSignal::new(false);
    let message = RwSignal::new(false);
    let objet = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let referent_ouvert = RwSignal::new(false);
    let referent = RwSignal::new(String::new());
    let referents = LocalResource::new(move || {
        let voir = referent_ouvert.get();
        async move {
            if voir {
                session::client().stages_referents().await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    let affecter = move |_| {
        let Ok(r) = referent.get_untracked().parse::<Uuid>() else {
            ecriture.manque("Choisissez le référent.");
            return;
        };
        referent_ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .stages_affecter_referent(id, r)
                .await
                .map(|(ok, reste)| {
                    format!(
                        "{ok} dossier(s) affecté(s){}.",
                        if reste > 0 {
                            format!(", {reste} au-delà du maximum par référent")
                        } else {
                            String::new()
                        }
                    )
                })
        });
    };
    let envoyer = move |_| {
        let (o, t) = (objet.get_untracked(), texte.get_untracked());
        message.set(false);
        ecriture.lancer(async move {
            session::client()
                .stages_message_tuteurs(id, &o, &t)
                .await
                .map(|(ok, ko)| {
                    format!(
                        "Message envoyé à {ok} tuteur(s){}.",
                        if ko > 0 {
                            format!(", {ko} sans adresse ou non parti")
                        } else {
                            String::new()
                        }
                    )
                })
        });
    };
    let libelle = RwSignal::new(p.libelle.clone());
    let du = RwSignal::new(p.du.format("%Y-%m-%d").to_string());
    let au = RwSignal::new(p.au.format("%Y-%m-%d").to_string());
    let motif = RwSignal::new(p.motif.clone().unwrap_or_default());
    let individuelle = p.type_periode == "individuelle";
    let publics = p.publics.clone();
    let publics_enregistres = publics.clone();
    let enregistrer = move |_| {
        let s = SaisiePeriode {
            annee_id: None,
            dispositif: String::new(),
            libelle: libelle.get(),
            du: du.get(),
            au: au.get(),
            individuelle,
            motif: motif.get(),
            classes: vec![],
            eleves: vec![],
        };
        match corps_modifier_periode(v, &s, &publics_enregistres) {
            Ok(corps) => {
                modif.set(false);
                ecriture.lancer(async move {
                    session::client()
                        .stages_modifier_periode(id, &corps)
                        .await
                        .map(|_| "Période modifiée.".to_string())
                });
            }
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
        }
    };
    let publier = move |_| {
        ecriture.lancer(async move {
            session::client()
                .stages_publier_periode(id, v)
                .await
                .map(|_| "Période publiée.".to_string())
        });
    };
    let fermer = move |_| {
        ecriture.lancer(async move {
            session::client()
                .stages_fermer_periode(id, v)
                .await
                .map(|_| "Période fermée.".to_string())
        });
    };
    let dupliquer = move |_| {
        ecriture.lancer(async move {
            session::client()
                .stages_dupliquer_periode(id)
                .await
                .map(|p| {
                    format!(
                        "Période reprise du {} au {}, à publier.",
                        date_longue(p.du),
                        date_longue(p.au)
                    )
                })
        });
    };
    let collective = p.type_periode == "collective";
    let gerer = move || moteur.get().a("stages.periodes.gerer");
    let (peut_pub, peut_fer, peut_mod) = (
        peut_publier(&etat),
        peut_fermer(&etat),
        peut_modifier_periode(&etat),
    );
    let titre_dialogue = format!("Modifier la période : {}", p.libelle);
    view! {
        <li class="stg-carte">
            <p>
                <strong>{p.libelle.clone()}</strong>" "
                <Badge libelle=libelle_etat_periode(&etat) ton=ton(&etat)/>" "
                <Badge libelle=libelle_type_periode(&p.type_periode) ton=TonEtat::Neutre/>
            </p>
            <p>{format!("{} · du {} au {}", dispositif, date_longue(p.du), date_longue(p.au))}</p>
            <p class="texte-attenue">{phrase_publics(&publics, &classes)}</p>
            {p.motif.clone().map(|m| view! { <p class="texte-attenue">{format!("Motif : {m}")}</p> })}
            {move || gerer().then(|| view! {
                <div class="stg-actions">
                    {peut_pub.then(|| view! {
                        <Bouton variante=Variante::Primaire on_click=Callback::new(publier)>"Publier"</Bouton>
                    })}
                    {collective.then(|| view! {
                        <Bouton variante=Variante::Discret on_click=Callback::new(dupliquer)>"Reprendre l'année suivante"</Bouton>
                    })}
                    {peut_mod.then(|| view! {
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| modif.set(true))>"Modifier"</Bouton>
                    })}
                    {peut_fer.then(|| view! {
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| referent_ouvert.set(true))>"Désigner un référent"</Bouton>
                    })}
                    {peut_fer.then(|| view! {
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| message.set(true))>"Écrire aux tuteurs"</Bouton>
                    })}
                    {peut_fer.then(|| view! {
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(fermer)>"Fermer"</Bouton>
                    })}
                </div>
            })}
            <Dialogue ouvert=referent_ouvert titre="Référent des dossiers sans référent".to_string() id=format!("stg-ref-{id}")>
                {move || match referents.get() {
                    Some(Ok(Some(l))) => {
                        let mut opts = vec![(String::new(), "Choisir…".to_string())];
                        opts.extend(l.iter().map(|r| (r.id.to_string(), format!("{} {}", r.prenom.clone().unwrap_or_default(), r.nom))));
                        view! { <Selection id=format!("stg-ref-s-{id}") libelle="Référent".to_string() valeur=referent options=opts/> }.into_any()
                    }
                    Some(Err(e)) => view! { <p>{e.to_string()}</p> }.into_any(),
                    _ => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                }}
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| referent_ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(affecter)>"Affecter"</Bouton>
                </div>
            </Dialogue>
            <Dialogue ouvert=message titre="Message aux tuteurs de la période".to_string() id=format!("stg-msg-{id}")>
                <p>"Le message part par courriel à tous les tuteurs des stages signés de cette période. Les stages mis à l'abri sont exclus."</p>
                <ChampTexte id=format!("stg-msg-o-{id}") libelle="Objet".to_string() valeur=objet requis=true/>
                <ZoneTexte id=format!("stg-msg-t-{id}") libelle="Message".to_string() valeur=texte/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| message.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(envoyer)>"Envoyer"</Bouton>
                </div>
            </Dialogue>
            <Dialogue ouvert=modif titre=titre_dialogue id=format!("stg-modif-{id}")>
                <p>"Les publics ne changent pas ici. Une période fermée ne se modifie plus."</p>
                <ChampTexte id=format!("stg-m-libelle-{id}") libelle="Nom".to_string() valeur=libelle requis=true/>
                <ChampTexte id=format!("stg-m-du-{id}") libelle="Du".to_string() valeur=du genre="date" requis=true/>
                <ChampTexte id=format!("stg-m-au-{id}") libelle="Au".to_string() valeur=au genre="date" requis=true/>
                <ChampTexte id=format!("stg-m-motif-{id}") libelle="Motif (300 caractères)".to_string() valeur=motif/>
                <super::ErreurSaisie ecriture=ecriture/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| modif.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
                </div>
            </Dialogue>
        </li>
    }
}

#[component]
fn FormulairePlanifier(
    ouvert: RwSignal<bool>,
    annee: RwSignal<String>,
    dispositifs: LocalResource<Result<Vec<DispositifStageDto>, ApiError>>,
    classes: Classes,
    ecriture: Ecriture,
) -> impl IntoView {
    let dispositif = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let individuelle = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let choisies = RwSignal::new(Vec::<Uuid>::new());
    let eleves = RwSignal::new(Vec::<(Uuid, String)>::new());
    // Changer d'année efface les classes cochées : elles n'existent plus dans la nouvelle liste.
    Effect::new(move |_| {
        let _ = annee.get();
        choisies.set(Vec::new());
    });
    let planifier = move |_| {
        let s = SaisiePeriode {
            annee_id: Uuid::parse_str(&annee.get()).ok(),
            dispositif: dispositif.get(),
            libelle: libelle.get(),
            du: du.get(),
            au: au.get(),
            individuelle: individuelle.get(),
            motif: motif.get(),
            classes: choisies.get(),
            eleves: eleves.get().into_iter().map(|(id, _)| id).collect(),
        };
        match corps_periode(&s) {
            Ok(corps) => {
                ouvert.set(false);
                ecriture.lancer(async move {
                    session::client()
                        .stages_creer_periode(&corps)
                        .await
                        .map(|p| format!("Période « {} » planifiée.", p.libelle))
                });
            }
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
        }
    };
    view! {
        <Dialogue ouvert=ouvert titre="Planifier une période de stage".to_string() id="stg-planifier".to_string()>
            <p>"L'année scolaire est celle choisie en haut de la page. Les dates doivent tenir dans l'année."</p>
            {move || match dispositifs.get() {
                Some(Ok(l)) => {
                    let mut opts = vec![(String::new(), "Choisir le dispositif…".to_string())];
                    opts.extend(l.iter().filter(|d| d.actif).map(|d| (d.code.clone(), d.libelle.clone())));
                    view! { <Selection id="stg-p-dispositif" libelle="Dispositif".to_string() valeur=dispositif options=opts requis=true/> }.into_any()
                }
                _ => view! { <Squelette lignes=1 libelle="Chargement des dispositifs…"/> }.into_any(),
            }}
            <ChampTexte id="stg-p-libelle" libelle="Nom de la période".to_string() valeur=libelle requis=true/>
            <ChampTexte id="stg-p-du" libelle="Du".to_string() valeur=du genre="date" requis=true/>
            <ChampTexte id="stg-p-au" libelle="Au".to_string() valeur=au genre="date" requis=true/>
            <Case id="stg-p-individuelle" libelle="Période individuelle (élèves choisis, motif obligatoire)" coche=individuelle/>
            {move || individuelle.get().then(|| view! {
                <ChampTexte id="stg-p-motif" libelle="Motif (300 caractères)".to_string() valeur=motif requis=true/>
                <ul>
                    {eleves.get().into_iter().map(|(_, nom)| view! { <li>{nom}</li> }).collect_view()}
                </ul>
                <RechercheEleve id="stg-p-eleve".to_string() libelle="Ajouter un élève".to_string()
                    action="Ajouter l'élève".to_string()
                    on_choisir=Callback::new(move |(id, nom): (Uuid, String)| {
                        eleves.update(|l| if !l.iter().any(|(i, _)| *i == id) { l.push((id, nom)) });
                    })/>
            })}
            {move || (!individuelle.get()).then(|| view! {
                <fieldset class="stg-classes">
                    <legend>"Classes concernées"</legend>
                    {move || match classes.get() {
                        None => view! { <Squelette lignes=2 libelle="Chargement des classes…"/> }.into_any(),
                        Some(Err(_)) => view! { <p class="texte-attenue">"Les classes ne sont pas lisibles : choisissez une année."</p> }.into_any(),
                        Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune classe pour cette année."</p> }.into_any(),
                        Some(Ok(l)) => view! {
                            {l.into_iter().map(|c| {
                                let cid = c.id;
                                let coche = RwSignal::new(false);
                                Effect::new(move |_| {
                                    let on = coche.get();
                                    choisies.update(|v| {
                                        v.retain(|x| *x != cid);
                                        if on { v.push(cid); }
                                    });
                                });
                                view! { <Case id=format!("stg-classe-{cid}") libelle=c.libelle.clone() coche=coche/> }
                            }).collect_view()}
                        }.into_any(),
                    }}
                </fieldset>
            })}
            <super::ErreurSaisie ecriture=ecriture/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(planifier)>"Planifier"</Bouton>
            </div>
        </Dialogue>
    }
}
