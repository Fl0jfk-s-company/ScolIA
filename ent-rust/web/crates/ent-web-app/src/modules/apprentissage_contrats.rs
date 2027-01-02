//! `/web/apprentissage/contrats` : cycle de vie des contrats d'apprentissage et calendrier d'alternance (socle 51, lots PBA6 et PBA7).
//! Le serveur juge les droits (`apprentissage.contrats`, `apprentissage.calendrier`) et toutes les règles ; l'écran déclare. Le jeton
//! d'un lien employeur n'est montré qu'une fois, à l'ouverture.

use ent_web_api::{
    AccompagnementApi, ApiError, ContratSuiviApi, DesignationMaitre, MaitreApprentissageApi,
    NouveauContratApi, OptionsAlternanceApi,
};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::apprentissage_cfa::uuid_saisi;
use crate::modules::apprentissage_choix::ChoixEleveApprentissage;
use crate::modules::apprentissage_suivi::{date_saisie, libelle_etat_contrat};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_complete};

pub const ADRESSE_APPRENTISSAGE_CONTRATS: &str = "/web/apprentissage/contrats";

/// Choix d'un calendrier d'alternance : libellé, année, version et état.
pub fn options_calendriers(o: &OptionsAlternanceApi) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Choisir un calendrier".to_string())];
    v.extend(o.calendriers.iter().map(|c| {
        let annee = o
            .annees
            .iter()
            .find(|a| a.id == c.annee_id)
            .map(|a| format!(", {}", a.libelle))
            .unwrap_or_default();
        let etat = if c.publie {
            "publié"
        } else {
            "en préparation"
        };
        (
            c.id.to_string(),
            format!("{}{annee}, version {} ({etat})", c.libelle, c.version),
        )
    }));
    v
}

/// Libellé d'une étape du cycle de vie du contrat.
pub fn libelle_etape(etape: &str) -> &'static str {
    match etape {
        "signature" => "Signature (CERFA signé importé)",
        "transmission" => "Transmission à l'opérateur de compétences",
        "depot" => "Dépôt (numéro obligatoire)",
        "refus" => "Refus de dépôt",
        _ => "Début d'exécution",
    }
}

/// Texte de la période d'essai.
pub fn texte_essai(jours_comptes: i64, jours_restants: i64, terminee: bool) -> String {
    if terminee {
        format!("Essai terminé ({jours_comptes} jour(s) en entreprise comptés).")
    } else {
        format!("Essai en cours : {jours_comptes} jour(s) comptés, {jours_restants} restant(s).")
    }
}

/// Retour d'une resynchronisation : nombre d'écarts consignés.
pub fn texte_resync(ecarts: usize) -> String {
    match ecarts {
        0 => "Resynchronisation consignée : aucun écart relevé pour ce contrat dans cet import (vérifiez que l'import le concerne).".to_string(),
        1 => {
            "Resynchronisation consignée : 1 écart relevé (le contrat n'a pas changé).".to_string()
        }
        n => {
            format!("Resynchronisation consignée : {n} écarts relevés (le contrat n'a pas changé).")
        }
    }
}

#[component]
pub fn PageApprentissageContrats() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Contrats d'apprentissage"/>
        <EnTetePage
            surtitre="Post-bac".to_string()
            titre="Contrats d'apprentissage".to_string()
            sous_titre="Étapes, avenants, période d'essai, lien employeur et calendrier d'alternance.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Accompagnements/><Contrats/><Calendrier/> }.into_any(),
        }}
    }
}

#[component]
fn Contrats() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().apprentissage_contrats().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let autorise = Memo::new(move |_| matches!(liste.get(), Some(Ok(_))));
    view! {
        <RetourEcriture ecriture=ecr/>
        // La saisie n'est proposée qu'à qui peut lire les contrats ; le serveur juge de nouveau à l'envoi.
        {move || autorise.get().then(|| view! { <FormContrat ecriture=ecr/> })}
        <section class="fgc-section" aria-labelledby="ct-liste">
            <h2 id="ct-liste" class="vs-section-titre">"Contrats"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès aux contrats d'apprentissage."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun contrat" message="Aucun contrat d'apprentissage n'est enregistré."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|c| view! { <UnContrat contrat=c ecriture=ecr/> }).collect_view().into_any(),
            }}
        </section>
    }
}

