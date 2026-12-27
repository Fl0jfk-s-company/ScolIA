//! **Situations sanitaires** (socle 34, lots S6 et S8) : `/web/sante/crises`. Déclarer une situation, suivre les cas,
//! produire la liste de contacts demandée par l'ARS, enregistrer les évictions et le statut vaccinal d'admission.
//! La direction lit des nombres, le cercle de soins des noms : le serveur décide.

pub mod modele;

use ent_web_api::{CriseSanitaire, EvictionSaisie};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;
use modele::*;

#[component]
pub fn PageCrisesSante() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Situations sanitaires"/>
        <EnTetePage
            surtitre="Santé".to_string()
            titre="Situations sanitaires et évictions".to_string()
            sous_titre="Crises, cas, évictions et vaccinations d'admission. Chaque lecture est tracée.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Crises ecriture=ecriture version=version/>
        <Evictions ecriture=ecriture version=version/>
        <Vaccinations ecriture=ecriture version=version/>
    }
}

// ── Crises ────────────────────────────────────────────────────────────────────────────────────

#[component]
fn Crises(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().sante_crises().await }
    });
    let nature = RwSignal::new("epidemie".to_string());
    let ouverte = RwSignal::new(None::<Uuid>);
    view! {
        <section aria-labelledby="crises">
            <h3 id="crises" class="vs-section-titre">"Situations"</h3>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des situations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    {l.is_empty().then(|| view! { <EtatVide titre="Aucune situation" message="Aucune situation sanitaire déclarée."/> })}
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|c| view! { <LigneCrise c=c ouverte=ouverte ecriture=ecriture version=version/> }).collect_view()}
                    </ul>
                    <div class="dis-ligne">
                        <Selection id="crise-nature" libelle="Nature" valeur=nature options={options(&NATURES)}/>
                    </div>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                        let n = nature.get_untracked();
                        ecriture.lancer(async move { session::client().sante_crise_ouvrir(&n).await.map(|_| "Situation déclarée.".to_string()) });
                    })>"Déclarer une situation"</Bouton>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneCrise(
    c: CriseSanitaire,
    ouverte: RwSignal<Option<Uuid>>,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let id = c.id;
    let close = c.close_le.is_some();
    let bilan = c
        .bilan_cas
        .map(|n| format!(" · {n} cas, dont {} grave(s)", c.bilan_graves.unwrap_or(0)))
        .unwrap_or_default();
    view! {
        <li class="voy-ligne">
            <span>{format!("{} depuis le {}{bilan}", libelle(&NATURES, &c.nature), date_longue(c.debut))}</span>
            {close.then(|| view! { <Badge libelle="Close" ton=TonEtat::Neutre/> })}
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouverte.update(|o| *o = if *o == Some(id) { None } else { Some(id) }))>"Suivre"</Bouton>
            {move || (ouverte.get() == Some(id)).then(|| view! { <Suivi id=id close=close ecriture=ecriture version=version/> })}
        </li>
    }
}

