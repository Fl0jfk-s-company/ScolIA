//! Incidents de prélèvement (socle 25, lot P4) : comptabilité `/web/incidents-prelevement` (enregistrer l'avis de la banque
//! ou le geste de l'établissement, représenter l'échéance par une pré-notification spécifique, enquête d'un remboursement) et
//! bloc « Incidents » de l'espace famille `/web/mes-prelevements` (pourquoi, et ce qui se passe maintenant). Le serveur décide
//! (droits, délais, fenêtres, contre-passation) ; l'écran n'affiche jamais un IBAN.

mod modele;

use ent_types::paiements_rtransactions::{
    IncidentFamilleDto, ReferentielMotifsDto, RtransactionDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

use modele::{
    avis_recevable, est_geste_etablissement, euros, jour_recevable, libelle_enquete,
    libelle_fenetre, libelle_nature, libelle_suite, motifs_pour, ton_nature, NATURES,
};

pub const ADRESSE_INCIDENTS_PRELEVEMENT: &str = "/web/incidents-prelevement";

// ── Famille ────────────────────────────────────────────────────────────────────────────────────────────────────

/// Bloc « Incidents de prélèvement » de l'espace famille : ce qui s'est passé, pourquoi, et la suite. Aucun IBAN.
#[component]
pub fn SectionIncidentsFamille() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().mes_incidents().await });
    view! {
        <section class="pile" aria-labelledby="incidents-famille">
            <h2 id="incidents-famille" class="vs-section-titre">"Incidents de prélèvement"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des incidents…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun incident de prélèvement."</p> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|i| view! { <CarteIncidentFamille i=i/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn CarteIncidentFamille(i: IncidentFamilleDto) -> impl IntoView {
    view! {
        <div class="pile carte" role="group" aria-label=format!("Incident {}", i.numero)>
            <p>
                <Badge libelle=libelle_nature(&i.type_rtransaction).to_string() ton=ton_nature(&i.type_rtransaction)/>
                " "<strong>{euros(i.montant_centimes)}</strong>
                {format!(" — prélèvement du {}", i.date_reglement.format("%d/%m/%Y"))}
            </p>
            <p>{i.explication.clone()}</p>
            <p class="texte-attenue">{format!("Motif : {} — {}", i.libelle_motif, libelle_suite(&i.suite))}</p>
        </div>
    }
}

// ── Comptabilité ───────────────────────────────────────────────────────────────────────────────────────────────

#[component]
pub fn PageIncidentsPrelevement() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let referentiel = LocalResource::new(|| async { session::client().referentiel_motifs().await });
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().rtransactions().await }
    });
    view! {
        <Title text="Incidents de prélèvement"/>
        <EnTetePage titre="Incidents de prélèvement"
            sous_titre="Rejets, retours, remboursements, annulations et révocations : avis de la banque et gestes de l'établissement".to_string()/>
        <p><a href="/web/prelevements">"Retour aux prélèvements"</a></p>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des incidents…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet espace est réservé à la comptabilité."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                {move || match referentiel.get() {
                    Some(Ok(r)) => view! { <FormulaireAvis referentiel=r version=version ecriture=ecriture/> }.into_any(),
                    Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.to_string()/> }.into_any(),
                    None => view! { <Squelette lignes=2 libelle="Chargement du référentiel des motifs…"/> }.into_any(),
                }}
                <section class="pile" aria-labelledby="incidents-liste">
                    <h2 id="incidents-liste" class="vs-section-titre">"Incidents enregistrés"</h2>
                    {if l.is_empty() {
                        view! { <EtatVide titre="Aucun incident" message="Aucune R-transaction n'a été enregistrée."/> }.into_any()
                    } else {
                        l.into_iter().map(|r| view! { <CarteIncident r=r ecriture=ecriture/> }).collect_view().into_any()
                    }}
                </section>
            }.into_any(),
        }}
    }
}