/// États possibles à la saisie (un contrat recopié d'un CFA arrive souvent déjà déposé).
fn etats_initiaux() -> Vec<(String, String)> {
    [
        ("projet", "Projet"),
        ("signe", "Signé"),
        ("transmis_opco", "Transmis à l'opérateur de compétences"),
        ("depose", "Déposé"),
        ("en_cours", "En cours"),
    ]
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .to_vec()
}

/// Champ facultatif : vide veut dire absent.
fn facultatif(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

/// Les saisies du formulaire de contrat, avant contrôle.
#[derive(Clone, Copy)]
struct SaisieContrat {
    eleve: RwSignal<Option<(Uuid, String)>>,
    employeur: RwSignal<String>,
    siret: RwSignal<String>,
    source: RwSignal<String>,
    reference: RwSignal<String>,
    diplome: RwSignal<String>,
    rncp: RwSignal<String>,
    opco: RwSignal<String>,
    debut: RwSignal<String>,
    fin: RwSignal<String>,
    formation: RwSignal<String>,
    etat: RwSignal<String>,
    numero: RwSignal<String>,
    derogatoire: RwSignal<bool>,
}

impl SaisieContrat {
    fn nouvelle() -> Self {
        Self {
            eleve: RwSignal::new(None),
            employeur: RwSignal::new(String::new()),
            siret: RwSignal::new(String::new()),
            source: RwSignal::new("scolia".to_string()),
            reference: RwSignal::new(String::new()),
            diplome: RwSignal::new(String::new()),
            rncp: RwSignal::new(String::new()),
            opco: RwSignal::new(String::new()),
            debut: RwSignal::new(String::new()),
            fin: RwSignal::new(String::new()),
            formation: RwSignal::new(String::new()),
            etat: RwSignal::new("projet".to_string()),
            numero: RwSignal::new(String::new()),
            derogatoire: RwSignal::new(false),
        }
    }

    /// Le contrat à envoyer ; les règles métier (durée, SIRET, chevauchement) sont jugées par le serveur.
    fn contrat(&self) -> Result<NouveauContratApi, String> {
        let (eleve_id, _) = self.eleve.get_untracked().ok_or("Choisissez l'élève.")?;
        let employeur_entreprise_id =
            uuid_saisi(&self.employeur.get_untracked()).map_err(|_| "Choisissez l'employeur.")?;
        let diplome = self.diplome.get_untracked();
        if diplome.trim().is_empty() {
            return Err("Le diplôme visé est obligatoire.".to_string());
        }
        let formation = match facultatif(&self.formation.get_untracked()) {
            None => None,
            Some(d) => Some(date_saisie(&d)?),
        };
        Ok(NouveauContratApi {
            eleve_id,
            source: self.source.get_untracked(),
            reference_source: facultatif(&self.reference.get_untracked()),
            employeur_entreprise_id,
            siret_execution: self.siret.get_untracked().split_whitespace().collect(),
            diplome_code: diplome.trim().to_string(),
            rncp_code: facultatif(&self.rncp.get_untracked()),
            opco_code: facultatif(&self.opco.get_untracked()),
            debut: date_saisie(&self.debut.get_untracked())?,
            fin: date_saisie(&self.fin.get_untracked())?,
            debut_formation: formation,
            numero_depot: facultatif(&self.numero.get_untracked()),
            etat_initial: self.etat.get_untracked(),
            duree_derogatoire: self.derogatoire.get_untracked(),
        })
    }
}

/// PBA-190 : saisie d'un contrat à la main (l'import du CFA reste l'autre voie).
#[component]
fn FormContrat(ecriture: Ecriture) -> impl IntoView {
    let s = SaisieContrat::nouvelle();
    let erreur = RwSignal::new(None::<String>);
    let carnet = LocalResource::new(|| async { session::client().stages_carnet().await });
    // Choisir un employeur reprend son SIRET, qui reste modifiable (un autre établissement de la même entreprise).
    Effect::new(move |_| {
        let choisi = s.employeur.get();
        if let Some(Ok(l)) = carnet.get() {
            if let Some(siret) = l
                .iter()
                .find(|o| o.id.to_string() == choisi)
                .and_then(|o| o.siret.clone())
            {
                s.siret.set(siret);
            }
        }
    });
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match s.contrat() {
            Err(m) => erreur.set(Some(m)),
            Ok(c) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().apprentissage_creer_contrat(&c).await?;
                    s.eleve.set(None);
                    Ok("Contrat enregistré.".to_string())
                });
            }
        }
    };
    let sources = [
        ("scolia", "Suivi dans ScolIA"),
        ("cfa_externe", "Recopié d'un CFA"),
    ]
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .to_vec();
    view! {
        <details>
            <summary>"Saisir un contrat d'apprentissage"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChoixEleveApprentissage id="ct-n-eleve" choisi=s.eleve/>
                {move || match carnet.get() {
                    None => view! { <Squelette lignes=1 libelle="Chargement des employeurs…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| carnet.refetch())/> }.into_any(),
                    Some(Ok(l)) => {
                        let mut options = vec![(String::new(), "Choisir…".to_string())];
                        options.extend(l.iter().map(|o| (o.id.to_string(), o.raison_sociale.clone())));
                        view! { <Selection id="ct-n-emp" libelle="Employeur (carnet des organismes)" valeur=s.employeur options=options/> }.into_any()
                    }
                }}
                <ChampTexte id="ct-n-siret" libelle="SIRET du lieu d'exécution" valeur=s.siret requis=true aide="14 chiffres."/>
                <Selection id="ct-n-source" libelle="Origine du contrat" valeur=s.source options=sources/>
                <ChampTexte id="ct-n-ref" libelle="Référence chez le CFA" valeur=s.reference aide="Facultatif."/>
                <ChampTexte id="ct-n-diplome" libelle="Diplôme visé" valeur=s.diplome requis=true/>
                <ChampTexte id="ct-n-rncp" libelle="Code RNCP" valeur=s.rncp aide="Facultatif."/>
                <ChampTexte id="ct-n-opco" libelle="Opérateur de compétences" valeur=s.opco aide="Facultatif."/>
                <ChampTexte id="ct-n-debut" libelle="Début du contrat" valeur=s.debut requis=true aide="AAAA-MM-JJ"/>
                <ChampTexte id="ct-n-fin" libelle="Fin du contrat" valeur=s.fin requis=true aide="AAAA-MM-JJ, de six mois à trois ans."/>
                <ChampTexte id="ct-n-formation" libelle="Début de la formation" valeur=s.formation aide="AAAA-MM-JJ ; facultatif."/>
                <Selection id="ct-n-etat" libelle="Où en est le contrat" valeur=s.etat options=etats_initiaux()/>
                <ChampTexte id="ct-n-numero" libelle="Numéro de dépôt" valeur=s.numero aide="Seulement pour un contrat déposé ou en cours."/>
                <label>
                    <input type="checkbox" prop:checked=move || s.derogatoire.get() on:change=move |ev| s.derogatoire.set(event_target_checked(&ev))/>
                    " Durée dérogatoire légale (jusqu'à 4 ans)"
                </label>
                <p class="texte-attenue">"La raison n'est ni demandée ni enregistrée."</p>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer le contrat"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
fn UnContrat(contrat: ContratSuiviApi, ecriture: Ecriture) -> impl IntoView {
    let id = contrat.id;
    view! {
        <article class="pile carte">
            <h3>
                {format!("{} {}", contrat.prenom, contrat.nom)}" "
                <Badge libelle=libelle_etat_contrat(&contrat.etat) ton=TonEtat::Neutre/>
            </h3>
            <p>{contrat.diplome_code}" — du "{date_complete(contrat.debut).to_lowercase()}" au "{date_complete(contrat.fin).to_lowercase()}</p>
            <Essai contrat=id/>
            <Signatures contrat=id ecriture=ecriture/>
            <FormEtape contrat=id ecriture=ecriture/>
            <FormAvenant contrat=id ecriture=ecriture/>
            <Maitres contrat=id ecriture=ecriture/>
            <FormResync contrat=id ecriture=ecriture/>
            <div class="fgc-actions">
                <Bouton
                    variante=Variante::Secondaire
                    en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().apprentissage_terminer_contrat(id, aujourdhui()).await?;
                            Ok("Contrat terminé à son terme.".to_string())
                        });
                    })
                >"Clore à son terme"</Bouton>
            </div>
        </article>
    }
}

