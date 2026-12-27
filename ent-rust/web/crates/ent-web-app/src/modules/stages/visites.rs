//! Visites de suivi (socle 39, lot ST4) : la section de la fiche d'un stagiaire et la liste « Visites à faire »
//! (`/web/stages/visites`). Le serveur décide des droits ; l'écran affiche son refus tel quel.

use chrono::NaiveDate;
use ent_types::stages_visites::*;
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Selection, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_en_phrase;

fn libelle_type(t: &str) -> &'static str {
    match t {
        "debut" => "Prise de contact au début",
        "suivi" => "Suivi",
        "rencontre" => "Rencontre avec l'élève et le tuteur",
        "evaluation" => "Bilan d'évaluation",
        "supplementaire" => "Visite supplémentaire",
        _ => "Visite",
    }
}

fn libelle_modalite(m: &str) -> &'static str {
    match m {
        "telephone" => "par téléphone",
        "visio" => "en visio",
        _ => "sur place",
    }
}

fn choix(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

fn oui_non(v: &str) -> Option<bool> {
    match v {
        "oui" => Some(true),
        "non" => Some(false),
        _ => None,
    }
}

// ───────────────────────── Visites à faire ─────────────────────────

#[component]
pub fn PageVisites() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().stages_visites_a_faire().await });
    view! {
        <Title text="Visites de stage"/>
        <EnTetePage
            surtitre="Stages".to_string()
            titre="Visites à faire".to_string()
            sous_titre="Les retards d'abord, puis les visites prévues, regroupées par date et code postal.".to_string()
        />
        <div class="stg-actions">
            <LienBouton href="/web/stages/suivis" variante=Variante::Secondaire>"Retour au suivi"</LienBouton>
        </div>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des visites…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune visite à faire" message="Les visites prévues et les contacts exigés apparaîtront ici."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="stg-liste">
                    {l.into_iter().map(|v| {
                        let lien = format!("/web/stages/suivis/{}", v.stage_id);
                        let quand = match v.prevue_le {
                            Some(d) => format!("{} {} le {}", libelle_type(&v.type_visite), libelle_modalite(&v.modalite), date_en_phrase(d)),
                            None => format!("{} : à prévoir", libelle_type(&v.type_visite)),
                        };
                        let lieu = [v.code_postal.clone(), v.commune.clone()].into_iter().flatten().collect::<Vec<_>>().join(" ");
                        view! {
                            <li class="stg-carte">
                                <strong>{v.eleve.clone()}</strong>{format!(" · {} {lieu}", v.organisme)}" "
                                {v.en_retard.then(|| view! { <Badge libelle="En retard".to_string() ton=TonEtat::Mal/> })}
                                <p class="texte-attenue">{quand}</p>
                                <LienBouton href=lien variante=Variante::Secondaire>"Ouvrir le suivi"</LienBouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

// ───────────────────────── Section de la fiche d'un stagiaire ─────────────────────────

#[component]
pub fn SectionVisites(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let donnees =
        LocalResource::new(move || async move { session::client().stages_visites(id).await });
    view! {
        <section class="stg-groupe" aria-labelledby="stg-h-visites">
            <h2 id="stg-h-visites">"Visites et contacts"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des visites…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(v)) => view! { <Contenu id=id v=v ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

fn ligne_visite(v: &VisiteStageDto) -> impl IntoView + use<> {
    let quand = match v.faite_le {
        Some(d) => format!("faite le {}", date_en_phrase(d)),
        None => format!("prévue le {}", date_en_phrase(v.prevue_le)),
    };
    let (etat, ton) = match (v.statut.as_str(), v.en_retard) {
        ("faite", _) => ("Faite", TonEtat::Neutre),
        ("annulee", _) => ("Annulée", TonEtat::Neutre),
        (_, true) => ("En retard", TonEtat::Mal),
        _ => ("Prévue", TonEtat::Neutre),
    };
    let notes = [
        v.motif_supplement
            .clone()
            .map(|m| format!("Difficulté : {m}")),
        v.motif_distance
            .clone()
            .map(|m| format!("À distance : {m}")),
        v.motif_annulation.clone().map(|m| format!("Annulée : {m}")),
        v.presence_constatee
            .map(|b| format!("Élève présent : {}", if b { "oui" } else { "non" })),
        v.securite_ok
            .map(|b| format!("Sécurité correcte : {}", if b { "oui" } else { "non" })),
        v.compte_rendu.clone(),
    ];
    view! {
        <Badge libelle=etat.to_string() ton=ton/>" "
        <span>{format!("{} {}, {quand}", libelle_type(&v.type_visite), libelle_modalite(&v.modalite))}</span>
        {notes.into_iter().flatten().map(|n| view! { <p>{n}</p> }).collect_view()}
    }
}

#[component]
fn Contenu(id: Uuid, v: VisitesStageDto, ecriture: Ecriture) -> impl IntoView {
    let peut = v.peut_agir;
    let manquantes: Vec<&str> = v.manquantes.iter().map(|t| libelle_type(t)).collect();
    view! {
        {(!manquantes.is_empty()).then(|| view! { <p>{format!("À prévoir : {}.", manquantes.join(", "))}</p> })}
        <ul class="stg-liste">
            {v.visites.iter().map(|x| {
                let ouverte = peut && x.statut == "prevue";
                let visite = x.id;
                view! {
                    <li class="stg-carte">
                        {ligne_visite(x)}
                        {ouverte.then(|| view! { <Geste id=id visite=visite ecriture=ecriture/> })}
                    </li>
                }
            }).collect_view()}
        </ul>
        {peut.then(|| view! { <Planifier id=id ecriture=ecriture/> })}
        {peut.then(|| view! { <Accueil id=id a=v.accueil.clone() ecriture=ecriture/> })}
        {(!v.historique.is_empty()).then(|| view! {
            <h3>"Autres stages de l'élève"</h3>
            <ul class="stg-liste">
                {v.historique.iter().map(|h| view! {
                    <li class="stg-carte">
                        <strong>{h.organisme.clone()}</strong>
                        {h.du.map(|d| format!(" · à partir du {}", date_en_phrase(d)))}
                        {h.visites.is_empty().then(|| view! { <p class="texte-attenue">"Aucune visite."</p> })}
                        {h.visites.iter().map(|x| view! { <div>{ligne_visite(x)}</div> }).collect_view()}
                    </li>
                }).collect_view()}
            </ul>
        })}
    }
}

/// Compte rendu, échange à distance ou annulation d'une visite prévue.
#[component]
fn Geste(id: Uuid, visite: Uuid, ecriture: Ecriture) -> impl IntoView {
    let quoi = RwSignal::new("compte_rendu".to_string());
    let texte = RwSignal::new(String::new());
    let modalite = RwSignal::new("telephone".to_string());
    let presence = RwSignal::new(String::new());
    let securite = RwSignal::new(String::new());
    let envoyer = move |_| {
        ecriture.lancer(async move {
            let t = texte.get_untracked();
            let client = session::client();
            match quoi.get_untracked().as_str() {
                "distance" => {
                    let b = RemplacerVisiteStageBody {
                        modalite: modalite.get_untracked(),
                        motif: t,
                    };
                    client.stages_remplacer_visite(id, visite, &b).await?;
                    Ok("Visite remplacée par un échange à distance.".to_string())
                }
                "annulation" => {
                    client
                        .stages_annuler_visite(id, visite, &AnnulerVisiteStageBody { motif: t })
                        .await?;
                    Ok("Visite annulée.".to_string())
                }
                _ => {
                    let b = CompteRenduVisiteBody {
                        faite_le: None,
                        compte_rendu: t,
                        presence_constatee: oui_non(&presence.get_untracked()),
                        securite_ok: oui_non(&securite.get_untracked()),
                    };
                    client.stages_compte_rendu_visite(id, visite, &b).await?;
                    Ok("Compte rendu enregistré.".to_string())
                }
            }
        });
    };
    view! {
        <Selection id=format!("stg-v-quoi-{visite}") libelle="Action" valeur=quoi options=choix(&[
            ("compte_rendu", "Saisir le compte rendu"),
            ("distance", "Remplacer par un échange à distance"),
            ("annulation", "Annuler"),
        ])/>
        {move || match quoi.get().as_str() {
            "distance" => view! {
                <Selection id=format!("stg-v-mod-{visite}") libelle="Moyen" valeur=modalite
                    options=choix(&[("telephone", "Téléphone"), ("visio", "Visio")])/>
            }.into_any(),
            "compte_rendu" => view! {
                <Selection id=format!("stg-v-pre-{visite}") libelle="Élève présent" valeur=presence
                    options=choix(&[("", "Non constaté"), ("oui", "Oui"), ("non", "Non")])/>
                <Selection id=format!("stg-v-sec-{visite}") libelle="Sécurité correcte" valeur=securite
                    options=choix(&[("", "Non constatée"), ("oui", "Oui"), ("non", "Non")])/>
            }.into_any(),
            _ => ().into_any(),
        }}
        <ZoneTexte id=format!("stg-v-texte-{visite}") libelle="Compte rendu ou motif" valeur=texte/>
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Enregistrer"</Bouton>
    }
}

#[component]
fn Planifier(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let quoi = RwSignal::new("debut".to_string());
    let modalite = RwSignal::new("sur_place".to_string());
    let jour = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let planifier = move |_| {
        let Ok(prevue_le) = NaiveDate::parse_from_str(&jour.get_untracked(), "%Y-%m-%d") else {
            ecriture
                .erreur
                .set(Some("Choisissez le jour de la visite.".to_string()));
            return;
        };
        let b = PlanifierVisiteStageBody {
            type_visite: quoi.get_untracked(),
            modalite: modalite.get_untracked(),
            prevue_le,
            motif: Some(motif.get_untracked()).filter(|m| !m.trim().is_empty()),
        };
        ecriture.lancer(async move {
            session::client().stages_planifier_visite(id, &b).await?;
            Ok("Visite prévue.".to_string())
        });
    };
    let types = [
        "debut",
        "suivi",
        "rencontre",
        "evaluation",
        "supplementaire",
    ]
    .iter()
    .map(|t| (t.to_string(), libelle_type(t).to_string()))
    .collect::<Vec<_>>();
    view! {
        <h3>"Prévoir une visite ou un contact"</h3>
        <Selection id="stg-vp-type" libelle="Nature" valeur=quoi options=types/>
        <Selection id="stg-vp-mod" libelle="Moyen" valeur=modalite
            options=choix(&[("sur_place", "Sur place"), ("telephone", "Téléphone"), ("visio", "Visio")])/>
        <ChampTexte id="stg-vp-jour" libelle="Jour" valeur=jour genre="date"/>
        <ChampTexte id="stg-vp-motif" libelle="Motif (difficulté, ou raison de l'échange à distance)" valeur=motif/>
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(planifier)>"Prévoir"</Bouton>
    }
}

#[component]
fn Accueil(id: Uuid, a: Option<AccueilStageDto>, ecriture: Ecriture) -> impl IntoView {
    let depart = |n: Option<i16>| RwSignal::new(n.map(|n| n.to_string()).unwrap_or_default());
    let encadrement = depart(a.as_ref().map(|a| a.encadrement));
    let securite = depart(a.as_ref().map(|a| a.securite));
    let activites = depart(a.as_ref().map(|a| a.activites));
    let commentaire = RwSignal::new(a.and_then(|a| a.commentaire).unwrap_or_default());
    let notes = || {
        choix(&[
            ("", "À choisir"),
            ("1", "Insuffisant"),
            ("2", "Moyen"),
            ("3", "Bien"),
            ("4", "Très bien"),
        ])
    };
    let enregistrer = move |_| {
        let n = |s: RwSignal<String>| s.get_untracked().parse::<i16>().unwrap_or(0);
        let b = AccueilStageDto {
            encadrement: n(encadrement),
            securite: n(securite),
            activites: n(activites),
            commentaire: Some(commentaire.get_untracked()).filter(|c| !c.trim().is_empty()),
        };
        ecriture.lancer(async move {
            session::client().stages_evaluer_accueil(id, &b).await?;
            Ok("Évaluation de l'accueil enregistrée.".to_string())
        });
    };
    view! {
        <h3>"Accueil par l'organisme"</h3>
        <Selection id="stg-a-enc" libelle="Encadrement" valeur=encadrement options=notes()/>
        <Selection id="stg-a-sec" libelle="Sécurité" valeur=securite options=notes()/>
        <Selection id="stg-a-act" libelle="Activités conformes" valeur=activites options=notes()/>
        <ZoneTexte id="stg-a-com" libelle="Commentaire" valeur=commentaire/>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>
            "Enregistrer l'évaluation de l'accueil"
        </Bouton>
    }
}