#[component]
fn FormulaireAvis(
    referentiel: ReferentielMotifsDto,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let lot = RwSignal::new(String::new());
    let ligne = RwSignal::new(String::new());
    let nature = RwSignal::new("reject".to_string());
    let code = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let lots = LocalResource::new(move || {
        version.get();
        async { session::client().lots().await }
    });
    let detail = LocalResource::new(move || {
        let l = lot.get();
        async move {
            match Uuid::parse_str(&l) {
                Ok(id) => Some(session::client().lot_detail(id).await),
                Err(_) => None,
            }
        }
    });
    let referentiel = StoredValue::new(referentiel);
    let enregistrer = move || {
        let (n, c, m, d, l) = (
            nature.get_untracked(),
            code.get_untracked(),
            motif.get_untracked(),
            date.get_untracked(),
            ligne.get_untracked(),
        );
        let Ok(prelevement) = Uuid::parse_str(&l) else {
            invalide.set(Some(
                "Choisissez le lot puis le prélèvement concerné.".into(),
            ));
            return;
        };
        if let Err(e) = avis_recevable(&n, &c, &m, &d) {
            invalide.set(Some(e.to_string()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            let jour = (!d.trim().is_empty()).then(|| d.trim().to_string());
            let motif = (!m.trim().is_empty()).then(|| m.trim().to_string());
            let r = session::client()
                .rtransaction_enregistrer(&n, prelevement, &c, jour.as_deref(), motif.as_deref())
                .await?;
            Ok(format!(
                "{} enregistré (n° {}).",
                libelle_nature(&r.type_rtransaction),
                r.numero
            ))
        });
    };
    let revoquer = move || {
        let (l, m) = (lot.get_untracked(), motif.get_untracked());
        let Ok(id) = Uuid::parse_str(&l) else {
            invalide.set(Some("Choisissez le lot à révoquer.".into()));
            return;
        };
        if m.trim().is_empty() {
            invalide.set(Some(
                "Un motif est obligatoire pour révoquer un lot.".into(),
            ));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            let r = session::client()
                .rtransaction_revoquer_lot(id, m.trim())
                .await?;
            Ok(format!(
                "{} ligne(s) révoquée(s){}{}.",
                r.revoquees.len(),
                if r.laissees.is_empty() {
                    String::new()
                } else {
                    format!(", {} laissée(s) en l'état", r.laissees.len())
                },
                if r.lot_annule {
                    " ; le lot est annulé"
                } else {
                    ""
                }
            ))
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="incidents-avis">
            <h2 id="incidents-avis" class="vs-section-titre">"Enregistrer un avis ou un geste"</h2>
            <p>"Un seul avis par prélèvement. Le serveur contrôle les délais : retour jusqu'à 5 jours ouvrés après le règlement, remboursement jusqu'à 13 mois, révocation au plus tard la veille ouvrée."</p>
            {move || lots.get().and_then(|r| r.ok()).map(|l| {
                let mut options = vec![(String::new(), "— lot —".to_string())];
                options.extend(l.into_iter().filter(|x| matches!(x.statut.as_str(), "remis" | "execute"))
                    .map(|x| (x.id.to_string(), format!("Lot {} — {}", x.numero, x.mois.format("%m/%Y")))));
                view! { <Selection id="inc-lot".to_string() libelle="Lot".to_string() valeur=lot options=options/> }
            })}
            {move || detail.get().flatten().map(|r| match r {
                Ok(d) => {
                    let mut options = vec![(String::new(), "— prélèvement —".to_string())];
                    options.extend(d.lignes.into_iter().map(|x| (
                        x.prelevement_id.to_string(),
                        format!("{} — facture {} — {} — {}", x.foyer, x.facture_numero, euros(x.montant_centimes), x.date_execution.format("%d/%m/%Y")),
                    )));
                    view! { <Selection id="inc-ligne".to_string() libelle="Prélèvement".to_string() valeur=ligne options=options/> }.into_any()
                }
                Err(e) => view! { <Alerte niveau=Niveau::Erreur titre=e.to_string()/> }.into_any(),
            })}
            <Selection id="inc-nature".to_string() libelle="Nature".to_string() valeur=nature
                options=NATURES.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()/>
            {move || {
                let n = nature.get();
                let motifs = referentiel.with_value(|r| motifs_pour(r, &n).into_iter().map(|m| (m.code.clone(), format!("{} — {}", m.code, m.libelle))).collect::<Vec<_>>());
                let mut options = vec![(String::new(), "— motif —".to_string())];
                options.extend(motifs);
                view! { <Selection id=format!("inc-code-{n}") libelle="Motif (référentiel versionné)".to_string() valeur=code options=options/> }
            }}
            <ChampTexte id="inc-date".to_string() libelle="Date de l'avis (AAAA-MM-JJ, aujourd'hui par défaut)".to_string() valeur=date requis=false/>
            {move || {
                let n = nature.get();
                view! { <ChampTexte id="inc-motif".to_string()
                    libelle=if est_geste_etablissement(&n) { "Motif (obligatoire pour un geste de l'établissement)".to_string() } else { "Commentaire (facultatif)".to_string() }
                    valeur=motif requis=est_geste_etablissement(&n)/> }
            }}
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="rangee">
                <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| enregistrer())>"Enregistrer"</Bouton>
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| revoquer())>"Révoquer tout le lot (avant règlement)"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn CarteIncident(r: RtransactionDto, ecriture: Ecriture) -> impl IntoView {
    let id = r.id;
    let date = RwSignal::new(String::new());
    let conclusion = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let peut_representer = r.suite == "representation";
    let enquete = r.enquete.clone();
    let representer = move || {
        let d = date.get_untracked();
        match jour_recevable(&d) {
            Ok(Some(_)) => {}
            _ => {
                invalide.set(Some(
                    "Indiquez le jour du nouveau prélèvement (AAAA-MM-JJ).".into(),
                ));
                return;
            }
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client()
                .rtransaction_representer(id, d.trim())
                .await?;
            Ok("Échéance annoncée de nouveau : pré-notification spécifique envoyée.".to_string())
        });
    };
    let preuve = move || {
        ecriture.lancer(async move {
            session::client().rtransaction_preuve(id).await?;
            Ok("Preuve de signature jointe à l'enquête.".to_string())
        });
    };
    let conclure = move |fondee: bool| {
        let c = conclusion.get_untracked();
        if c.trim().is_empty() {
            invalide.set(Some("Une conclusion écrite est obligatoire.".into()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client()
                .rtransaction_conclure(id, fondee, c.trim())
                .await?;
            Ok(if fondee {
                "Enquête close : réclamation fondée, mandat révoqué."
            } else {
                "Enquête close : non fondée, mandat réactivé."
            }
            .to_string())
        });
    };
    view! {
        <div class="pile carte" role="group" aria-label=format!("Incident {}", r.numero)>
            <p>
                <Badge libelle=libelle_nature(&r.type_rtransaction).to_string() ton=ton_nature(&r.type_rtransaction)/>
                " "<strong>{format!("n° {} — {}", r.numero, r.foyer)}</strong>
                {format!(" — {} — règlement du {}", euros(r.montant_centimes), r.date_reglement.format("%d/%m/%Y"))}
            </p>
            <p>{format!("Motif {} : {} (référentiel {})", r.code_motif, r.libelle_motif, r.referentiel_version)}
                {r.cause_etablissement.then_some(" — imputable à l'établissement, aucun frais")}
                {r.definitif.then_some(" — motif définitif")}</p>
            <p>{libelle_suite(&r.suite)}{r.raison_manuel.clone().map(|m| format!(" : {m}"))}</p>
            {r.fenetre.clone().map(|f| view! { <p>"Fenêtre : "{libelle_fenetre(&f)}</p> })}
            <p class="texte-attenue">
                {r.encaissement_contrepasse.then_some("Encaissement contre-passé. ")}
                {r.quittance_annulee.then_some("Quittance annulée par pièce d'annulation. ")}
                {r.mandat_suspendu.then_some("Mandat suspendu. ")}
                {r.pause_relances_jusqu.map(|d| format!("Aucune relance jusqu'au {}.", d.format("%d/%m/%Y")))}
            </p>
            {r.motif_saisie.clone().map(|m| view! { <p class="texte-attenue">"Motif saisi : "{m}</p> })}
            <p class="texte-attenue">"Texte envoyé au payeur : "{r.explication.clone()}</p>
            {enquete.clone().map(|e| view! {
                <Alerte niveau=Niveau::Avertissement titre=libelle_enquete(&e.statut).to_string()/>
                {e.preuve_signe_le.map(|d| view! { <p class="texte-attenue">{format!("Preuve : mandat signé le {} ({})", d.format("%d/%m/%Y %H:%M"), e.preuve_mode.clone().unwrap_or_default())}</p> })}
                {e.conclusion.clone().map(|c| view! { <p class="texte-attenue">"Conclusion : "{c}</p> })}
            })}
            {enquete.as_ref().map(|e| e.statut == "ouverte").unwrap_or(false).then(|| view! {
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| preuve())>"Joindre la preuve de signature"</Bouton>
            })}
            {enquete.as_ref().map(|e| !e.statut.starts_with("close")).unwrap_or(false).then(|| view! {
                <ChampTexte id=format!("inc-conclusion-{id}") libelle="Conclusion de l'enquête".to_string() valeur=conclusion requis=false/>
                <div class="rangee">
                    {enquete.as_ref().map(|e| e.statut == "preuve_jointe").unwrap_or(false).then(|| view! {
                        <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| conclure(false))>"Conclure : non fondée"</Bouton>
                    })}
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| conclure(true))>"Conclure : fondée"</Bouton>
                </div>
            })}
            {peut_representer.then(|| view! {
                <ChampTexte id=format!("inc-rep-{id}") libelle="Nouveau jour de prélèvement (AAAA-MM-JJ)".to_string() valeur=date requis=false/>
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| representer())>"Annoncer de nouveau (pré-notification spécifique)"</Bouton>
            })}
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        </div>
    }
}
