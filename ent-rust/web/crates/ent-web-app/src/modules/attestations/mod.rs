//! Attestations (socle 25, lot P10) : guichet `/web/attestations` (délivrer pour un compte, relire) et espace famille
//! `/web/mes-attestations` (libre-service : attestation de paiement, de frais de garde, de situation de compte, relevé). Une
//! attestation ne porte que des montants ; elle est numérotée et scellée. Routes d'`ent-api` : `/paiements/attestations*`,
//! `/paiements/mes-attestations`. Le serveur décide de tout (un payeur ne délivre que pour ses comptes).

mod modele;

use ent_types::paiements_attestation::{AttestationDemande, AttestationDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::finances::modele::euros;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{analyser_date, libelle_type, titre_ligne, TYPES};

pub const ADRESSE_ATTESTATIONS: &str = "/web/attestations";
pub const ADRESSE_MES_ATTESTATIONS: &str = "/web/mes-attestations";

/// Guichet : délivre pour le compte choisi.
#[component]
pub fn PageAttestations() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Attestations"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Attestations de paiement".to_string()
            sous_titre="Délivrer une attestation de paiement, de frais de garde, de situation de compte ou un relevé.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Guichet/> }.into_any(),
        }}
    }
}

#[component]
fn Guichet() -> impl IntoView {
    let foyer = RwSignal::new(String::new());
    let version = RwSignal::new(0u32);
    let comptes = LocalResource::new(|| async { session::client().finances_comptes().await });
    view! {
        {move || match comptes.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des comptes…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Les comptes payeurs sont réservés à la comptabilité."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| comptes.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let mut foyers: Vec<(Uuid, String)> = Vec::new();
                for c in l {
                    if !foyers.iter().any(|f| f.0 == c.foyer_id) {
                        foyers.push((c.foyer_id, c.libelle_facturation));
                    }
                }
                foyers.sort_by_key(|f| f.1.to_lowercase());
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir le foyer…".to_string()))
                    .chain(foyers.iter().map(|f| (f.0.to_string(), f.1.clone())))
                    .collect();
                view! {
                    <section class="pile carte">
                        <Selection id="at-foyer" libelle="Foyer payeur" valeur=foyer options=options/>
                    </section>
                    {move || Uuid::parse_str(&foyer.get()).ok().map(|f| view! {
                        <FormDemande foyer=Some(f) version=version/>
                        <ListeGuichet foyer=f version=version/>
                    })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn ListeGuichet(foyer: Uuid, version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        version.get();
        async move { session::client().attestations_foyer(foyer).await }
    });
    view! { <Liste liste=liste titre="Attestations déjà délivrées"/> }
}

/// Famille : libre-service.
#[component]
pub fn PageMesAttestations() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().mes_attestations().await }
    });
    view! {
        <Title text="Mes attestations"/>
        <EnTetePage titre="Mes attestations".to_string()
            sous_titre="Obtenir une attestation de ce que vous avez payé (employeur, comité d'entreprise, CAF) ou une attestation de situation de compte.".to_string()/>
        <FormDemande foyer=None version=version/>
        <Liste liste=liste titre="Mes attestations délivrées"/>
    }
}

#[component]
fn Liste(
    liste: LocalResource<Result<Vec<AttestationDto>, ApiError>>,
    titre: &'static str,
) -> impl IntoView {
    view! {
        <section class="pile carte" aria-labelledby="at-liste">
            <h2 id="at-liste" class="vs-section-titre">{titre}</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune attestation" message="Aucune attestation n'a encore été délivrée."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|a| view! { <CarteAttestation a=a/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn FormDemande(foyer: Option<Uuid>, version: RwSignal<u32>) -> impl IntoView {
    let type_att = RwSignal::new("paiement".to_string());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let demander = Callback::new(move |_| {
        let t = type_att.get_untracked();
        let (d, f) = match (
            analyser_date(&debut.get_untracked()),
            analyser_date(&fin.get_untracked()),
        ) {
            (Ok(d), Ok(f)) => (d, f),
            (Err(e), _) | (_, Err(e)) => return ecriture.erreur.set(Some(e)),
        };
        if t != "quitus" && d.is_none() {
            return ecriture
                .erreur
                .set(Some("Indiquez le début de la période (JJ/MM/AAAA).".into()));
        }
        let b = AttestationDemande {
            foyer_id: foyer,
            type_attestation: t,
            eleve_id: None,
            debut: d,
            fin: f,
        };
        ecriture.lancer(async move {
            let a = session::client().attestation_delivrer(&b).await?;
            Ok(format!("Attestation {} délivrée.", a.numero))
        });
    });
    view! {
        <section class="pile carte" aria-labelledby="at-nouvelle">
            <h2 id="at-nouvelle" class="vs-section-titre">"Obtenir une attestation"</h2>
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); demander.run(()); }>
                <Selection id="at-type" libelle="Type" valeur=type_att
                    options=TYPES.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()/>
                <ChampTexte id="at-debut" libelle="Début de la période (JJ/MM/AAAA ; sans objet pour la situation de compte)" valeur=debut/>
                <ChampTexte id="at-fin" libelle="Fin de la période, ou date de situation (JJ/MM/AAAA ; aujourd'hui par défaut)" valeur=fin/>
                <p class="texte-attenue">"Une attestation ne contient que des montants. La situation de compte n'est délivrée que si plus rien n'est dû."</p>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Délivrer l'attestation"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn CarteAttestation(a: AttestationDto) -> impl IntoView {
    let t = libelle_type(&a.type_attestation);
    view! {
        <article class="pile" aria-label=format!("{t} {}", a.numero)>
            <h3>{format!("{t} {}", a.numero)}</h3>
            <p>
                {format!("Du {} au {}", a.periode_debut.format("%d/%m/%Y"), a.periode_fin.format("%d/%m/%Y"))}
                {(a.type_attestation != "quitus").then(|| format!(" — total {}", euros(a.total_centimes)))}
            </p>
            {(a.type_attestation == "quitus").then(|| view! {
                <p>{format!("Aucune somme n'est due au {}.", a.periode_fin.format("%d/%m/%Y"))}</p>
            })}
            {(!a.lignes.is_empty()).then(|| view! {
                <ul aria-label="Détail">
                    {a.lignes.iter().map(|l| view! { <li>{titre_ligne(l)}</li> }).collect_view()}
                </ul>
            })}
            <p class="texte-attenue">
                "Délivrée le "{a.delivre_le.format("%d/%m/%Y").to_string()}" — empreinte "{a.empreinte.chars().take(12).collect::<String>()}"… "
                {if a.conforme {
                    view! { <Badge libelle="Conforme".to_string() ton=TonEtat::Ok/> }.into_any()
                } else {
                    view! { <Badge libelle="Contenu altéré".to_string() ton=TonEtat::Mal/> }.into_any()
                }}
            </p>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| imprimer())>"Imprimer"</Bouton>
        </article>
    }
}

#[cfg(feature = "hydrate")]
fn imprimer() {
    if let Some(w) = web_sys::window() {
        let _ = w.print();
    }
}

#[cfg(not(feature = "hydrate"))]
fn imprimer() {}
