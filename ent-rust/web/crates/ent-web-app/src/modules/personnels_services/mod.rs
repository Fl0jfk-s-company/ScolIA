//! Services d'enseignement (socle 6, lot P3, écrans des PRS-40 à PRS-49 et PRS-54) : `/web/personnels/services`
//! (répartition de l'établissement : qui assure quel cours, vacants, heures attribuées contre heures dues, créneaux
//! sans service) et `/web/mes-services` (les services de l'agent connecté). Tout le personnel lit ; créer, modifier,
//! clore, nommer un suppléant, corriger ou remplacer un agent exige `services.gerer`. Le serveur reste l'autorité
//! (droits, cloisonnement, suppléance, unicité) et ses alertes sont affichées telles quelles, jamais bloquantes.

mod dialogues;
pub mod modele;
mod remplacement;

use ent_types::personnels_services::{
    CouvertureAgentDto, CreneauSansServiceDto, InterventionDto, MesServicesDto, RepartitionDto,
    ServiceDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Statistique, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, heure_courte};
use dialogues::{
    charger_referentiels, Choix, DialogueClore, DialogueCorriger, DialogueCreation, DialogueHeures,
    DialogueIntervenant, DialogueSuppleant, DialogueTerminer, Fenetres,
};
use modele::{
    accepte_intervenants, annee_de_creation, heures_option, intitule, jour_semaine, libelle_alerte,
    libelle_etat, libelle_modalite, periode, peut_annuler, peut_clore, peut_corriger, peut_ouvrir,
    peut_terminer, phrase_couverture, phrase_intervention, ton_alerte, ton_couverture, ton_etat,
    tuiles, Tuile, ETATS,
};
use remplacement::RemplacerAgent;

/// Classes et groupes de l'année affichée : (identifiant, code), pour nommer la cible d'un service.
#[derive(Clone, Debug, Default)]
struct Cibles {
    classes: Vec<(Uuid, String)>,
    groupes: Vec<(Uuid, String)>,
}

impl Cibles {
    /// Liste unique pour la création : `classe:<id>` / `groupe:<id>`.
    fn options(&self) -> Vec<(String, String)> {
        let classes = self
            .classes
            .iter()
            .map(|(i, c)| (format!("classe:{i}"), format!("Classe {c}")));
        let groupes = self
            .groupes
            .iter()
            .map(|(i, c)| (format!("groupe:{i}"), format!("Groupe {c}")));
        classes.chain(groupes).collect()
    }
}

/// Les libellés de cible sont un confort : un refus ou une panne n'empêche pas d'afficher les services.
async fn charger_cibles(annee: Option<Uuid>) -> Cibles {
    let client = session::client();
    let jour = aujourdhui();
    let classes = match annee {
        Some(a) => client.classes_annee(a, jour).await,
        None => client.classes(jour).await,
    }
    .map(|l| l.into_iter().map(|c| (c.id, c.code)).collect())
    .unwrap_or_default();
    let groupes = client
        .groupes_structure(annee, "", false)
        .await
        .map(|l| l.into_iter().map(|g| (g.id, g.code)).collect())
        .unwrap_or_default();
    Cibles { classes, groupes }
}

fn lire_annee(valeur: &str) -> Option<Uuid> {
    Uuid::parse_str(valeur).ok()
}

#[component]
pub fn PageServices() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Services d'enseignement"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Services d'enseignement".to_string()
            sous_titre="Qui assure quel cours, quels services sont vacants, et combien d'heures chacun porte.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Services/> }.into_any(),
        }}
    }
}