#[component]
fn Suivi(id: Uuid, close: bool, ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let decompte = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().sante_crise_decompte(id).await }
    });
    let niveau = RwSignal::new("leger".to_string());
    let index = RwSignal::new(false);
    let reference = RwSignal::new(String::new());
    let contacts = RwSignal::new(None::<String>);
    let risque = RwSignal::new(None::<Vec<String>>);
    let confirmer = RwSignal::new(false);
    let lire_risque = move |_| {
        leptos::task::spawn_local(async move {
            match session::client().sante_crise_a_risque(id).await {
                Ok(l) => {
                    risque.try_set(Some(
                        l.into_iter()
                            .map(|e| format!("{} {} : {}", e.prenom, e.nom, e.libelle))
                            .collect(),
                    ));
                }
                Err(e) => {
                    ecriture.erreur.try_set(Some(e.to_string()));
                }
            }
        });
    };
    view! {
        {move || match decompte.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement du décompte…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| decompte.refetch())/> }.into_any(),
            Some(Ok(d)) => view! {
                <p>{format!("{} cas : {} léger(s), {} modéré(s), {} grave(s) ; {} guéri(s) ; {} éviction(s) en cours.", d.cas, d.legers, d.moderes, d.graves, d.gueris, d.evictions_ouvertes)}</p>
                {d.liste.map(|l| view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|c| {
                            let cas = c.id;
                            view! {
                                <li class="voy-ligne">
                                    <span>{format!("{} {} · {} · depuis le {}{}", c.prenom, c.nom, libelle(&NIVEAUX, &c.niveau), date_longue(c.debut), if c.cas_index { " · premier cas" } else { "" })}</span>
                                    {c.gueri_le.map(|d| view! { <span>{format!("guéri le {}", date_longue(d))}</span> })}
                                    {(c.gueri_le.is_none() && !close).then(|| view! {
                                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move { session::client().sante_crise_guerir(id, cas).await.map(|()| "Guérison notée.".to_string()) });
                                        })>"Guéri"</Bouton>
                                    })}
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                        let r = reference.get_untracked();
                                        leptos::task::spawn_local(async move {
                                            match session::client().sante_crise_contacts(id, cas, &r).await {
                                                Ok(x) => {
                                                    contacts.try_set(Some(format!("Contacts sur {} jours : {}", x.fenetre_jours, x.contacts.iter().map(|c| format!("{} {} ({})", c.prenom, c.nom, c.lien)).collect::<Vec<_>>().join(", "))));
                                                }
                                                Err(e) => {
                                                    ecriture.erreur.try_set(Some(e.to_string()));
                                                }
                                            }
                                        });
                                    })>"Contacts pour l'ARS"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    <ChampTexte id=format!("crise-ref-{id}") libelle="Référence de la demande de l'ARS" valeur=reference/>
                    {move || contacts.get().map(|t| view! { <p>{t}</p> })}
                })}
            }.into_any(),
        }}
        {(!close).then(|| view! {
            <div class="dis-ligne">
                <Selection id=format!("crise-niveau-{id}") libelle="Gravité du nouveau cas" valeur=niveau options={options(&NIVEAUX)}/>
                <Case id=format!("crise-index-{id}") libelle="Premier cas" coche=index/>
            </div>
            <RechercheEleve id=format!("crise-eleve-{id}") libelle="Ajouter un cas" action="Ajouter le cas de" on_choisir=Callback::new(move |(eleve, _): (Uuid, String)| {
                let n = niveau.get_untracked();
                let i = index.get_untracked();
                ecriture.lancer(async move { session::client().sante_crise_cas(id, eleve, &n, i).await.map(|()| "Cas ajouté.".to_string()) });
            })/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(lire_risque)>"Élèves à risque"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(true))>"Clore la situation"</Bouton>
            <Confirmation ouvert=confirmer id=format!("crise-clore-{id}") titre="Clore la situation ?" message="Le bilan est figé et les noms ne sont plus consultables dans cette situation." libelle_confirmer="Clore"
                on_confirmer=Callback::new(move |_| {
                    ecriture.lancer(async move { session::client().sante_crise_cloturer(id).await.map(|_| "Situation close.".to_string()) });
                })/>
        })}
        {move || risque.get().map(|l| view! {
            <ul class="voy-liste voy-liste--simple">{l.into_iter().map(|t| view! { <li class="voy-ligne"><span>{t}</span></li> }).collect_view()}</ul>
        })}
    }
}

// ── Évictions ─────────────────────────────────────────────────────────────────────────────────

