//! Service dû, états de service et rémunération indicative des missions (PRS-130 à PRS-132), plus le dossier d'un
//! contrôle (PRS-126) : `/web/personnels/service-du`. Droit `personnels.service_du.gerer` ; le serveur calcule.

use ent_types::personnels_prevision::{
    ComposanteServiceDto, MissionRemunereeDto, ServiceDuBody, ServiceDuDto, COMPOSANTES_SERVICE,
    REMUNERATIONS_MISSION, UNITES_REMUNERATION,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Taille,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    a_envoyer, corps_remuneration, options, phrase_composante, phrase_etat, phrase_remuneration,
    phrase_service, statut_etat,
};
use super::signer;
use crate::modules::preparation_annee::modele::{lire_heures, saisie_heures};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageServicesDus() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Service des enseignants"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Service des enseignants".to_string()
            sous_titre="Obligations, décharges, écarts, états à signer et nature de rémunération des missions. Jamais de montant.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !(droits.get().personnel && moteur.get().peut_gerer_service_du()) => {
                view! { <AccesRefuse message="Cette page est réservée à la direction et au secrétariat."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Annees/> }.into_any(),
        }}
    }
}

#[component]
fn Annees() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    let choisie = RwSignal::new(String::new());
    let moteur = use_droits_moteur();
    view! {
        {move || match annees.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                if choisie.with_untracked(String::is_empty) {
                    let a = l.iter().find(|a| a.courante).or(l.first());
                    choisie.set(a.map(|a| a.id.to_string()).unwrap_or_default());
                }
                let choix = l.into_iter().map(|a| (a.id.to_string(), a.libelle)).collect::<Vec<_>>();
                view! {
                    <div class="vis-formulaire"><Selection id="sdu-annee" libelle="Année" valeur=choisie options=choix/></div>
                }.into_any()
            }
        }}
        {move || Uuid::parse_str(&choisie.get()).ok().map(|annee| view! {
            <Services annee=annee/>
            <Missions annee=annee/>
        })}
        {move || moteur.get().peut_gerer_personnels().then(|| view! { <Controle/> })}
    }
}

#[component]
fn Services(annee: Uuid) -> impl IntoView {
    let s = LocalResource::new(move || async move { session::client().services_dus(annee).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| s.refetch()));
    view! {
        <section class="rva-section" aria-labelledby="sdu-services">
            <h2 id="sdu-services" class="vs-section-titre">"Service de chacun"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match s.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des services…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| s.refetch())/> }.into_any(),
                Some(Ok(d)) if d.agents.is_empty() => view! { <EtatVide titre="Aucun service" message="Aucun enseignant n'a de cours cette année-là."/> }.into_any(),
                Some(Ok(d)) => view! {
                    <ul class="rva-lignes">
                        {d.agents.into_iter().map(|a| view! { <Agent annee=annee a=a ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Agent(annee: Uuid, a: ServiceDuDto, ecriture: Ecriture) -> impl IntoView {
    let agent = a.agent_id;
    let nom = a.agent.clone();
    let (phrase, ton) = phrase_service(&a);
    let envoyer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let e = session::client()
                .etat_service_preparer(annee, agent)
                .await?;
            Ok(format!(
                "État de service, version {}, envoyé à signer.",
                e.version
            ))
        });
    });
    let envoyable = a_envoyer(&a);
    let detail = a
        .composantes
        .iter()
        .map(phrase_composante)
        .collect::<Vec<_>>();
    let etat = a.etat.clone();
    view! {
        <li class="rva-ligne">
            <div class="rva-ligne__tete">
                <strong>{nom.clone()}</strong>
                <Badge libelle=phrase ton=ton/>
            </div>
            {(!detail.is_empty()).then(|| view! {
                <ul class="rva-constats">{detail.into_iter().map(|d| view! { <li>{d}</li> }).collect_view()}</ul>
            })}
            {etat.map(|e| {
                let id = e.id;
                let (libelle, ton) = statut_etat(&e.statut);
                let contresigner = e.statut == "a_contresigner";
                let emis = e.document_id.is_some();
                view! {
                    <div class="rva-ligne__tete">
                        <span>{format!("État de service, {}", phrase_etat(&e).to_lowercase())}</span>
                        <Badge libelle=libelle ton=ton/>
                    </div>
                    {e.reserves.map(|r| view! { <p class="vis-texte">{format!("Réserve de l'enseignant : {r}")}</p> })}
                    <div class="rva-ligne__actions">
                        {emis.then(|| view! {
                            <a class="ui-btn ui-btn--secondaire" target="_blank" rel="noopener" href=format!("/web/api/mon-service/etats/{id}/pdf")>"Lire le document (nouvel onglet)"</a>
                        })}
                        {contresigner.then(|| view! {
                            <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                on_click=Callback::new(move |_| signer(id, ecriture))>"Contresigner avec ma passkey"</Bouton>
                        })}
                    </div>
                }
            })}
            <div class="rva-ligne__actions">
                {envoyable.then(|| view! {
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                        libelle_accessible=format!("Envoyer l'état de service de {nom}") on_click=envoyer>"Envoyer l'état à signer"</Bouton>
                })}
            </div>
            <Formulaire annee=annee a=a ecriture=ecriture/>
        </li>
    }
}