#[component]
fn Services() -> impl IntoView {
    let moteur = use_droits_moteur();
    let gerer = Signal::derive(move || moteur.get().peut_gerer_services());
    let version = RwSignal::new(0u32);
    let annee = RwSignal::new(String::new());
    let etat = RwSignal::new(String::new());
    let vacants = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let fenetres = Fenetres::nouvelles();

    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        let a = lire_annee(&annee.get());
        let e = etat.get();
        let v = vacants.get();
        async move {
            let rep = session::client().repartition_services(a, &e, v).await?;
            let cibles = charger_cibles(a).await;
            Ok::<_, ApiError>((rep, cibles))
        }
    });
    let sans_service = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().creneaux_sans_service().await }
    });
    let refs = LocalResource::new(|| async { charger_referentiels().await });

    let options_annees = move || {
        let mut v = vec![(String::new(), "Année courante".to_string())];
        if let Some(Ok(l)) = annees.get() {
            v.extend(
                l.iter()
                    .filter(|a| !a.courante)
                    .map(|a| (a.id.to_string(), a.libelle.clone())),
            );
        }
        v
    };
    let options_etats: Vec<(String, String)> = ETATS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let ouvert_creation = RwSignal::new(false);
    let annee_creation = Signal::derive(move || {
        let l = annees.get().and_then(Result::ok).unwrap_or_default();
        annee_de_creation(&annee.get(), &l)
    });
    let confirmer_annuler = Callback::new(move |_| {
        if let Some(c) = fenetres.annuler.cible.get_untracked() {
            ecriture.lancer(async move {
                session::client().annuler_service_personnel(c.id).await?;
                Ok("Service annulé.".to_string())
            });
        }
    });
    let confirmer_ouvrir = Callback::new(move |_| {
        if let Some(c) = fenetres.ouvrir.cible.get_untracked() {
            ecriture.lancer(async move {
                session::client().ouvrir_service_personnel(c.id).await?;
                Ok("Service ouvert : ses titulaires prévus deviennent visibles.".to_string())
            });
        }
    });
    let msg_annuler = Signal::derive(move || {
        fenetres
            .annuler
            .cible
            .get()
            .map(|c| format!("Annuler le service « {} » ? Le serveur refuse l'annulation d'un service qui porte déjà une évaluation, un créneau ou une séance : dans ce cas, clôturez-le.", c.titre))
            .unwrap_or_default()
    });
    let msg_ouvrir = Signal::derive(move || {
        fenetres
            .ouvrir
            .cible
            .get()
            .map(|c| format!("Ouvrir le service « {} » ?", c.titre))
            .unwrap_or_default()
    });

    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="srv-section" aria-labelledby="srv-filtres">
            <h2 id="srv-filtres" class="vs-section-titre">"Répartition"</h2>
            <div class="srv-filtres">
                {move || view! { <Selection id="srv-annee" libelle="Année" valeur=annee options=options_annees()/> }}
                <Selection id="srv-etat" libelle="État" valeur=etat options=options_etats.clone()/>
                <Case id="srv-vacants" libelle="Seulement les services vacants" coche=vacants/>
            </div>
            {move || gerer.get().then(|| view! {
                <div class="srv-actions">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert_creation.set(true))>"Créer un service"</Bouton>
                </div>
            })}
        </section>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de la répartition…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok((rep, cibles))) => view! { <Repartition rep=rep cibles=cibles gerer=gerer.get() fenetres=fenetres/> }.into_any(),
        }}
        {move || gerer.get().then(|| view! {
            <RemplacerAgent refs=refs ecriture=ecriture/>
        })}
        <section class="srv-section" aria-labelledby="srv-sans-service">
            <h2 id="srv-sans-service" class="vs-section-titre">"Créneaux d'emploi du temps sans service"</h2>
            {move || match sans_service.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des créneaux…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| sans_service.refetch())/> }.into_any(),
                Some(Ok(l)) => view! { <CreneauxSansService creneaux=l/> }.into_any(),
            }}
        </section>
        {move || gerer.get().then(|| {
            let cibles = match donnees.get() {
                Some(Ok((_, c))) => c.options(),
                _ => Vec::new(),
            };
            view! {
                <DialogueCreation ouvert=ouvert_creation annee=annee_creation cibles=cibles refs=refs ecriture=ecriture/>
                <DialogueIntervenant fenetre=fenetres.intervenant refs=refs ecriture=ecriture/>
                <DialogueSuppleant fenetre=fenetres.suppleant refs=refs ecriture=ecriture/>
                <DialogueClore fenetre=fenetres.clore ecriture=ecriture/>
                <DialogueHeures fenetre=fenetres.heures ecriture=ecriture/>
                <DialogueTerminer fenetre=fenetres.terminer ecriture=ecriture/>
                <DialogueCorriger fenetre=fenetres.corriger ecriture=ecriture/>
                <ConfirmationDetaillee
                    ouvert=fenetres.annuler.ouvert
                    id="srv-annuler"
                    titre="Annuler le service"
                    message=msg_annuler
                    libelle_confirmer="Annuler le service"
                    danger=true
                    on_confirmer=confirmer_annuler
                />
                <ConfirmationDetaillee
                    ouvert=fenetres.ouvrir.ouvert
                    id="srv-ouvrir"
                    titre="Ouvrir le service"
                    message=msg_ouvrir
                    libelle_confirmer="Ouvrir le service"
                    on_confirmer=confirmer_ouvrir
                />
            }
        })}
    }
}