#[component]
fn Evictions(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().sante_evictions().await }
    });
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let cause = RwSignal::new("varicelle".to_string());
    let fin = RwSignal::new(String::new());
    let certificat = RwSignal::new(false);
    let enregistrer = move |_| {
        let Some((id, _)) = eleve.get_untracked() else {
            return ecriture.erreur.set(Some("Choisissez l'élève.".into()));
        };
        let e = EvictionSaisie {
            eleve_id: id,
            cause: cause.get_untracked(),
            debut: None,
            fin_prevue: fin.get_untracked().parse().ok(),
            certificat_requis: certificat.get_untracked(),
            crise_id: None,
        };
        ecriture.lancer(async move {
            session::client().sante_eviction_enregistrer(&e).await?;
            eleve.try_set(None);
            Ok("Éviction enregistrée.".to_string())
        });
    };
    view! {
        <section aria-labelledby="evictions">
            <h3 id="evictions" class="vs-section-titre">"Évictions"</h3>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des évictions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune éviction" message="Aucun élève écarté."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|e| {
                            let id = e.id;
                            let depose = RwSignal::new(false);
                            let fin = e.fin_prevue.map(|d| format!(" jusqu'au {}", date_longue(d))).unwrap_or_default();
                            view! {
                                <li class="voy-ligne">
                                    <span>{format!("{} {} · {} · depuis le {}{fin}", e.prenom, e.nom, libelle(&CAUSES, &e.cause), date_longue(e.debut))}</span>
                                    {match e.retour_le {
                                        Some(r) => view! { <span>{format!("revenu le {}", date_longue(r))}</span> }.into_any(),
                                        None => view! {
                                            {e.certificat_requis.then(|| view! { <Case id=format!("evi-certif-{id}") libelle="Certificat déposé" coche=depose/> })}
                                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                                let d = depose.get_untracked();
                                                ecriture.lancer(async move { session::client().sante_eviction_retour(id, d).await.map(|()| "Retour enregistré.".to_string()) });
                                            })>"Retour"</Bouton>
                                        }.into_any(),
                                    }}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <RechercheEleve id="evi-eleve" libelle="Écarter un élève" on_choisir=Callback::new(move |x| eleve.set(Some(x)))/>
            {move || eleve.get().map(|(_, nom)| view! {
                <p>{nom}</p>
                <div class="dis-ligne">
                    <Selection id="evi-cause" libelle="Motif" valeur=cause options={options(&CAUSES)}/>
                    <ChampTexte id="evi-fin" libelle="Retour prévu (facultatif)" valeur=fin genre="date"/>
                    <Case id="evi-certificat" libelle="Certificat exigé au retour" coche=certificat/>
                </div>
                <Bouton variante=Variante::Primaire on_click=Callback::new(enregistrer)>"Enregistrer l'éviction"</Bouton>
            })}
        </section>
    }
}

// ── Vaccinations d'admission ──────────────────────────────────────────────────────────────────

#[component]
fn Vaccinations(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let echeances = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().vaccination_echeances().await }
    });
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <section aria-labelledby="vaccins">
            <h3 id="vaccins" class="vs-section-titre">"Vaccinations d'admission"</h3>
            {move || match echeances.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des échéances…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| echeances.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à suivre" message="Aucune échéance proche ni dépassée."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|x| {
                            let choisi = (x.eleve_id, format!("{} {}", x.prenom, x.nom));
                            view! {
                                <li class="voy-ligne">
                                    <span>{format!("{} {} · {}{}", x.prenom, x.nom, libelle(&STATUTS_VACCIN, &x.statut), x.echeance.map(|d| format!(" jusqu'au {}", date_longue(d))).unwrap_or_default())}</span>
                                    <Badge libelle=libelle_alerte(&x.alerte) ton=TonEtat::Mal/>
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| eleve.set(Some(choisi.clone())))>"Mettre à jour"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <RechercheEleve id="vaccin-eleve" libelle="Statut d'un élève" on_choisir=Callback::new(move |x| eleve.set(Some(x)))/>
            {move || eleve.get().map(|(id, nom)| view! { <StatutEleve eleve=id nom=nom ecriture=ecriture version=version/> })}
        </section>
    }
}

#[component]
fn StatutEleve(
    eleve: Uuid,
    nom: String,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let admission = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().vaccination_eleve(eleve).await }
    });
    let statut = RwSignal::new("conforme".to_string());
    let echeance = RwSignal::new(String::new());
    view! {
        <p>{nom}{move || admission.get().and_then(Result::ok).map(|a| match a.courant {
            Some(s) => format!(" : {}{}", libelle(&STATUTS_VACCIN, &s.statut), s.echeance.map(|d| format!(" jusqu'au {}", date_longue(d))).unwrap_or_default()),
            None => " : aucun statut saisi".to_string(),
        })}</p>
        <div class="dis-ligne">
            <Selection id="vaccin-statut" libelle="Statut d'après le carnet" valeur=statut options={options(&STATUTS_VACCIN)}/>
            {move || (statut.get() == "provisoire").then(|| view! { <ChampTexte id="vaccin-echeance" libelle="Jusqu'au (3 mois au plus)" valeur=echeance genre="date"/> })}
        </div>
        <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| {
            let s = statut.get_untracked();
            let e = (s == "provisoire").then(|| echeance.get_untracked().parse().ok()).flatten();
            ecriture.lancer(async move { session::client().vaccination_enregistrer(eleve, &s, e).await.map(|()| "Statut enregistré.".to_string()) });
        })>"Enregistrer le statut"</Bouton>
    }
}
