//! Recours contre un co-signataire solidaire et décès d'un co-signataire (socle 25, P13, PAY-212, CF-98) :
//! `/web/recours-cosignataires`. La comptabilité propose, la direction décide (jamais la même personne), une personne
//! constate la remise de l'avis : rien n'est envoyé par le logiciel. Le serveur décide de tout ; l'écran affiche et transmet.

use ent_types::paiements_recours::*;
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::pilotage_paiements::euros;
use crate::modules::surendettement::jour_valide;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_RECOURS: &str = "/web/recours-cosignataires";

pub fn libelle_statut(s: &str) -> &'static str {
    match s {
        "propose" => "Proposé, en attente de la direction",
        "decide" => "Décidé, avis à remettre",
        "refuse" => "Refusé",
        "avise" => "Avis remis",
        "annule" => "Annulé",
        _ => "Statut inconnu",
    }
}

#[component]
pub fn PageRecoursCosignataires() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let etat = LocalResource::new(move || {
        version.get();
        async { session::client().recours_cosignataires().await }
    });
    view! {
        <Title text="Recours contre un co-signataire"/>
        <EnTetePage titre="Recours contre un co-signataire solidaire"
            sous_titre="Après mise en demeure du payeur, sur décision de la direction ; rien n'est envoyé automatiquement".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || match etat.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des recours…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet espace est réservé à la comptabilité et à la direction."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
            Some(Ok(e)) => view! { <Contenu e=e ecriture=ecriture/> }.into_any(),
        }}
        <p><a href="/web/comptabilite">"← Comptabilité"</a></p>
    }
}

#[component]
fn Contenu(e: RecoursEtatDto, ecriture: Ecriture) -> impl IntoView {
    let actif = e.actif;
    view! {
        {(!actif).then(|| view! {
            <Alerte niveau=Niveau::Info titre="Le recours contre un co-signataire est désactivé. La direction peut l'activer dans les réglages de l'établissement.".to_string()/>
        })}
        {actif.then(|| view! {
            <section class="pile" aria-labelledby="rec-cand">
                <h2 id="rec-cand" class="vs-section-titre">"Propositions possibles"</h2>
                {if e.candidats.is_empty() {
                    view! { <EtatVide titre="Rien à proposer" message="Aucune part impayée après mise en demeure ne concerne un co-signataire solidaire."/> }.into_any()
                } else {
                    e.candidats.into_iter().map(|c| view! { <Candidat c=c ecriture=ecriture/> }).collect_view().into_any()
                }}
            </section>
        })}
        <section class="pile" aria-labelledby="rec-liste">
            <h2 id="rec-liste" class="vs-section-titre">"Recours"</h2>
            {if e.recours.is_empty() {
                view! { <p>"Aucun recours."</p> }.into_any()
            } else {
                e.recours.into_iter().map(|r| view! { <Carte r=r ecriture=ecriture/> }).collect_view().into_any()
            }}
        </section>
        <Deces cosignataires=e.cosignataires ecriture=ecriture/>
    }
}

#[component]
fn Candidat(c: RecoursCandidatDto, ecriture: Ecriture) -> impl IntoView {
    let libelle = format!(
        "{} : {} non réglés par {} pour {} ({}), échéances du {} au {}.",
        c.cosignataire,
        euros(c.montant_centimes),
        c.foyer,
        c.eleve,
        c.annee_scolaire,
        c.periode_du.format("%d/%m/%Y"),
        c.periode_au.format("%d/%m/%Y")
    );
    let b = ProposerRecoursBody {
        foyer_id: c.foyer_id,
        eleve_id: c.eleve_id,
        annee_scolaire: c.annee_scolaire,
        personne_id: c.personne_id,
    };
    let b = StoredValue::new(b);
    view! {
        <div class="pile carte">
            <p>{libelle}</p>
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| {
                    let b = b.get_value();
                    ecriture.lancer(async move {
                        session::client().recours_proposer(&b).await?;
                        Ok("Recours proposé à la direction.".to_string())
                    });
                })>"Proposer le recours"</Bouton>
        </div>
    }
}