fn vue_tuiles(tuiles: Vec<Tuile>) -> impl IntoView {
    view! {
        <ul class="srv-tuiles">
            {tuiles.into_iter().map(|t| view! {
                <li class="srv-tuile">
                    <Statistique libelle=t.libelle valeur=Signal::derive(move || t.valeur.clone()) ton=t.ton/>
                </li>
            }).collect_view()}
        </ul>
    }
}

#[component]
fn Repartition(
    rep: RepartitionDto,
    cibles: Cibles,
    gerer: bool,
    fenetres: Fenetres,
) -> impl IntoView {
    let t = tuiles(&rep);
    let le = rep.le.format("%d/%m/%Y").to_string();
    let services = rep.services;
    let vide = services.is_empty();
    view! {
        <section class="srv-section" aria-labelledby="srv-liste">
            <h2 id="srv-liste" class="vs-section-titre">{format!("Services au {le}")}</h2>
            {vue_tuiles(t)}
            {if vide {
                view! { <EtatVide titre="Aucun service" message="Aucun service ne correspond à ces filtres."/> }.into_any()
            } else {
                view! { <ListeServices services=services cibles=cibles gerer=gerer fenetres=fenetres/> }.into_any()
            }}
        </section>
        <section class="srv-section" aria-labelledby="srv-couverture">
            <h2 id="srv-couverture" class="vs-section-titre">"Heures par agent"</h2>
            <Couverture agents=rep.agents/>
        </section>
    }
}