#[derive(Clone, Copy)]
struct Composante {
    cle: usize,
    nature: RwSignal<String>,
    libelle: RwSignal<String>,
    heures: RwSignal<String>,
}

impl Composante {
    fn de(cle: usize, c: Option<&ComposanteServiceDto>) -> Self {
        Self {
            cle,
            nature: RwSignal::new(c.map_or("decharge".into(), |c| c.nature.clone())),
            libelle: RwSignal::new(c.map(|c| c.libelle.clone()).unwrap_or_default()),
            heures: RwSignal::new(saisie_heures(c.map(|c| c.heures))),
        }
    }
}

#[component]
fn Formulaire(annee: Uuid, a: ServiceDuDto, ecriture: Ecriture) -> impl IntoView {
    let agent = a.agent_id;
    let obligation = RwSignal::new(saisie_heures(a.obligation_hebdo));
    let lignes = RwSignal::new(
        a.composantes
            .iter()
            .enumerate()
            .map(|(i, c)| Composante::de(i, Some(c)))
            .collect::<Vec<_>>(),
    );
    let enregistrer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let lire = |s: RwSignal<String>, manque: &str| {
                lire_heures(&s.get_untracked())
                    .map_err(|m| ApiError::Invalide(m.into()))?
                    .ok_or_else(|| ApiError::Invalide(manque.into()))
            };
            let composantes = lignes
                .get_untracked()
                .into_iter()
                .map(|c| {
                    Ok(ComposanteServiceDto {
                        nature: c.nature.get_untracked(),
                        libelle: c.libelle.get_untracked(),
                        heures: lire(c.heures, "indiquez les heures de chaque ligne")?,
                    })
                })
                .collect::<Result<Vec<_>, ApiError>>()?;
            let b = ServiceDuBody {
                obligation_hebdo: lire(obligation, "indiquez l'obligation hebdomadaire")?,
                composantes,
            };
            session::client()
                .service_du_modifier(annee, agent, &b)
                .await?;
            Ok("Service enregistré.".to_string())
        });
    });
    view! {
        <details class="vis-ouvrir">
            <summary>"Modifier l'obligation et les décharges"</summary>
            <div class="vis-formulaire">
                <ChampTexte id=format!("sdu-o-{agent}") libelle="Obligation hebdomadaire, en heures" valeur=obligation inputmode="decimal" requis=true/>
            </div>
            <For each=move || lignes.get() key=|c| c.cle children=move |c| view! {
                <div class="vis-formulaire">
                    <Selection id=format!("sdu-n-{agent}-{}", c.cle) libelle="Nature" valeur=c.nature options=options(COMPOSANTES_SERVICE)/>
                    <ChampTexte id=format!("sdu-l-{agent}-{}", c.cle) libelle="Motif" valeur=c.libelle requis=true/>
                    <ChampTexte id=format!("sdu-h-{agent}-{}", c.cle) libelle="Heures" valeur=c.heures inputmode="decimal" requis=true/>
                    <Bouton variante=Variante::Discret taille=Taille::Compacte
                        on_click=Callback::new(move |_| lignes.update(|l| l.retain(|x| x.cle != c.cle)))>"Retirer cette ligne"</Bouton>
                </div>
            }/>
            <div class="rva-actions">
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                    on_click=Callback::new(move |_| lignes.update(|l| { let n = l.iter().map(|c| c.cle + 1).max().unwrap_or(0); l.push(Composante::de(n, None)) }))>"Ajouter une décharge ou une pondération"</Bouton>
                <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn Missions(annee: Uuid) -> impl IntoView {
    let m =
        LocalResource::new(
            move || async move { session::client().missions_remunerees(annee).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| m.refetch()));
    view! {
        <section class="rva-section" aria-labelledby="sdu-missions">
            <h2 id="sdu-missions" class="vs-section-titre">"Rémunération des missions"</h2>
            <p class="texte-attenue">"À titre indicatif, pour la paie ou l'agent comptable : une nature et un volume, jamais un montant."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match m.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des missions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| m.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune mission" message="Aucune mission ne court cette année-là."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <div class="rva-actions">
                        <a class="ui-btn ui-btn--secondaire" download="missions-remunerees.csv"
                            href=format!("/web/api/personnels/exports/missions-remunerees?annee_id={annee}")>"Télécharger l'état des missions rémunérées"</a>
                    </div>
                    <ul class="rva-lignes">
                        {l.into_iter().map(|m| view! { <Mission m=m ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Mission(m: MissionRemunereeDto, ecriture: Ecriture) -> impl IntoView {
    let id = m.mission_id;
    let phrase = phrase_remuneration(&m);
    let nature = RwSignal::new(m.nature.clone().unwrap_or_default());
    let volume = RwSignal::new(saisie_heures(m.volume));
    let unite = RwSignal::new(m.unite.clone().unwrap_or_else(|| "heures".into()));
    let natures: Vec<(String, String)> = std::iter::once((String::new(), "À préciser".to_string()))
        .chain(options(REMUNERATIONS_MISSION))
        .collect();
    let enregistrer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let b = corps_remuneration(
                &nature.get_untracked(),
                &volume.get_untracked(),
                &unite.get_untracked(),
            )
            .map_err(|m| ApiError::Invalide(m.into()))?;
            session::client().mission_remuneration(id, &b).await?;
            Ok("Nature de rémunération enregistrée.".to_string())
        });
    });
    view! {
        <li class="rva-ligne">
            <strong>{format!("{}, {}", m.agent, m.mission)}</strong>
            <p class="texte-attenue">{phrase}</p>
            <details class="vis-ouvrir">
                <summary>"Modifier"</summary>
                <div class="vis-formulaire">
                    <Selection id=format!("sdu-mn-{id}") libelle="Nature" valeur=nature options=natures/>
                    <ChampTexte id=format!("sdu-mv-{id}") libelle="Volume" valeur=volume inputmode="decimal"/>
                    <Selection id=format!("sdu-mu-{id}") libelle="Unité" valeur=unite options=options(UNITES_REMUNERATION)/>
                </div>
                <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
            </details>
        </li>
    }
}

/// PRS-126 : les pièces à remettre lors d'un contrôle ou d'une inspection. Chaque téléchargement est noté.
#[component]
fn Controle() -> impl IntoView {
    let pieces = [
        ("personnels", "Personnels, fonctions et titres"),
        ("structure", "Classes et effectifs"),
        ("emplois_du_temps", "Emplois du temps"),
    ];
    view! {
        <section class="rva-section" aria-labelledby="sdu-controle">
            <h2 id="sdu-controle" class="vs-section-titre">"Dossier d'un contrôle ou d'une inspection"</h2>
            <p class="texte-attenue">"Aucune coordonnée personnelle, aucun nom d'élève. Chaque téléchargement est noté au journal."</p>
            <div class="rva-actions">
                {pieces.map(|(code, libelle)| view! {
                    <a class="ui-btn ui-btn--secondaire" download=format!("{code}.csv")
                        href=format!("/web/api/personnels/exports/controle/{code}")>{libelle}</a>
                }).collect_view()}
            </div>
        </section>
    }
}
