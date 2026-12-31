//! Offres de stage et candidatures (STG-140 à STG-149) : `/web/stages/offres`. Le serveur dit qui voit quoi :
//! l'équipe voit tout et décide ; une famille voit les offres publiées et les siennes. Aucune coordonnée affichée.

use ent_types::stages::OrganismeListeDto;
use ent_types::stages_offres::*;
use ent_types::stages_pilotage::EleveRechercheDto;
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Selection, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_en_phrase;

fn rempli(s: String) -> Option<String> {
    Some(s.trim().to_string()).filter(|s| !s.is_empty())
}

fn date(s: String) -> Option<chrono::NaiveDate> {
    s.parse().ok()
}

fn etat_offre(e: &str) -> (&'static str, TonEtat) {
    match e {
        "publiee" => ("Publiée", TonEtat::Ok),
        "proposee" => ("À valider", TonEtat::Avertissement),
        "pourvue" => ("Pourvue", TonEtat::Info),
        "refusee" => ("Refusée", TonEtat::Mal),
        _ => ("Close", TonEtat::Neutre),
    }
}

fn etat_candidature(e: &str) -> &'static str {
    match e {
        "envoyee" => "Envoyée",
        "vue" => "Vue",
        "entretien" => "Entretien",
        "acceptee" => "Acceptée",
        "refusee" => "Refusée",
        _ => "Retirée",
    }
}