#[component]
fn Couverture(agents: Vec<CouvertureAgentDto>) -> impl IntoView {
    if agents.is_empty() {
        return view! { <EtatVide titre="Aucun agent" message="Aucun agent n'intervient sur ces services."/> }.into_any();
    }
    view! {
        <ul class="srv-lignes">
            {agents.into_iter().map(|a| {
                let ton = ton_couverture(&a);
                let phrase = phrase_couverture(&a);
                let n = a.services;
                view! {
                    <li class="srv-ligne">
                        <strong>{a.agent}</strong>
                        <Badge libelle=phrase ton=ton/>
                        <span class="texte-attenue">{format!("{n} service{}", if n > 1 { "s" } else { "" })}</span>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
    .into_any()
}

#[component]
fn CreneauxSansService(creneaux: Vec<CreneauSansServiceDto>) -> impl IntoView {
    if creneaux.is_empty() {
        return view! { <EtatVide titre="Tout est couvert" message="Chaque créneau de l'emploi du temps a son service."/> }.into_any();
    }
    view! {
        <ul class="srv-lignes">
            {creneaux.into_iter().map(|c| view! {
                <li class="srv-ligne">
                    <strong>{format!("{} — {}", c.classe, c.matiere_libelle)}</strong>
                    <span>{format!("{} {}–{}", jour_semaine(c.jour_semaine), heure_courte(&c.heure_debut), heure_courte(&c.heure_fin))}</span>
                </li>
            }).collect_view()}
        </ul>
    }
    .into_any()
}

fn choix_service(s: &ServiceDto, cibles: &Cibles) -> Choix {
    Choix {
        id: s.id,
        titre: intitule(s, &cibles.classes, &cibles.groupes),
        heures: s.heures_hebdo,
    }
}

fn choix_intervention(i: &InterventionDto, titre_service: &str) -> Choix {
    Choix {
        id: i.id,
        titre: format!("{titre_service} — {}", phrase_intervention(i)),
        heures: i.heures_hebdo,
    }
}

#[component]
fn ListeServices(
    services: Vec<ServiceDto>,
    cibles: Cibles,
    gerer: bool,
    fenetres: Fenetres,
) -> impl IntoView {
    view! {
        <ul class="srv-liste">
            {services.into_iter().map(|s| carte_service(s, &cibles, gerer, fenetres)).collect_view()}
        </ul>
    }
}

fn carte_service(s: ServiceDto, cibles: &Cibles, gerer: bool, fenetres: Fenetres) -> impl IntoView {
    let titre = intitule(&s, &cibles.classes, &cibles.groupes);
    let heures = format!(
        "{} par semaine — {}",
        heures_option(s.heures_hebdo),
        periode(s.du, s.au)
    );
    let choix = choix_service(&s, cibles);
    let (c1, c2, c3, c4, c5, c6) = (
        choix.clone(),
        choix.clone(),
        choix.clone(),
        choix.clone(),
        choix.clone(),
        choix,
    );
    let ouvert = s.etat == "ouvert" || s.etat == "prevu";
    let modifiable = gerer && ouvert;
    let a_intervenants = gerer && accepte_intervenants(&s);
    let clore = gerer && peut_clore(&s);
    let ouvrir = gerer && peut_ouvrir(&s);
    let annuler = gerer && peut_annuler(&s);
    let interventions: Vec<_> = s
        .intervenants
        .iter()
        .map(|i| ligne_intervention(i, &titre, gerer, fenetres))
        .collect();
    let sans_intervenant = s.intervenants.is_empty();
    view! {
        <li class="srv-carte">
            <div class="srv-carte__tete">
                <strong>{titre.clone()}</strong>
                <Badge libelle=libelle_etat(&s.etat) ton=ton_etat(&s.etat)/>
                <Badge libelle=libelle_modalite(&s.modalite) ton=TonEtat::Neutre/>
                {s.vacant.then(|| view! { <Badge libelle="Vacant" ton=TonEtat::Avertissement/> })}
                {s.code.clone().map(|c| view! { <span class="texte-attenue">{format!("Code {c}")}</span> })}
            </div>
            <p class="texte-attenue">{heures}</p>
            {(!s.alertes.is_empty()).then(|| view! {
                <ul class="srv-alertes">
                    {s.alertes.iter().map(|a| view! {
                        <li><Badge libelle=libelle_alerte(&a.code) ton=ton_alerte(&a.code)/></li>
                    }).collect_view()}
                </ul>
            })}
            {if sans_intervenant {
                view! { <p class="texte-attenue">"Aucun intervenant."</p> }.into_any()
            } else {
                view! { <ul class="srv-intervenants">{interventions}</ul> }.into_any()
            }}
            {(a_intervenants || modifiable || clore || ouvrir || annuler).then(|| view! {
                <div class="srv-actions">
                    {a_intervenants.then(|| view! {
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| fenetres.intervenant.ouvrir(c1.clone()))>"Ajouter un intervenant"</Bouton>
                    })}
                    {a_intervenants.then(|| view! {
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| fenetres.suppleant.ouvrir(c2.clone()))>"Nommer un suppléant"</Bouton>
                    })}
                    {modifiable.then(|| view! {
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| fenetres.heures.ouvrir(c3.clone()))>"Modifier les heures"</Bouton>
                    })}
                    {ouvrir.then(|| view! {
                        <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| fenetres.ouvrir.ouvrir(c4.clone()))>"Ouvrir"</Bouton>
                    })}
                    {clore.then(|| view! {
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| fenetres.clore.ouvrir(c5.clone()))>"Clore"</Bouton>
                    })}
                    {annuler.then(|| view! {
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| fenetres.annuler.ouvrir(c6.clone()))>"Annuler le service"</Bouton>
                    })}
                </div>
            })}
        </li>
    }
}

