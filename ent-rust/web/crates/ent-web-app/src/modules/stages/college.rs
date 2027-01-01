//! Collège, seconde et immersion (socle 39, lot ST8) : le suivi d'une période (qui a trouvé, dossiers en lot,
//! relances, rapport et oral), les conventions signées ailleurs et les élèves accueillis en immersion
//! (`/web/stages/college`). La section « Rapport de stage » de l'élève est dans « Mes conventions ». Le serveur
//! décide des droits ; l'écran affiche son refus tel quel.

use chrono::NaiveDate;
use ent_types::stages::{FiltrePeriodesStage, OrganismeListeDto, PeriodeStageDto};
use ent_types::stages_college::*;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, OptionSegment, Segmente,
    Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::fichier::lire_scan;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::date_en_phrase;

fn libelle(l: &[(&str, &str)], code: &str) -> String {
    l.iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| l.to_string())
}

fn options(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

fn jour(v: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(v, "%Y-%m-%d").ok()
}

/// « 14:30 » en minutes depuis minuit.
fn minutes(v: &str) -> Option<u16> {
    let (h, m) = v.split_once(':')?;
    let (h, m) = (h.parse::<u16>().ok()?, m.parse::<u16>().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

fn telecharger(
    nom: &str,
    octets: Result<Vec<u8>, ent_web_api::ApiError>,
) -> Result<String, ent_web_api::ApiError> {
    enregistrer_telechargement(nom, "application/pdf", &octets?)
        .map_err(ent_web_api::ApiError::Invalide)?;
    Ok("Document téléchargé.".to_string())
}

/// Lit tous les fichiers choisis d'un champ et les encode. Le type réel est contrôlé par le serveur.
#[cfg(target_arch = "wasm32")]
async fn lire_lot(input: web_sys::HtmlInputElement) -> Result<Vec<FichierImportBody>, String> {
    use base64::Engine as _;
    let liste = input.files().ok_or("Choisissez au moins un PDF.")?;
    if liste.length() > 30 {
        return Err("Choisissez 30 fichiers au plus : importez le reste ensuite.".into());
    }
    let mut sortie = Vec::new();
    for i in 0..liste.length() {
        let Some(fichier) = liste.get(i) else {
            continue;
        };
        let tampon = wasm_bindgen_futures::JsFuture::from(fichier.array_buffer())
            .await
            .map_err(|_| "Un fichier n'a pas pu être lu.")?;
        let octets = web_sys::js_sys::Uint8Array::new(&tampon).to_vec();
        sortie.push(FichierImportBody {
            nom_fichier: fichier.name(),
            fichier_base64: base64::engine::general_purpose::STANDARD.encode(octets),
        });
    }
    if sortie.is_empty() {
        return Err("Choisissez au moins un PDF.".into());
    }
    Ok(sortie)
}

#[cfg(not(target_arch = "wasm32"))]
async fn lire_lot(_input: web_sys::HtmlInputElement) -> Result<Vec<FichierImportBody>, String> {
    Err("Le choix d'un fichier se fait dans le navigateur.".into())
}

pub(crate) fn periodes_options(l: &[PeriodeStageDto]) -> Vec<(String, String)> {
    let mut o = vec![(String::new(), "Choisir la période…".to_string())];
    o.extend(
        l.iter()
            .filter(|p| p.etat == "publiee")
            .map(|p| (p.id.to_string(), p.libelle.clone())),
    );
    o
}

#[component]
pub fn PageCollege() -> impl IntoView {
    let section = RwSignal::new("paquet".to_string());
    let opts = vec![
        OptionSegment::new("paquet", "Suivi d'une période"),
        OptionSegment::new("imports", "Conventions importées"),
        OptionSegment::new("immersions", "Immersions"),
    ];
    view! {
        <Title text="Collège, seconde et immersion"/>
        <EnTetePage
            surtitre="Stages".to_string()
            titre="Collège, seconde et immersion".to_string()
            sous_titre="Qui a trouvé un stage, les conventions signées ailleurs et les élèves accueillis.".to_string()
        />
        <div class="stg-actions">
            <LienBouton href="/web/stages" variante=Variante::Secondaire>"Retour aux stages"</LienBouton>
        </div>
        <Segmente nom="stg-college" legende="Section" options=opts valeur=section/>
        {move || match section.get().as_str() {
            "imports" => view! { <SectionImports/> }.into_any(),
            "immersions" => view! { <SectionImmersions/> }.into_any(),
            _ => view! { <SectionPaquet/> }.into_any(),
        }}
    }
}

// ───────────────────────── Suivi d'une période ─────────────────────────

#[component]
fn SectionPaquet() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let periode = RwSignal::new(String::new());
    let periodes = LocalResource::new(|| async {
        session::client()
            .stages_periodes(&FiltrePeriodesStage::default())
            .await
    });
    let paquet = LocalResource::new(move || {
        let _ = version.get();
        let id = Uuid::parse_str(&periode.get()).ok();
        async move {
            match id {
                Some(id) => Some(session::client().stages_paquet(id).await),
                None => None,
            }
        }
    });
    let ouvrir = move |_| {
        let Ok(id) = Uuid::parse_str(&periode.get_untracked()) else {
            ecriture.manque("Choisissez une période.");
            return;
        };
        ecriture.lancer(async move {
            let r = session::client().stages_paquet_ouvrir(id).await?;
            Ok(format!(
                "{} dossier(s) ouvert(s), {} déjà ouvert(s).",
                r.ouverts, r.deja_ouverts
            ))
        });
    };
    let relancer = move |_| {
        let Ok(id) = Uuid::parse_str(&periode.get_untracked()) else {
            ecriture.manque("Choisissez une période.");
            return;
        };
        ecriture.lancer(async move {
            let r = session::client().stages_paquet_relancer(id).await?;
            let sans = if r.sans_adresse.is_empty() {
                String::new()
            } else {
                format!(" À prévenir autrement : {}.", r.sans_adresse.join(", "))
            };
            Ok(format!(
                "{} famille(s) relancée(s), {} déjà relancée(s) récemment.{sans}",
                r.relancees, r.deja_relancees
            ))
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match periodes.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des périodes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| periodes.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <Selection id="stg-pq-periode" libelle="Période".to_string() valeur=periode options=periodes_options(&l)/>
            }.into_any(),
        }}
        {move || match paquet.get().flatten() {
            None => view! { <p class="texte-attenue">"Choisissez une période publiée."</p> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| paquet.refetch())/> }.into_any(),
            Some(Ok(p)) => {
                let sans = p.lignes.iter().filter(|l| matches!(l.situation.as_str(), "sans_dossier" | "sans_lieu" | "incomplet")).count();
                let total = p.lignes.len();
                view! {
                    <p>{format!("{total} élève(s), dont {sans} sans stage complet.")}</p>
                    <div class="stg-actions">
                        {p.peut_ouvrir.then(|| view! {
                            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(ouvrir)>"Ouvrir les dossiers manquants"</Bouton>
                        })}
                        {(sans > 0).then(|| view! {
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(relancer)>
                                "Relancer les familles sans stage"
                            </Bouton>
                        })}
                    </div>
                    <ul class="stg-liste">
                        {p.lignes.into_iter().map(|l| view! { <LigneEleve l=l ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
    }
}

#[component]
fn LigneEleve(l: LignePaquetDto, ecriture: Ecriture) -> impl IntoView {
    let ton = match l.situation.as_str() {
        "signe" => TonEtat::Ok,
        "trouve" => TonEtat::Info,
        "incomplet" => TonEtat::Avertissement,
        _ => TonEtat::Mal,
    };
    let mut details = vec![format!(
        "{} jour(s) sur {}",
        l.jours_couverts, l.jours_attendus
    )];
    if let Some(r) = l.rapport.as_deref() {
        details.push(match r {
            "satisfaisant" => "rapport validé".to_string(),
            "a_reprendre" => "rapport à reprendre".to_string(),
            _ => "rapport à lire".to_string(),
        });
    }
    if let Some(o) = l.oral_le {
        details.push(format!("oral le {}", date_en_phrase(o)));
    }
    if let Some(r) = l.derniere_relance {
        details.push(format!("relancé le {}", date_en_phrase(r)));
    }
    view! {
        <li class="stg-carte">
            <strong>{format!("{} {}", l.eleve_prenom, l.eleve_nom)}</strong>
            {l.classe.clone().map(|c| format!(" · {c}"))}" "
            <Badge libelle=libelle(&SITUATIONS_PAQUET, &l.situation) ton=ton/>
            <p class="texte-attenue">{details.join(" · ")}</p>
            {l.stages.into_iter().enumerate().map(|(i, id)| view! { <Dossier id=id rang=i ecriture=ecriture/> }).collect_view()}
        </li>
    }
}

#[component]
fn Dossier(id: Uuid, rang: usize, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    view! {
        <div class="stg-actions">
            <LienBouton href=format!("/web/stages/dossiers/{id}") variante=Variante::Secondaire>
                {format!("Dossier {}", rang + 1)}
            </LienBouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
                "Rapport et oral"
            </Bouton>
        </div>
        {move || ouvert.get().then(|| view! { <RapportOral id=id ecriture=ecriture/> })}
    }
}

#[component]
fn RapportOral(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let donnees =
        LocalResource::new(move || async move { session::client().stages_rapport(id).await });
    let avis = RwSignal::new("satisfaisant".to_string());
    let appreciation = RwSignal::new(String::new());
    let le = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let jury = RwSignal::new(String::new());
    let pdf = move |_| {
        ecriture.lancer(async move {
            let o = session::client().stages_rapport_pdf(id).await;
            telecharger("rapport-de-stage.pdf", o)
        });
    };
    let donner = move |_| {
        let b = AvisRapportBody {
            avis: avis.get_untracked(),
            appreciation: Some(appreciation.get_untracked()).filter(|a| !a.trim().is_empty()),
        };
        ecriture.lancer(async move {
            session::client().stages_avis_rapport(id, &b).await?;
            Ok("Avis enregistré.".to_string())
        });
    };
    let planifier = move |_| {
        let (Some(d), Some(h)) = (jour(&le.get_untracked()), minutes(&heure.get_untracked()))
        else {
            ecriture
                .erreur
                .set(Some("Indiquez la date et l'heure de l'oral.".to_string()));
            return;
        };
        let b = OralStageDto {
            le: d,
            heure_min: h,
            lieu: lieu.get_untracked(),
            jury: jury.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().stages_planifier_oral(id, &b).await?;
            Ok("Oral planifié.".to_string())
        });
    };
    view! {
        {move || match donnees.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(d)) => {
                let rapport = d.rapport.map(|r| view! {
                    <p>{format!("Rapport : {}", r.nom_fichier)}</p>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(pdf)>"Lire le rapport"</Bouton>
                    <Selection id=format!("stg-avis-{id}") libelle="Avis".to_string() valeur=avis options=vec![
                        ("satisfaisant".to_string(), "Satisfaisant".to_string()),
                        ("a_reprendre".to_string(), "À reprendre".to_string()),
                    ]/>
                    <ZoneTexte id=format!("stg-appr-{id}") libelle="Appréciation" valeur=appreciation/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(donner)>"Enregistrer l'avis"</Bouton>
                });
                let oral = d.oral.map(|o| format!(
                    "Oral le {} à {:02}:{:02}, {}", date_en_phrase(o.le), o.heure_min / 60, o.heure_min % 60, o.lieu
                ));
                view! {
                    {rapport.is_none().then(|| view! { <p class="texte-attenue">"Aucun rapport déposé."</p> })}
                    {rapport}
                    {oral.map(|t| view! { <p>{t}</p> })}
                    <ChampTexte id=format!("stg-oral-d-{id}") libelle="Date de l'oral" valeur=le genre="date"/>
                    <ChampTexte id=format!("stg-oral-h-{id}") libelle="Heure" valeur=heure genre="time"/>
                    <ChampTexte id=format!("stg-oral-l-{id}") libelle="Salle" valeur=lieu/>
                    <ChampTexte id=format!("stg-oral-j-{id}") libelle="Jury" valeur=jury/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(planifier)>"Planifier l'oral"</Bouton>
                }.into_any()
            }
        }}
    }
}

// ───────────────────────── Conventions signées ailleurs ─────────────────────────

#[component]
fn SectionImports() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let source = RwSignal::new("plateforme_nationale".to_string());
    let periode = RwSignal::new(String::new());
    let periodes = LocalResource::new(|| async {
        session::client()
            .stages_periodes(&FiltrePeriodesStage::default())
            .await
    });
    let carnet = LocalResource::new(|| async { session::client().stages_carnet().await });
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().stages_imports().await }
    });
    let champ: NodeRef<leptos::html::Input> = NodeRef::new();
    let importer = move |_| {
        let Some(input) = champ.get_untracked() else {
            return;
        };
        let (s, p) = (
            source.get_untracked(),
            Uuid::parse_str(&periode.get_untracked()).ok(),
        );
        ecriture.lancer(async move {
            let fichiers = lire_lot(input)
                .await
                .map_err(ent_web_api::ApiError::Invalide)?;
            let r = session::client()
                .stages_importer(&ImporterConventionsBody {
                    source: s,
                    periode_id: p,
                    fichiers,
                })
                .await?;
            let refus: Vec<String> = r
                .iter()
                .filter_map(|x| x.refus.as_ref().map(|m| format!("{} : {m}", x.nom_fichier)))
                .collect();
            let ok = r.len() - refus.len();
            Ok(format!(
                "{ok} document(s) importé(s), à vérifier un par un. {}",
                refus.join(" ; ")
            ))
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Selection id="stg-im-source" libelle="Origine".to_string() valeur=source options=options(&SOURCES_IMPORT)/>
        {move || match periodes.get() {
            Some(Ok(l)) => view! {
                <Selection id="stg-im-periode" libelle="Période (restreint la proposition d'élève)".to_string() valeur=periode options=periodes_options(&l)/>
            }.into_any(),
            _ => view! { <Squelette lignes=1 libelle="Chargement des périodes…"/> }.into_any(),
        }}
        <label for="stg-im-fichiers">"Conventions signées (PDF, 30 au plus)"</label>" "
        <input type="file" id="stg-im-fichiers" accept="application/pdf" multiple=true node_ref=champ/>
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(importer)>"Importer"</Bouton>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des imports…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun document" message="Les conventions importées apparaîtront ici."/>
            }.into_any(),
            Some(Ok(l)) => {
                let p = periodes.get().and_then(|r| r.ok()).unwrap_or_default();
                let c = carnet.get().and_then(|r| r.ok()).unwrap_or_default();
                view! {
                    <ul class="stg-liste">
                        {l.into_iter().map(|i| view! {
                            <Import i=i periodes=p.clone() carnet=c.clone() ecriture=ecriture/>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Import(
    i: ImportConventionDto,
    periodes: Vec<PeriodeStageDto>,
    carnet: Vec<OrganismeListeDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = i.id;
    let a_verifier = i.etat == "a_verifier";
    let (etat, ton) = match i.etat.as_str() {
        "confirmee" => ("Confirmée", TonEtat::Ok),
        "rejetee" => ("Écartée", TonEtat::Neutre),
        _ => ("À vérifier", TonEtat::Avertissement),
    };
    let eleve = RwSignal::new(
        i.eleve_id
            .zip(i.eleve.clone())
            .or_else(|| i.eleve_propose_id.zip(i.eleve_propose.clone())),
    );
    let periode = RwSignal::new(i.periode_id.map(|p| p.to_string()).unwrap_or_default());
    let entreprise = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let coches: Vec<(&'static str, &'static str, RwSignal<bool>)> = PARTIES_CONVENTION
        .iter()
        .map(|(c, l)| (*c, *l, RwSignal::new(i.signatures.iter().any(|s| s == c))))
        .collect();
    let choix = StoredValue::new(coches.clone());
    let pdf = move |_| {
        ecriture.lancer(async move {
            let o = session::client().stages_import_pdf(id).await;
            telecharger("convention-importee.pdf", o)
        });
    };
    let confirmer = move |_| {
        let (Some((e, _)), Some(o), Some(d), Some(a)) = (
            eleve.get_untracked(),
            Uuid::parse_str(&entreprise.get_untracked()).ok(),
            jour(&du.get_untracked()),
            jour(&au.get_untracked()),
        ) else {
            ecriture.erreur.set(Some(
                "Choisissez l'élève, l'organisme et les deux dates.".to_string(),
            ));
            return;
        };
        let b = ConfirmerImportBody {
            eleve_id: e,
            periode_id: Uuid::parse_str(&periode.get_untracked()).ok(),
            dispositif_code: None,
            entreprise_id: o,
            du: d,
            au: a,
            signatures: choix
                .get_value()
                .iter()
                .filter(|(_, _, c)| c.get_untracked())
                .map(|(code, _, _)| code.to_string())
                .collect(),
        };
        ecriture.lancer(async move {
            let r = session::client().stages_confirmer_import(id, &b).await?;
            Ok(if r.manquantes.is_empty() {
                "Convention confirmée : le stage est signé.".to_string()
            } else {
                let m: Vec<String> = r
                    .manquantes
                    .iter()
                    .map(|c| libelle(&PARTIES_CONVENTION, c))
                    .collect();
                format!("Rien n'est signé : il manque {}.", m.join(", "))
            })
        });
    };
    let rejeter = move |_| {
        let b = RejeterImportBody {
            motif: motif.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().stages_rejeter_import(id, &b).await?;
            Ok("Document écarté.".to_string())
        });
    };
    let mut orgs = vec![(String::new(), "Choisir l'organisme…".to_string())];
    orgs.extend(
        carnet
            .iter()
            .map(|o| (o.id.to_string(), o.raison_sociale.clone())),
    );
    let formulaire = a_verifier.then(|| view! {
        {move || eleve.get().map(|(_, nom)| view! { <p>{format!("Élève : {nom} (à vérifier sur le document)")}</p> })}
        <RechercheEleve id=format!("stg-im-e-{id}") libelle="Élève".to_string() action="Choisir l'élève".to_string()
            on_choisir=Callback::new(move |(e, nom): (Uuid, String)| eleve.set(Some((e, nom))))/>
        <Selection id=format!("stg-im-p-{id}") libelle="Période".to_string() valeur=periode options=periodes_options(&periodes)/>
        <Selection id=format!("stg-im-o-{id}") libelle="Organisme d'accueil".to_string() valeur=entreprise options=orgs/>
        <p class="texte-attenue">"Organisme absent : ajoutez-le d'abord au carnet."</p>
        <ChampTexte id=format!("stg-im-du-{id}") libelle="Du" valeur=du genre="date"/>
        <ChampTexte id=format!("stg-im-au-{id}") libelle="Au" valeur=au genre="date"/>
        <fieldset>
            <legend>"Signatures que vous voyez sur le document"</legend>
            {coches.iter().map(|(code, l, c)| view! {
                <Case id=format!("stg-im-s-{id}-{code}") libelle=l.to_string() coche=*c/>
            }).collect_view()}
        </fieldset>
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(confirmer)>"Confirmer"</Bouton>
        <ChampTexte id=format!("stg-im-m-{id}") libelle="Motif pour écarter" valeur=motif/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(rejeter)>"Écarter ce document"</Bouton>
    });
    view! {
        <li class="stg-carte">
            <strong>{i.nom_fichier.clone()}</strong>" "
            <Badge libelle=etat.to_string() ton=ton/>
            <p class="texte-attenue">{libelle(&SOURCES_IMPORT, &i.source)}</p>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(pdf)>"Lire le document"</Bouton>
            {formulaire}
        </li>
    }
}

// ───────────────────────── Immersions ─────────────────────────

#[component]
fn SectionImmersions() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().stages_immersions().await }
    });
    let champs: [RwSignal<String>; 7] = std::array::from_fn(|_| RwSignal::new(String::new()));
    let [nom, prenom, origine, contact, accueil, du, au] = champs;
    let majeur = RwSignal::new(false);
    let creer = move |_| {
        let (Some(d), Some(a)) = (jour(&du.get_untracked()), jour(&au.get_untracked())) else {
            ecriture
                .erreur
                .set(Some("Indiquez les deux dates.".to_string()));
            return;
        };
        let b = CreerImmersionBody {
            nom: nom.get_untracked(),
            prenom: prenom.get_untracked(),
            majeur: majeur.get_untracked(),
            etablissement_origine: origine.get_untracked(),
            contact_origine: Some(contact.get_untracked()).filter(|c| !c.trim().is_empty()),
            accueil: accueil.get_untracked(),
            referent_personne_id: None,
            du: d,
            au: a,
        };
        ecriture.lancer(async move {
            session::client().stages_creer_immersion(&b).await?;
            Ok("Immersion enregistrée.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <h2 class="stg-titre-section">"Accueillir un élève d'un autre établissement"</h2>
        <ChampTexte id="stg-imm-nom" libelle="Nom" valeur=nom/>
        <ChampTexte id="stg-imm-prenom" libelle="Prénom" valeur=prenom/>
        <Case id="stg-imm-majeur" libelle="Élève majeur" coche=majeur/>
        <ChampTexte id="stg-imm-origine" libelle="Établissement d'origine" valeur=origine/>
        <ChampTexte id="stg-imm-contact" libelle="Contact de l'établissement d'origine" valeur=contact/>
        <ChampTexte id="stg-imm-accueil" libelle="Formation ou atelier d'accueil" valeur=accueil/>
        <ChampTexte id="stg-imm-du" libelle="Du" valeur=du genre="date"/>
        <ChampTexte id="stg-imm-au" libelle="Au" valeur=au genre="date"/>
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(creer)>"Enregistrer"</Bouton>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des immersions…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune immersion" message="Les élèves accueillis apparaîtront ici."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="stg-liste">
                    {l.into_iter().map(|i| view! { <Immersion i=i ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Immersion(i: ImmersionDto, ecriture: Ecriture) -> impl IntoView {
    let id = i.id;
    let (etat, ton) = match i.etat.as_str() {
        "convention_signee" => ("Convention signée", TonEtat::Ok),
        "annulee" => ("Annulée", TonEtat::Neutre),
        _ => ("Convention à compléter", TonEtat::Avertissement),
    };
    let signes = [i.signe_origine, i.signe_accueil, i.signe_responsables].map(RwSignal::new);
    let [origine, accueil, responsables] = signes;
    let champ: NodeRef<leptos::html::Input> = NodeRef::new();
    let jour_presence = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let deposee = i.convention_deposee;
    let enregistrer = move |_| {
        let input = champ.get_untracked();
        let choisi = input
            .as_ref()
            .and_then(|c| c.files())
            .is_some_and(|f| f.length() > 0);
        let (o, a, r) = (
            origine.get_untracked(),
            accueil.get_untracked(),
            responsables.get_untracked(),
        );
        ecriture.lancer(async move {
            let fichier_base64 = match input.filter(|_| choisi) {
                Some(c) => Some(
                    lire_scan(c)
                        .await
                        .map_err(ent_web_api::ApiError::Invalide)?,
                ),
                None => None,
            };
            let b = ConventionImmersionBody {
                fichier_base64,
                signe_origine: o,
                signe_accueil: a,
                signe_responsables: r,
            };
            session::client()
                .stages_convention_immersion(id, &b)
                .await?;
            Ok("Convention enregistrée.".to_string())
        });
    };
    let pointer = move |present: bool| {
        let Some(j) = jour(&jour_presence.get_untracked()) else {
            ecriture.erreur.set(Some("Indiquez le jour.".to_string()));
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .stages_presence_immersion(id, &PresenceImmersionBody { jour: j, present })
                .await?;
            Ok("Présence enregistrée.".to_string())
        });
    };
    let annuler = move |_| {
        let b = AnnulerImmersionBody {
            motif: motif.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().stages_annuler_immersion(id, &b).await?;
            Ok("Immersion annulée.".to_string())
        });
    };
    let pdf = move |_| {
        ecriture.lancer(async move {
            let o = session::client().stages_immersion_pdf(id).await;
            telecharger("convention-immersion.pdf", o)
        });
    };
    let presences: Vec<String> = i
        .presences
        .iter()
        .map(|p| {
            format!(
                "{} : {}",
                date_en_phrase(p.jour),
                if p.present { "présent" } else { "absent" }
            )
        })
        .collect();
    let majeur = i.majeur;
    view! {
        <li class="stg-carte">
            <strong>{format!("{} {}", i.prenom, i.nom)}</strong>{format!(" · {} · {}", i.etablissement_origine, i.accueil)}" "
            <Badge libelle=etat.to_string() ton=ton/>
            <p class="texte-attenue">{format!("Du {} au {}", date_en_phrase(i.du), date_en_phrase(i.au))}</p>
            {(!presences.is_empty()).then(|| view! { <p>{presences.join(" · ")}</p> })}
            {(i.etat != "annulee").then(|| view! {
                <label for=format!("stg-imm-f-{id}")>"Convention entre établissements (PDF)"</label>" "
                <input type="file" id=format!("stg-imm-f-{id}") accept="application/pdf" node_ref=champ/>
                <Case id=format!("stg-imm-so-{id}") libelle="Signée par l'établissement d'origine" coche=origine/>
                <Case id=format!("stg-imm-sa-{id}") libelle="Signée par notre établissement" coche=accueil/>
                {(!majeur).then(|| view! {
                    <Case id=format!("stg-imm-sr-{id}") libelle="Signée par les responsables" coche=responsables/>
                })}
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer la convention"</Bouton>
                {deposee.then(|| view! { <Bouton variante=Variante::Secondaire on_click=Callback::new(pdf)>"Lire la convention"</Bouton> })}
                <ChampTexte id=format!("stg-imm-j-{id}") libelle="Jour à pointer" valeur=jour_presence genre="date"/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| pointer(true))>"Présent"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| pointer(false))>"Absent"</Bouton>
                <ChampTexte id=format!("stg-imm-m-{id}") libelle="Motif d'annulation" valeur=motif/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(annuler)>"Annuler l'immersion"</Bouton>
            })}
        </li>
    }
}

// ───────────────────────── Élève et responsables ─────────────────────────

/// Rapport et oral de stage, affichés sous « Mes conventions » ; rien n'apparaît sans stage d'observation.
#[component]
pub fn MesRapports(ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().stages_mes_rapports().await });
    view! {
        {move || liste.get().and_then(|r| r.ok()).filter(|l| !l.is_empty()).map(|l| view! {
            <h2 class="stg-titre-section">"Rapport et oral de stage"</h2>
            <ul class="stg-liste">
                {l.into_iter().map(|d| view! { <MonRapport d=d ecriture=ecriture/> }).collect_view()}
            </ul>
        })}
    }
}

#[component]
fn MonRapport(d: RapportOralDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.stage_id;
    let champ: NodeRef<leptos::html::Input> = NodeRef::new();
    let deposer = move |_| {
        let Some(input) = champ.get_untracked() else {
            return;
        };
        let nom = input.files().and_then(|l| l.get(0)).map(|f| f.name());
        let Some(nom) = nom else {
            ecriture
                .erreur
                .set(Some("Choisissez votre rapport en PDF.".to_string()));
            return;
        };
        ecriture.lancer(async move {
            let fichier_base64 = lire_scan(input)
                .await
                .map_err(ent_web_api::ApiError::Invalide)?;
            session::client()
                .stages_deposer_rapport(
                    id,
                    &DeposerRapportBody {
                        nom_fichier: nom,
                        fichier_base64,
                    },
                )
                .await?;
            Ok("Rapport déposé.".to_string())
        });
    };
    let oral = d.oral.map(|o| {
        format!(
            "Oral le {} à {:02}:{:02}, {}",
            date_en_phrase(o.le),
            o.heure_min / 60,
            o.heure_min % 60,
            o.lieu
        )
    });
    let etat = d.rapport.map(|r| {
        let avis = match r.avis.as_deref() {
            Some("satisfaisant") => "validé",
            Some("a_reprendre") => "à reprendre",
            _ => "déposé, en attente d'avis",
        };
        format!(
            "Rapport {avis}{}",
            r.appreciation
                .map(|a| format!(" : {a}"))
                .unwrap_or_default()
        )
    });
    view! {
        <li class="stg-carte">
            <strong>{d.eleve.clone()}</strong>{d.organisme.clone().map(|o| format!(" · {o}"))}
            {etat.map(|t| view! { <p>{t}</p> })}
            {oral.map(|t| view! { <p>{t}</p> })}
            {d.peut_deposer.then(|| view! {
                <label for=format!("stg-rap-{id}")>"Mon rapport (PDF, 10 Mo au plus)"</label>" "
                <input type="file" id=format!("stg-rap-{id}") accept="application/pdf" node_ref=champ/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(deposer)>"Déposer"</Bouton>
            })}
        </li>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heure_et_libelles() {
        assert_eq!(minutes("14:30"), Some(870));
        assert_eq!(minutes("24:00"), None);
        assert_eq!(
            libelle(&SITUATIONS_PAQUET, "sans_lieu"),
            "Sans lieu de stage"
        );
    }
}
