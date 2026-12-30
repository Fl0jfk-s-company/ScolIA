//! Année de cohabitation avec la comptabilité externe (socle 24, F14) : `/web/comptabilite/cohabitation`. ScolIA sort les
//! faits facturables et les payeurs, range les factures PDF au coffre du seul payeur et lit les soldes. Aucune écriture
//! comptable. Le serveur décide de tout ; l'écran envoie les fichiers et montre le résultat.

pub mod modele;

use ent_web_api::types_finances::{
    ExportCohabitationBody, ExportCohabitationDto, ImportSoldesBody,
};
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChargementLong, EnTetePage, EtatVide, Niveau, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::finances_grilles::modele::lien_telechargement;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_COHABITATION: &str = "/web/comptabilite/cohabitation";

#[component]
pub fn PageCohabitation() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Cohabitation comptable"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Cohabitation avec la comptabilité".to_string()
            sous_titre="L'année où la comptabilité reste dans l'ancien logiciel : ce qui sort, et les factures qui reviennent aux seuls payeurs.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !moteur.get().peut_reprendre_facturation() => view! { <AccesRefuse message="Cette page est réservée à la reprise de la facturation."/> }.into_any(),
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
        <p><a href="/web/comptabilite">"← Comptabilité"</a></p>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let ecarts = LocalResource::new(|| async { session::client().ecarts_payeur().await });
    view! {
        <Exports/>
        <Factures apres=Callback::new(move |_| ecarts.refetch())/>
        <Ecarts ecarts=ecarts/>
        <Soldes/>
    }
}

#[component]
fn Exports() -> impl IntoView {
    let mois = RwSignal::new(String::new());
    let resultat = RwSignal::new(None::<ExportCohabitationDto>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let exporter = move |type_export: &'static str| {
        let b = ExportCohabitationBody {
            type_export: type_export.to_string(),
            mois: (type_export == "faits").then(|| mois.get_untracked()),
        };
        resultat.set(None);
        ecriture.lancer(async move {
            let r = session::client().exporter_cohabitation(&b).await?;
            let phrase = format!("{} lignes prêtes à télécharger.", r.lignes);
            resultat.try_set(Some(r));
            Ok(phrase)
        });
    };
    view! {
        <section class="fgc-section" aria-labelledby="coh-exports">
            <h2 id="coh-exports" class="vs-section-titre">"Exports pour la comptabilité"</h2>
            <p>"Des tableaux CSV à reprendre dans le logiciel de comptabilité. Aucun motif d'absence n'y figure."</p>
            <div class="ui-champ">
                <label class="ui-champ__libelle" for="coh-mois">"Mois des faits facturables"</label>
                <input id="coh-mois" class="ui-champ__controle" type="month" prop:value=move || mois.get()
                    on:input=move |e| mois.set(event_target_value(&e))/>
            </div>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| exporter("faits"))>"Faits facturables du mois"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| exporter("payeurs"))>"Payeurs, parts et adresses"</Bouton>
            </div>
            <RetourEcriture ecriture=ecriture/>
            {move || resultat.get().map(|r| view! {
                <p><a href=lien_telechargement(&r.contenu_csv, "text/csv") download=r.nom_fichier.clone()>{format!("Télécharger {}", r.nom_fichier)}</a></p>
                {if r.premier_export {
                    view! { <p class="texte-attenue">"Premier export : aucun changement à signaler."</p> }.into_any()
                } else {
                    view! {
                        <p>{format!("Depuis l'export précédent : {} lignes nouvelles, {} disparues.", r.ajouts.len(), r.retraits.len())}</p>
                        <ul aria-label="Lignes nouvelles">{r.ajouts.iter().take(100).map(|l| view! { <li>"+ "{l.clone()}</li> }).collect_view()}</ul>
                        <ul aria-label="Lignes disparues">{r.retraits.iter().take(100).map(|l| view! { <li>"- "{l.clone()}</li> }).collect_view()}</ul>
                    }.into_any()
                }}
            })}
        </section>
    }
}

#[cfg(target_arch = "wasm32")]
async fn lire_octets(f: &web_sys::File) -> Result<Vec<u8>, String> {
    if f.size() > 8.0 * 1024.0 * 1024.0 {
        return Err(format!("{} dépasse 8 Mo.", f.name()));
    }
    let tampon = wasm_bindgen_futures::JsFuture::from(f.array_buffer())
        .await
        .map_err(|_| format!("{} n'a pas pu être lu.", f.name()))?;
    Ok(web_sys::js_sys::Uint8Array::new(&tampon).to_vec())
}