fn ligne_intervention(
    i: &InterventionDto,
    titre_service: &str,
    gerer: bool,
    fenetres: Fenetres,
) -> impl IntoView {
    let phrase = phrase_intervention(i);
    let choix = choix_intervention(i, titre_service);
    let choix_corriger = choix.clone();
    let terminer = gerer && peut_terminer(i);
    let corriger = gerer && peut_corriger(i);
    let classe = if i.annulee {
        "srv-intervention srv-intervention--annulee"
    } else {
        "srv-intervention"
    };
    view! {
        <li class=classe>
            <span>{phrase}</span>
            {terminer.then(|| view! {
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| fenetres.terminer.ouvrir(choix.clone()))>"Terminer"</Bouton>
            })}
            {corriger.then(|| view! {
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| fenetres.corriger.ouvrir(choix_corriger.clone()))>"Saisie par erreur"</Bouton>
            })}
        </li>
    }
}

/// « Mes services » : les services de l'agent connecté, sans aucune écriture.
#[component]
pub fn PageMesServices() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Mes services"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Mes services".to_string()
            sous_titre="Les cours que vous assurez, vos heures et ce qui demande votre attention.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! { <MesServices/> }.into_any(),
        }}
    }
}

#[component]
fn MesServices() -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let m = session::client().mes_services_personnel().await?;
        let cibles = charger_cibles(None).await;
        Ok::<_, ApiError>((m, cibles))
    });
    view! {
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de vos services…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok((m, cibles))) => view! { <ContenuMesServices m=m cibles=cibles/> }.into_any(),
        }}
    }
}

#[component]
fn ContenuMesServices(m: MesServicesDto, cibles: Cibles) -> impl IntoView {
    let couverture = CouvertureAgentDto {
        agent_id: m.agent_id.unwrap_or_default(),
        agent: String::new(),
        heures_attribuees: m.heures_attribuees,
        heures_dues: m.heures_dues,
        services: m.services.len() as i64,
    };
    let ton = ton_couverture(&couverture);
    let phrase = phrase_couverture(&couverture);
    let sans_agent = m.agent_id.is_none();
    let fenetres = Fenetres::nouvelles();
    let vide = m.services.is_empty();
    view! {
        {sans_agent.then(|| view! {
            <Alerte niveau=Niveau::Info titre="Aucune fiche d'agent n'est rattachée à votre compte.">
                <p>"Le secrétariat peut rattacher votre compte à votre fiche d'agent."</p>
            </Alerte>
        })}
        <section class="srv-section" aria-labelledby="srv-mes-heures">
            <h2 id="srv-mes-heures" class="vs-section-titre">{format!("Au {}", m.le.format("%d/%m/%Y"))}</h2>
            <p><Badge libelle=phrase ton=ton/></p>
            {(!m.alertes.is_empty()).then(|| view! {
                <ul class="srv-alertes">
                    {m.alertes.iter().map(|a| view! {
                        <li><Badge libelle=libelle_alerte(&a.code) ton=ton_alerte(&a.code)/></li>
                    }).collect_view()}
                </ul>
            })}
        </section>
        <section class="srv-section" aria-labelledby="srv-mes-services">
            <h2 id="srv-mes-services" class="vs-section-titre">"Mes services"</h2>
            {if vide {
                view! { <EtatVide titre="Aucun service" message="Aucun service ne vous est attribué à cette date."/> }.into_any()
            } else {
                view! { <ListeServices services=m.services cibles=cibles gerer=false fenetres=fenetres/> }.into_any()
            }}
        </section>
    }
}