/// PBA-192 : signatures des titulaires d'un apprenti mineur (rien à montrer pour un majeur).
#[component]
fn Signatures(contrat: Uuid, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client().apprentissage_signatures(contrat).await
    });
    view! {
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <p>"Signature des titulaires :"</p>
                <ul>
                    {l.into_iter().map(|s| {
                        let personne = s.personne_id;
                        let etat = match s.mode.as_deref() {
                            Some("compte") => "signé dans l'ENT",
                            Some(_) => "signé sur papier",
                            None => "à recueillir",
                        };
                        let a_recueillir = s.mode.is_none();
                        view! {
                            <li>
                                {format!("{} : {etat}", s.nom)}
                                {a_recueillir.then(|| view! {
                                    " "
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().apprentissage_signature_papier(contrat, personne).await?;
                                            liste.refetch();
                                            Ok("Signature papier constatée.".to_string())
                                        });
                                    })>"Signé sur papier"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

/// PBA-197 : apprentis en rupture à accompagner.
#[component]
fn Accompagnements() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().apprentissage_accompagnements().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="fgc-section" aria-labelledby="ct-acc">
                    <h2 id="ct-acc" class="vs-section-titre">"Accompagnement des ruptures"</h2>
                    <RetourEcriture ecriture=ecr/>
                    {l.into_iter().map(|a| view! { <UnAccompagnement a=a ecriture=ecr/> }).collect_view()}
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn UnAccompagnement(a: AccompagnementApi, ecriture: Ecriture) -> impl IntoView {
    let id = a.id;
    let suivi = RwSignal::new(a.suivi.clone().unwrap_or_default());
    let ouvert = a.clos_le.is_none();
    let envoyer = move |clore: bool| {
        let texte = suivi.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .apprentissage_accompagnement_suivre(id, &texte, clore)
                .await?;
            Ok("Suivi enregistré.".to_string())
        });
    };
    view! {
        <article class="pile carte">
            <p>{format!("{} {} : rupture suivie depuis le {}, à prendre en charge avant le {}.",
                a.prenom, a.nom, a.ouvert_le.format("%d/%m/%Y"), a.echeance.format("%d/%m/%Y"))}</p>
            {if ouvert {
                view! {
                    <ChampTexte id=format!("acc-{id}") libelle="Suivi mené" valeur=suivi/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| envoyer(false))>"Enregistrer"</Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| envoyer(true))>"Clore"</Bouton>
                    </div>
                }.into_any()
            } else {
                view! { <p>{format!("Clos : {}", a.suivi.unwrap_or_default())}</p> }.into_any()
            }}
        </article>
    }
}