#[cfg(not(target_arch = "wasm32"))]
async fn lire_octets(_f: &web_sys::File) -> Result<Vec<u8>, String> {
    Ok(Vec::new())
}

fn fichiers(input: &web_sys::HtmlInputElement) -> Vec<web_sys::File> {
    input
        .files()
        .map(|l| (0..l.length()).filter_map(|i| l.get(i)).collect())
        .unwrap_or_default()
}

/// Envoie les factures une à une : une erreur sur l'une n'arrête pas les autres. Rend le compte rendu ligne à ligne.
async fn envoyer_factures(
    manifeste: web_sys::File,
    pdfs: Vec<web_sys::File>,
    suivi: RwSignal<Vec<String>>,
) -> Result<(), String> {
    let texte = String::from_utf8(lire_octets(&manifeste).await?)
        .map_err(|_| "Le fichier de correspondance doit être en UTF-8.".to_string())?;
    let mut lignes = modele::lire_manifeste(&texte)?;
    let (mut depose, mut deja, mut ecarts) = (0, 0, 0);
    for b in &mut lignes {
        let Some(f) = pdfs.iter().find(|f| f.name() == b.nom_fichier) else {
            suivi.try_update(|s| s.push(format!("{} : fichier PDF non choisi.", b.nom_fichier)));
            continue;
        };
        use base64::Engine;
        b.contenu_base64 = base64::engine::general_purpose::STANDARD.encode(lire_octets(f).await?);
        match session::client().deposer_facture_externe(b).await {
            Ok(r) => match r.issue.as_str() {
                "depose" => {
                    depose += 1;
                    if !r.a_un_compte {
                        suivi.try_update(|s| s.push(format!("{} : {}.", b.nom_fichier, r.message)));
                    }
                }
                "deja_depose" => deja += 1,
                _ => {
                    ecarts += 1;
                    suivi.try_update(|s| {
                        s.push(format!("{} : non remise, {}.", b.nom_fichier, r.message))
                    });
                }
            },
            Err(e) => {
                suivi.try_update(|s| s.push(format!("{} : {}", b.nom_fichier, message_echec(e))));
            }
        }
        b.contenu_base64 = String::new();
    }
    suivi.try_update(|s| {
        s.insert(
            0,
            format!("{depose} remises, {deja} déjà remises, {ecarts} écarts de payeur."),
        )
    });
    Ok(())
}

#[component]
fn Factures(apres: Callback<()>) -> impl IntoView {
    let champ_manifeste = NodeRef::<leptos::html::Input>::new();
    let champ_pdfs = NodeRef::<leptos::html::Input>::new();
    let suivi = RwSignal::new(Vec::<String>::new());
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if en_cours.get_untracked() {
            return;
        }
        let (Some(m), Some(p)) = (champ_manifeste.get_untracked(), champ_pdfs.get_untracked())
        else {
            return;
        };
        let (Some(manifeste), pdfs) = (fichiers(&m).into_iter().next(), fichiers(&p)) else {
            return erreur.set(Some("Choisissez le fichier de correspondance.".into()));
        };
        if pdfs.is_empty() {
            return erreur.set(Some("Choisissez les factures PDF.".into()));
        }
        erreur.set(None);
        suivi.set(Vec::new());
        en_cours.set(true);
        leptos::task::spawn_local(async move {
            if let Err(e) = envoyer_factures(manifeste, pdfs, suivi).await {
                erreur.try_set(Some(e));
            }
            en_cours.try_set(false);
            apres.run(());
        });
    };
    view! {
        <section class="fgc-section" aria-labelledby="coh-factures">
            <h2 id="coh-factures" class="vs-section-titre">"Factures à remettre aux payeurs"</h2>
            <p>"Chaque facture ne va qu'au payeur nommé, s'il est bien payeur de l'élève. Sinon rien n'est remis et l'écart apparaît ci-dessous."</p>
            <p><a href=lien_telechargement(modele::MODELE_MANIFESTE, "text/csv") download="correspondance.csv">"Télécharger le modèle de fichier de correspondance"</a></p>
            <form on:submit=envoyer novalidate=true>
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="coh-manifeste">"Fichier de correspondance (CSV)"</label>
                    <input id="coh-manifeste" class="ui-champ__controle" type="file" accept=".csv,text/csv" node_ref=champ_manifeste/>
                </div>
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="coh-pdfs">"Factures (PDF, plusieurs à la fois)"</label>
                    <input id="coh-pdfs" class="ui-champ__controle" type="file" accept=".pdf,application/pdf" multiple=true node_ref=champ_pdfs/>
                </div>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Primaire soumettre=true en_cours=en_cours>"Remettre les factures"</Bouton>
            </form>
            <Show when=move || en_cours.get()><ChargementLong libelle="Envoi des factures…" lignes=1/></Show>
            <ul aria-live="polite">{move || suivi.get().into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
        </section>
    }
}