#[component]
fn Carte(r: RecoursDto, ecriture: Ecriture) -> impl IntoView {
    let id = r.id;
    let motif = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let mode = RwSignal::new("lrar".to_string());
    let invalide = RwSignal::new(None::<String>);
    let statut = r.statut.clone();
    let decider = move |accepter: bool| {
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            invalide.set(Some("Indiquez le motif de la décision.".into()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client()
                .recours_decider(
                    id,
                    &DeciderRecoursBody {
                        accepter,
                        motif: m.trim().to_string(),
                    },
                )
                .await?;
            Ok("Décision enregistrée.".to_string())
        });
    };
    let aviser = move || {
        let r = reference.get_untracked();
        if r.trim().is_empty() {
            invalide.set(Some(
                "Indiquez la référence de la remise (numéro de recommandé…).".into(),
            ));
            return;
        }
        invalide.set(None);
        let b = AviserRecoursBody {
            mode: mode.get_untracked(),
            reference: r.trim().to_string(),
        };
        ecriture.lancer(async move {
            session::client().recours_aviser(id, &b).await?;
            Ok("Remise de l'avis enregistrée.".to_string())
        });
    };
    let annuler = move || {
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            invalide.set(Some("Indiquez le motif de l'annulation.".into()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client()
                .recours_annuler(
                    id,
                    &AnnulerRecoursBody {
                        motif: m.trim().to_string(),
                    },
                )
                .await?;
            Ok("Recours annulé.".to_string())
        });
    };
    let ouvert = matches!(statut.as_str(), "propose" | "decide" | "avise");
    let a_decider = statut == "propose";
    let a_aviser = statut == "decide";
    view! {
        <section class="pile carte" role="group" aria-label=format!("Recours {}", r.numero)>
            <p><strong>{format!("Recours n° {} — {}", r.numero, r.cosignataire)}</strong>{format!(" — {}", libelle_statut(&statut))}</p>
            <p>{format!("Foyer payeur : {}. Élève : {} ({}). Part impayée : {}, du {} au {}.",
                r.foyer, r.eleve, r.annee_scolaire, euros(r.montant_centimes),
                r.periode_du.format("%d/%m/%Y"), r.periode_au.format("%d/%m/%Y"))}</p>
            {r.motif_decision.map(|m| view! { <p>{format!("Décision : {m}")}</p> })}
            {r.annule_motif.map(|m| view! { <p>{format!("Annulation : {m}")}</p> })}
            {r.avis_reference.map(|m| view! { <p>{format!("Référence de l'avis : {m}")}</p> })}
            {r.avis.map(|t| view! {
                <p>"Texte de l'avis à remettre au co-signataire (montant et période seulement) :"</p>
                <blockquote>{t}</blockquote>
            })}
            {ouvert.then(|| view! {
                <div class="pile">
                    <ChampTexte id=format!("rec-mot-{id}") libelle="Motif (décision ou annulation)".to_string() valeur=motif requis=false/>
                    {a_decider.then(|| view! {
                        <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| decider(true))>"Accepter (direction)"</Bouton>
                        <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| decider(false))>"Refuser (direction)"</Bouton>
                    })}
                    {a_aviser.then(|| view! {
                        <Selection id=format!("rec-mode-{id}") libelle="Mode de remise de l'avis".to_string() valeur=mode options=vec![
                            ("lrar".to_string(), "Recommandé avec accusé de réception".to_string()),
                            ("simple".to_string(), "Courrier simple".to_string()),
                            ("remise_en_main".to_string(), "Remise en main propre".to_string()),
                        ]/>
                        <ChampTexte id=format!("rec-ref-{id}") libelle="Référence de la remise".to_string() valeur=reference requis=false/>
                        <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| aviser())>"Constater la remise de l'avis"</Bouton>
                    })}
                    {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| annuler())>"Annuler le recours"</Bouton>
                </div>
            })}
        </section>
    }
}

#[component]
fn Deces(cosignataires: Vec<CosignataireDto>, ecriture: Ecriture) -> impl IntoView {
    let decedes: Vec<String> = cosignataires
        .iter()
        .filter_map(|c| {
            c.deces_le
                .map(|d| format!("{} (décès du {})", c.nom, d.format("%d/%m/%Y")))
        })
        .collect();
    let mut options = vec![(String::new(), "Choisir un co-signataire".to_string())];
    options.extend(
        cosignataires
            .iter()
            .filter(|c| c.deces_le.is_none())
            .map(|c| (c.personne_id.to_string(), c.nom.clone())),
    );
    let qui = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let constater = move || {
        let Ok(personne_id) = Uuid::parse_str(&qui.get_untracked()) else {
            invalide.set(Some("Choisissez le co-signataire.".into()));
            return;
        };
        let d = date.get_untracked();
        let Some(date_deces) = jour_valide(&d)
            .then(|| d.trim().parse::<chrono::NaiveDate>().ok())
            .flatten()
        else {
            invalide.set(Some("Indiquez la date du décès (AAAA-MM-JJ).".into()));
            return;
        };
        invalide.set(None);
        ecriture.lancer(async move {
            session::client()
                .recours_deces(&DecesCosignataireBody {
                    personne_id,
                    date_deces,
                })
                .await?;
            Ok("Décès enregistré : plus aucun recours ni relance vers cette personne.".to_string())
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="rec-deces">
            <h2 id="rec-deces" class="vs-section-titre">"Décès d'un co-signataire"</h2>
            <p>"Les recours en cours sont annulés ; la créance de succession se traite à la main. Ce constat ne se retire pas."</p>
            {decedes.into_iter().map(|t| view! { <p>{t}</p> }).collect_view()}
            <Selection id="rec-qui".to_string() libelle="Co-signataire".to_string() valeur=qui options=options/>
            <ChampTexte id="rec-date".to_string() libelle="Date du décès (AAAA-MM-JJ)".to_string() valeur=date requis=false/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| constater())>"Constater le décès"</Bouton>
        </section>
    }
}