#[component]
fn Essai(contrat: Uuid) -> impl IntoView {
    let texte = RwSignal::new(None::<String>);
    let afficher = move |_| {
        leptos::task::spawn_local(async move {
            texte.set(Some(
                match session::client()
                    .apprentissage_essai(contrat, aujourdhui())
                    .await
                {
                    Ok(e) => texte_essai(e.jours_comptes, e.jours_restants, e.terminee),
                    Err(_) => "Période d'essai indisponible.".to_string(),
                },
            ));
        });
    };
    view! {
        <div class="fgc-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(afficher)>"Voir la période d'essai"</Bouton>
        </div>
        {move || texte.get().map(|t| view! { <p role="status">{t}</p> })}
    }
}

#[component]
fn FormEtape(contrat: Uuid, ecriture: Ecriture) -> impl IntoView {
    let etape = RwSignal::new("signature".to_string());
    let jour = RwSignal::new(aujourdhui().to_string());
    let numero = RwSignal::new(String::new());
    let piece = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let p = piece.get_untracked();
        let piece_id = if p.trim().is_empty() {
            None
        } else {
            match uuid_saisi(&p) {
                Ok(u) => Some(u),
                Err(m) => return erreur.set(Some(m)),
            }
        };
        erreur.set(None);
        let (e, n) = (etape.get_untracked(), numero.get_untracked());
        ecriture.lancer(async move {
            let n = (!n.trim().is_empty()).then_some(n);
            session::client()
                .apprentissage_avancer_contrat(contrat, &e, n.as_deref(), d, piece_id)
                .await?;
            Ok(format!("Étape enregistrée : {}.", libelle_etape(&e)))
        });
    };
    let options = ["signature", "transmission", "depot", "refus", "debut"]
        .iter()
        .map(|e| ((*e).to_string(), libelle_etape(e).to_string()))
        .collect::<Vec<_>>();
    view! {
        <details>
            <summary>"Faire avancer le contrat"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id=format!("ct-e-{contrat}") libelle="Étape" valeur=etape options=options/>
                <ChampTexte id=format!("ct-j-{contrat}") libelle="Date d'effet" valeur=jour aide="AAAA-MM-JJ" requis=true/>
                <ChampTexte id=format!("ct-n-{contrat}") libelle="Numéro de dépôt" valeur=numero aide="Obligatoire pour un dépôt."/>
                <ChampTexte id=format!("ct-p-{contrat}") libelle="Identifiant de la pièce" valeur=piece aide="Obligatoire pour une signature."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer l'étape"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
fn FormAvenant(contrat: Uuid, ecriture: Ecriture) -> impl IntoView {
    let jour = RwSignal::new(aujourdhui().to_string());
    let fin = RwSignal::new(String::new());
    let detail = RwSignal::new(String::new());
    let derogatoire = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let f = fin.get_untracked();
        let nouvelle_fin = if f.trim().is_empty() {
            None
        } else {
            match date_saisie(&f) {
                Ok(d) => Some(d),
                Err(m) => return erreur.set(Some(m)),
            }
        };
        let t = detail.get_untracked();
        if t.trim().is_empty() {
            return erreur.set(Some("Le détail de l'avenant est obligatoire.".to_string()));
        }
        erreur.set(None);
        let derog = derogatoire.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .apprentissage_avenant(contrat, d, nouvelle_fin, t.trim(), derog)
                .await?;
            Ok("Avenant enregistré.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Enregistrer un avenant"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("av-j-{contrat}") libelle="Date d'effet" valeur=jour aide="AAAA-MM-JJ" requis=true/>
                <ChampTexte id=format!("av-f-{contrat}") libelle="Nouvelle fin" valeur=fin aide="AAAA-MM-JJ ; facultatif."/>
                <ChampTexte id=format!("av-d-{contrat}") libelle="Détail" valeur=detail requis=true/>
                <label>
                    <input type="checkbox" prop:checked=move || derogatoire.get() on:change=move |ev| derogatoire.set(event_target_checked(&ev))/>
                    " Durée dérogatoire légale (contrat jusqu'à 4 ans au lieu de 3)"
                </label>
                <p class="texte-attenue">"La raison n'est ni demandée ni enregistrée."</p>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer l'avenant"</Bouton></div>
            </form>
        </details>
    }
}

/// Resynchronisation d'un contrat reçu d'un CFA : consigne les écarts d'un import validé, sans modifier le contrat.
#[component]
fn FormResync(contrat: Uuid, ecriture: Ecriture) -> impl IntoView {
    let import = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let i = match uuid_saisi(&import.get_untracked()) {
            Ok(i) => i,
            Err(m) => return erreur.set(Some(m)),
        };
        let j = jour.get_untracked();
        let date = if j.trim().is_empty() {
            None
        } else {
            match date_saisie(&j) {
                Ok(d) => Some(d),
                Err(m) => return erreur.set(Some(m)),
            }
        };
        erreur.set(None);
        ecriture.lancer(async move {
            let n = session::client()
                .apprentissage_resynchroniser_contrat(contrat, i, date)
                .await?;
            Ok(texte_resync(n))
        });
    };
    view! {
        <details>
            <summary>"Resynchroniser avec le fichier du CFA"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <p>"Pour un contrat reçu d'un CFA : les écarts avec le fichier sont consignés au dossier du contrat. Le contrat lui-même ne change pas ; une correction passe par un avenant ou une étape datée."</p>
                <ChampTexte id=format!("rs-i-{contrat}") libelle="Identifiant de l'import" valeur=import requis=true aide="Copié depuis la page des fichiers reçus du CFA."/>
                <ChampTexte id=format!("rs-j-{contrat}") libelle="Date d'effet" valeur=jour aide="AAAA-MM-JJ ; aujourd'hui par défaut."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Resynchroniser"</Bouton></div>
            </form>
        </details>
    }
}