#[component]
fn Ecarts(
    ecarts: LocalResource<
        Result<Vec<ent_web_api::types_finances::EcartPayeurDto>, ent_web_api::ApiError>,
    >,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ecarts.refetch()));
    view! {
        <section class="fgc-section" aria-labelledby="coh-ecarts">
            <h2 id="coh-ecarts" class="vs-section-titre">"Écarts de payeur à traiter"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match ecarts.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ecarts.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun écart" message="Toutes les factures envoyées ont trouvé leur payeur."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="pile">
                        {l.into_iter().map(|e| view! { <Ecart id=e.id texte=format!("{} : {} pour {}. {}.", e.fichier_nom, e.payeur_fourni, e.eleve, e.motif) ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Ecart(id: Uuid, texte: String, ecriture: Ecriture) -> impl IntoView {
    let resolution = RwSignal::new(String::new());
    let champ = format!("coh-ecart-{}", id.simple());
    let champ_label = champ.clone();
    view! {
        <li class="carte">
            <p>{texte}</p>
            <form on:submit=move |ev| {
                ev.prevent_default();
                let r = resolution.get_untracked();
                ecriture.lancer(async move {
                    session::client().lever_ecart_payeur(id, &r).await?;
                    Ok("Écart levé.".to_string())
                });
            }>
                <label class="ui-champ__libelle" for=champ_label>"Comment l'avez-vous traité ?"</label>
                <input id=champ class="ui-champ__controle" type="text" prop:value=move || resolution.get()
                    on:input=move |e| resolution.set(event_target_value(&e))/>
                <Bouton variante=Variante::Secondaire soumettre=true>"Lever l'écart"</Bouton>
            </form>
        </li>
    }
}

#[component]
fn Soldes() -> impl IntoView {
    let champ = NodeRef::<leptos::html::Input>::new();
    let au = RwSignal::new(String::new());
    let refus = RwSignal::new(Vec::<String>::new());
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Some(c), Ok(date)) = (
            champ.get_untracked(),
            chrono::NaiveDate::parse_from_str(&au.get_untracked(), "%Y-%m-%d"),
        ) else {
            return ecriture
                .erreur
                .set(Some("Indiquez la date du solde.".into()));
        };
        let Some(f) = fichiers(&c).into_iter().next() else {
            return ecriture
                .erreur
                .set(Some("Choisissez le fichier des soldes.".into()));
        };
        refus.set(Vec::new());
        ecriture.lancer(async move {
            let octets = lire_octets(&f)
                .await
                .map_err(ent_web_api::ApiError::Decodage)?;
            let contenu_csv = String::from_utf8(octets).map_err(|_| {
                ent_web_api::ApiError::Decodage("Le fichier doit être en UTF-8.".into())
            })?;
            let r = session::client()
                .importer_soldes_externes(&ImportSoldesBody {
                    au: date,
                    contenu_csv,
                })
                .await?;
            let phrase = format!(
                "{} soldes enregistrés, {} lignes refusées.",
                r.importes,
                r.refus.len()
            );
            refus.try_set(r.refus);
            Ok(phrase)
        });
    };
    view! {
        <section class="fgc-section" aria-labelledby="coh-soldes">
            <h2 id="coh-soldes" class="vs-section-titre">"Soldes à afficher au guichet et aux familles"</h2>
            <p>"Fichier CSV : numero;nom;prenom;date_naissance;payeur_nom;payeur_prenom;solde. Un solde positif reste à payer. Rien n'est écrit en comptabilité."</p>
            <form on:submit=envoyer novalidate=true>
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="coh-au">"Solde à la date du"</label>
                    <input id="coh-au" class="ui-champ__controle" type="date" prop:value=move || au.get()
                        on:input=move |e| au.set(event_target_value(&e))/>
                </div>
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="coh-soldes-fichier">"Fichier des soldes"</label>
                    <input id="coh-soldes-fichier" class="ui-champ__controle" type="file" accept=".csv,text/csv" node_ref=champ/>
                </div>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Lire les soldes"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
            <ul>{move || refus.get().into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
        </section>
    }
}