#[component]
pub fn PageOffres() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let offres = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().stages_offres().await }
    });
    let candidatures = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().stages_candidatures().await }
    });
    // Vide pour un personnel : lui ne candidate pas pour un élève ici.
    let enfants = LocalResource::new(|| async {
        session::client()
            .stages_mes_eleves_recherche()
            .await
            .unwrap_or_default()
    });
    let carnet = LocalResource::new(move || {
        let lire = moteur.get().a_etablissement("stages.organismes.gerer");
        async move {
            match lire {
                true => session::client().stages_carnet().await.unwrap_or_default(),
                false => Vec::new(),
            }
        }
    });
    view! {
        <Title text="Offres de stage"/>
        <EnTetePage
            surtitre="Stages".to_string()
            titre="Offres et candidatures".to_string()
            sous_titre="Les lieux de stage proposés à l'établissement et les réponses des élèves.".to_string()
        >
            <LienBouton href="/web/stages" variante=Variante::Secondaire>"Retour aux stages"</LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        <Depot ecriture=ecriture/>
        {move || match offres.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des offres…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| offres.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune offre" message="Aucune offre de stage pour le moment."/> }.into_any(),
            Some(Ok(l)) => {
                let decider = moteur.get().a_etablissement("stages.organismes.gerer");
                let enfants = enfants.get().unwrap_or_default();
                let carnet = carnet.get().unwrap_or_default();
                view! {
                    <ul class="stg-liste">
                        {l.into_iter().map(|o| view! {
                            <Offre o=o decider=decider enfants=enfants.clone() carnet=carnet.clone() ecriture=ecriture/>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
        <h2>"Candidatures"</h2>
        {move || match candidatures.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des candidatures…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| candidatures.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune candidature."</p> }.into_any(),
            Some(Ok(l)) => {
                let famille = enfants.get().is_some_and(|e| !e.is_empty());
                view! {
                    <ul class="stg-liste">
                        {l.into_iter().map(|c| view! { <Candidature c=c famille=famille ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Depot(ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let intitule = RwSignal::new(String::new());
    let organisme = RwSignal::new(String::new());
    let commune = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let conditions = RwSignal::new(String::new());
    let dispositif = RwSignal::new(String::new());
    let places = RwSignal::new("1".to_string());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let deposer = move |_| {
        let b = DeposerOffreBody {
            intitule: intitule.get_untracked(),
            organisme_propose: rempli(organisme.get_untracked()),
            commune: rempli(commune.get_untracked()),
            description: rempli(description.get_untracked()),
            conditions: rempli(conditions.get_untracked()),
            dispositif_code: rempli(dispositif.get_untracked()),
            places: places.get_untracked().trim().parse().unwrap_or(1),
            du: date(du.get_untracked()),
            au: date(au.get_untracked()),
            entreprise_id: None,
        };
        ecriture.lancer_unique(
            "Réponse perdue : vérifiez la liste avant de recommencer.",
            async move {
                session::client().stages_deposer_offre(&b).await?;
                ouvert.set(false);
                intitule.set(String::new());
                Ok("Offre envoyée : l'établissement la relit avant de la publier.".to_string())
            },
        );
    };
    let dispositifs = vec![
        (String::new(), "Tout type de stage".to_string()),
        (
            "observation_college".to_string(),
            "Observation (collège)".to_string(),
        ),
        ("seconde_gt".to_string(), "Seconde".to_string()),
        (
            "pfmp".to_string(),
            "Formation en entreprise (lycée pro)".to_string(),
        ),
        ("stage_sts".to_string(), "BTS".to_string()),
    ];
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
            "Proposer un lieu de stage"
        </Bouton>
        {move || ouvert.get().then(|| view! {
            <div class="stg-carte">
                <ChampTexte id="stg-of-intitule" libelle="Intitulé (ce que l'élève fera)".to_string() valeur=intitule requis=true/>
                <ChampTexte id="stg-of-organisme" libelle="Entreprise ou organisme".to_string() valeur=organisme requis=true/>
                <ChampTexte id="stg-of-commune" libelle="Commune".to_string() valeur=commune/>
                <Selection id="stg-of-disp" libelle="Type de stage".to_string() valeur=dispositif options=dispositifs.clone()/>
                <ZoneTexte id="stg-of-desc" libelle="Description".to_string() valeur=description/>
                <ChampTexte id="stg-of-cond" libelle="Conditions (tenue, horaires, âge…)".to_string() valeur=conditions/>
                <ChampTexte id="stg-of-places" libelle="Places".to_string() valeur=places genre="number"/>
                <ChampTexte id="stg-of-du" libelle="Du (facultatif)".to_string() valeur=du genre="date"/>
                <ChampTexte id="stg-of-au" libelle="Au".to_string() valeur=au genre="date"/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(deposer)>"Envoyer l'offre"</Bouton>
            </div>
        })}
    }
}

#[component]
fn Offre(
    o: OffreStageDto,
    decider: bool,
    enfants: Vec<EleveRechercheDto>,
    carnet: Vec<OrganismeListeDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = o.id;
    let (libelle, ton) = etat_offre(&o.etat);
    let entreprise = RwSignal::new(o.entreprise_id.map(|i| i.to_string()).unwrap_or_default());
    let motif = RwSignal::new(String::new());
    let message = RwSignal::new(String::new());
    let eleve = RwSignal::new(
        enfants
            .first()
            .map(|e| e.eleve_id.to_string())
            .unwrap_or_default(),
    );
    let decision = move |d: &'static str| {
        let b = DeciderOffreBody {
            decision: d.to_string(),
            entreprise_id: Uuid::parse_str(&entreprise.get_untracked()).ok(),
            motif: rempli(motif.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client().stages_decider_offre(id, &b).await?;
            Ok("Décision enregistrée.".to_string())
        });
    };
    let candidater = move |_| {
        let Ok(eleve_id) = Uuid::parse_str(&eleve.get_untracked()) else {
            ecriture.manque("Choisissez un élève.");
            return;
        };
        let b = CandidaterBody {
            eleve_id,
            message: rempli(message.get_untracked()),
        };
        ecriture.lancer_unique("Réponse perdue : vérifiez vos candidatures.", async move {
            session::client().stages_candidater(id, &b).await?;
            Ok("Candidature envoyée.".to_string())
        });
    };
    let mut options = vec![(String::new(), "Choisir l'organisme du carnet…".to_string())];
    options.extend(
        carnet
            .iter()
            .map(|c| (c.id.to_string(), c.raison_sociale.clone())),
    );
    let dates = match (o.du, o.au) {
        (Some(d), Some(a)) => Some(format!("Du {} au {}", date_en_phrase(d), date_en_phrase(a))),
        _ => None,
    };
    let ouverte = o.etat == "publiee" && o.places_restantes > 0;
    let proposee = o.etat == "proposee";
    let close = o.etat == "publiee" || proposee;
    view! {
        <li class="stg-carte">
            <p><strong>{o.intitule}</strong>" "<Badge libelle=libelle ton=ton/></p>
            <p>{[Some(o.organisme), o.commune].into_iter().flatten().collect::<Vec<_>>().join(", ")}</p>
            {dates.map(|d| view! { <p>{d}</p> })}
            <p>{format!("{} place(s) libre(s) sur {}", o.places_restantes, o.places)}</p>
            {o.description.map(|d| view! { <p>{d}</p> })}
            {o.conditions.map(|d| view! { <p class="texte-attenue">{d}</p> })}
            {o.motif.map(|d| view! { <p class="texte-attenue">{format!("Motif : {d}")}</p> })}
            {(decider && close).then(|| view! {
                <div class="stg-actions">
                    {proposee.then(|| view! {
                        <Selection id=format!("stg-of-e-{id}") libelle="Organisme".to_string() valeur=entreprise options=options.clone()/>
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| decision("publier"))>"Publier"</Bouton>
                        <ChampTexte id=format!("stg-of-m-{id}") libelle="Motif du refus".to_string() valeur=motif/>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| decision("refuser"))>"Refuser"</Bouton>
                    })}
                    {(!proposee).then(|| view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| decision("clore"))>"Clore l'offre"</Bouton>
                    })}
                </div>
            })}
            {(ouverte && !enfants.is_empty()).then(|| view! {
                <div class="stg-actions">
                    {(enfants.len() > 1).then(|| {
                        let pour: Vec<(String, String)> = enfants.iter().map(|e| (e.eleve_id.to_string(), e.eleve.clone())).collect();
                        view! { <Selection id=format!("stg-of-el-{id}") libelle="Pour".to_string() valeur=eleve options=pour/> }
                    })}
                    <ZoneTexte id=format!("stg-of-msg-{id}") libelle="Quelques mots de motivation".to_string() valeur=message/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(candidater)>"Candidater"</Bouton>
                </div>
            })}
        </li>
    }
}

#[component]
fn Candidature(c: CandidatureStageDto, famille: bool, ecriture: Ecriture) -> impl IntoView {
    let id = c.id;
    let en_cours = matches!(c.etat.as_str(), "envoyee" | "vue" | "entretien");
    let changer = move |etat: &'static str| {
        let b = EtatCandidatureBody {
            etat: etat.to_string(),
        };
        ecriture.lancer(async move {
            session::client().stages_changer_candidature(id, &b).await?;
            Ok("Candidature mise à jour.".to_string())
        });
    };
    view! {
        <li class="stg-carte">
            <p><strong>{c.eleve}</strong>" · "{c.intitule}" ("{c.organisme}")"</p>
            <p>{etat_candidature(&c.etat)}</p>
            {c.message.map(|m| view! { <p class="texte-attenue">{m}</p> })}
            {c.stage_id.map(|s| view! { <p><a href=format!("/web/stages/dossiers/{s}")>"Voir le dossier de stage"</a></p> })}
            {en_cours.then(|| if famille {
                view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| changer("retiree"))>"Retirer"</Bouton>
                }.into_any()
            } else {
                view! {
                    <div class="stg-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| changer("vue"))>"Marquer vue"</Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| changer("entretien"))>"Entretien"</Bouton>
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| changer("acceptee"))>"Accepter"</Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| changer("refusee"))>"Refuser"</Bouton>
                    </div>
                }.into_any()
            })}
        </li>
    }
}