/// Maître encore en mission après la date donnée (une mission close ce jour-là ne reçoit plus de lien).
pub fn en_mission(m: &MaitreApprentissageApi, jour: chrono::NaiveDate) -> bool {
    m.au.is_none_or(|au| au > jour)
}

/// « Jean Martin (jean@exemple.fr) ».
pub fn libelle_maitre(m: &MaitreApprentissageApi) -> String {
    let nom = format!("{} {}", m.prenom, m.nom).trim().to_string();
    match &m.email {
        Some(e) => format!("{nom} ({e})"),
        None => nom,
    }
}

/// Maîtres d'apprentissage du contrat : liste, déclaration, fin de mission et lien personnel.
#[component]
fn Maitres(contrat: Uuid, ecriture: Ecriture) -> impl IntoView {
    let maitres = LocalResource::new(move || async move {
        session::client().apprentissage_maitres(contrat).await
    });
    view! {
        <div class="pile">
            <h4>"Maître d'apprentissage"</h4>
            {move || match maitres.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <p class="texte-attenue">"Vous n'avez pas accès aux maîtres d'apprentissage."</p> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| maitres.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let actifs: Vec<MaitreApprentissageApi> = l
                        .iter()
                        .filter(|m| en_mission(m, aujourdhui()))
                        .cloned()
                        .collect();
                    view! {
                        {if l.is_empty() {
                            view! { <p>"Aucun maître n'est encore déclaré."</p> }.into_any()
                        } else {
                            view! {
                                <ul class="stg-liste">
                                    {l.into_iter().map(|m| view! { <LigneMaitre maitre=m ecriture=ecriture/> }).collect_view()}
                                </ul>
                            }.into_any()
                        }}
                        <DeclarerMaitre contrat=contrat ecriture=ecriture actifs=actifs.clone()/>
                        <FormLien contrat=contrat maitres=actifs/>
                    }.into_any()
                }
            }}
        </div>
    }
}

#[component]
fn LigneMaitre(maitre: MaitreApprentissageApi, ecriture: Ecriture) -> impl IntoView {
    let id = maitre.id;
    let actif = maitre.au.is_none();
    let periode = match maitre.au {
        Some(au) => format!(
            "du {} au {}",
            date_complete(maitre.du).to_lowercase(),
            date_complete(au).to_lowercase()
        ),
        None => format!("depuis le {}", date_complete(maitre.du).to_lowercase()),
    };
    view! {
        <li>
            {libelle_maitre(&maitre)}", "{periode}" "
            {actif.then(|| view! {
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().apprentissage_terminer_maitre(id, aujourdhui()).await?;
                        Ok("Mission terminée ; ses liens ouverts sont révoqués.".to_string())
                    });
                })>"Terminer sa mission aujourd'hui"</Bouton>
            })}
        </li>
    }
}

#[component]
fn DeclarerMaitre(
    contrat: Uuid,
    ecriture: Ecriture,
    actifs: Vec<MaitreApprentissageApi>,
) -> impl IntoView {
    let contacts = LocalResource::new(move || async move {
        session::client()
            .apprentissage_contacts_employeur(contrat)
            .await
    });
    let contact = RwSignal::new(String::new());
    let nom = RwSignal::new(String::new());
    let prenom = RwSignal::new(String::new());
    let email = RwSignal::new(String::new());
    let du = RwSignal::new(aujourdhui().to_string());
    let remplace = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let en_cours: Vec<Uuid> = actifs
        .iter()
        .filter(|m| m.au.is_none())
        .map(|m| m.id)
        .collect();
    let a_remplacer = !en_cours.is_empty();
    let en_cours = StoredValue::new(en_cours);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = match date_saisie(&du.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let choix = contact.get_untracked();
        let designation = match Uuid::parse_str(&choix) {
            Ok(c) => DesignationMaitre::Contact(c),
            Err(_) => {
                let (n, p, e) = (
                    nom.get_untracked(),
                    prenom.get_untracked(),
                    email.get_untracked(),
                );
                if n.trim().is_empty() {
                    return erreur.set(Some(
                        "Choisissez un contact ou saisissez au moins le nom.".to_string(),
                    ));
                }
                DesignationMaitre::Saisi {
                    nom: n,
                    prenom: p,
                    email: (!e.trim().is_empty()).then(|| e.trim().to_string()),
                }
            }
        };
        erreur.set(None);
        let anciens = if remplace.get_untracked() {
            en_cours.get_value()
        } else {
            Vec::new()
        };
        ecriture.lancer(async move {
            // Le nouveau maître d'abord : un refus ne laisse jamais le contrat sans personne.
            session::client()
                .apprentissage_declarer_maitre(contrat, &designation, d)
                .await?;
            for ancien in anciens {
                session::client()
                    .apprentissage_terminer_maitre(ancien, d)
                    .await?;
            }
            Ok("Maître d'apprentissage déclaré.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Déclarer un maître d'apprentissage"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                {move || match contacts.get() {
                    Some(Ok(l)) if !l.is_empty() => {
                        let mut options = vec![(String::new(), "Saisir un autre nom".to_string())];
                        options.extend(l.into_iter().map(|c| {
                            let fonction = c.fonction.map(|f| format!(", {f}")).unwrap_or_default();
                            (c.id.to_string(), format!("{} {}{fonction}", c.prenom, c.nom))
                        }));
                        view! { <Selection id=format!("ma-c-{contrat}") libelle="Contact de l'entreprise" valeur=contact options=options/> }.into_any()
                    }
                    _ => ().into_any(),
                }}
                <div hidden=move || !contact.get().is_empty()>
                    <ChampTexte id=format!("ma-n-{contrat}") libelle="Nom" valeur=nom/>
                    <ChampTexte id=format!("ma-p-{contrat}") libelle="Prénom" valeur=prenom/>
                    <ChampTexte id=format!("ma-e-{contrat}") libelle="Courriel" valeur=email aide="Facultatif."/>
                </div>
                <ChampTexte id=format!("ma-d-{contrat}") libelle="À partir du" valeur=du aide="AAAA-MM-JJ" requis=true/>
                {a_remplacer.then(|| view! {
                    <label>
                        <input type="checkbox" prop:checked=move || remplace.get() on:change=move |ev| remplace.set(event_target_checked(&ev))/>
                        " Remplace le maître actuel (sa mission s'arrête à cette date)"
                    </label>
                })}
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Déclarer"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
fn FormLien(contrat: Uuid, maitres: Vec<MaitreApprentissageApi>) -> impl IntoView {
    let options: Vec<(String, String)> = maitres
        .iter()
        .map(|m| (m.personne_id.to_string(), libelle_maitre(m)))
        .collect();
    let personne = RwSignal::new(options.first().map(|o| o.0.clone()).unwrap_or_default());
    let aucun = options.is_empty();
    let options = StoredValue::new(options);
    let jours = RwSignal::new("30".to_string());
    let erreur = RwSignal::new(None::<String>);
    let lien = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(p) = Uuid::parse_str(&personne.get_untracked()) else {
            return erreur.set(Some("Choisissez le maître d'apprentissage.".to_string()));
        };
        let Ok(j) = jours.get_untracked().trim().parse::<i64>() else {
            return erreur.set(Some("Durée en jours attendue (1 à 180).".to_string()));
        };
        erreur.set(None);
        leptos::task::spawn_local(async move {
            match session::client()
                .apprentissage_ouvrir_lien(contrat, p, j)
                .await
            {
                Ok(l) => {
                    // Lue dans le navigateur au clic, jamais pendant le rendu serveur.
                    let origine = window().location().origin().unwrap_or_default();
                    lien.set(Some(adresse_maitre(&origine, &l.jeton)));
                }
                Err(_) => erreur.set(Some("Le lien n'a pas pu être ouvert.".to_string())),
            }
        });
    };
    view! {
        <details>
            <summary>"Ouvrir un lien pour le maître d'apprentissage"</summary>
            {if aucun {
                view! { <p>"Déclarez d'abord le maître d'apprentissage."</p> }.into_any()
            } else {
                view! {
                    <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                        <Selection id=format!("li-p-{contrat}") libelle="Maître d'apprentissage" valeur=personne options=options.get_value()/>
                        <ChampTexte id=format!("li-j-{contrat}") libelle="Valable (jours)" valeur=jours inputmode="numeric" requis=true/>
                        {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                        <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true>"Ouvrir le lien"</Bouton></div>
                    </form>
                }.into_any()
            }}
            {move || lien.get().map(|l| view! {
                <Alerte niveau=Niveau::Avertissement titre="Lien à transmettre maintenant">
                    <p>"Ce lien ne sera plus affiché. Copiez son adresse et envoyez-la au maître d'apprentissage : sans compte, il y lit l'assiduité, les visites, les entretiens et le livret de cet apprenti, et peut les confirmer, signer et compléter."</p>
                    <p><input class="edtd-lien" type="text" readonly=true aria-label="Lien du maître d'apprentissage" prop:value=l/></p>
                </Alerte>
            })}
        </details>
    }
}

/// Adresse complète, à envoyer telle quelle, de la page publique du maître d'apprentissage.
fn adresse_maitre(origine: &str, jeton: &str) -> String {
    format!("{origine}/web/maitre-apprentissage/{jeton}")
}

#[component]
fn Calendrier() -> impl IntoView {
    let options =
        LocalResource::new(|| async { session::client().apprentissage_options_alternance().await });
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let id = RwSignal::new(String::new());
    let taux = RwSignal::new(None::<String>);
    let erreur = RwSignal::new(None::<String>);
    let publier = move |_| {
        let Ok(c) = Uuid::parse_str(&id.get_untracked()) else {
            return erreur.set(Some("Choisissez un calendrier.".to_string()));
        };
        erreur.set(None);
        ecr.lancer(async move {
            session::client()
                .apprentissage_publier_calendrier(c)
                .await?;
            Ok("Calendrier publié : l'appel et les attentes de présence le suivent.".to_string())
        });
    };
    let voir_taux = move |_| {
        let Ok(c) = Uuid::parse_str(&id.get_untracked()) else {
            return erreur.set(Some("Choisissez un calendrier.".to_string()));
        };
        erreur.set(None);
        leptos::task::spawn_local(async move {
            taux.set(Some(
                match session::client().apprentissage_taux_centre(c, None).await {
                    Ok(t) => format!(
                        "{} jour(s) en centre sur {} ({:.1} %){}",
                        t.jours_centre,
                        t.jours_total,
                        t.pourcent,
                        if t.sous_le_seuil {
                            " : sous le seuil attendu"
                        } else {
                            ""
                        }
                    ),
                    Err(_) => "Taux indisponible.".to_string(),
                },
            ));
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="ct-cal">
            <h2 id="ct-cal" class="vs-section-titre">"Calendrier d'alternance"</h2>
            <p>"Un calendrier se publie une fois : une correction crée une nouvelle version. "<a href="/web/apprentissage/calendrier">"Créer, modifier ou ajouter une exception"</a>"."</p>
            {move || match options.get() {
                Some(Ok(o)) => view! { <Selection id="cal-id" libelle="Calendrier" valeur=id options=options_calendriers(&o)/> }.into_any(),
                _ => ().into_any(),
            }}
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(publier)>"Publier"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(voir_taux)>"Voir le taux en centre"</Bouton>
            </div>
            {move || taux.get().map(|t| view! { <p role="status">{t}</p> })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_et_essai() {
        assert_eq!(libelle_etape("depot"), "Dépôt (numéro obligatoire)");
        assert_eq!(libelle_etape("autre"), "Début d'exécution");
        assert_eq!(
            texte_essai(10, 35, false),
            "Essai en cours : 10 jour(s) comptés, 35 restant(s)."
        );
        assert!(texte_essai(45, 0, true).starts_with("Essai terminé"));
        assert!(texte_resync(0).contains("aucun écart relevé"));
        assert!(texte_resync(1).contains("1 écart relevé"));
        assert!(texte_resync(3).contains("3 écarts relevés"));
    }
}
