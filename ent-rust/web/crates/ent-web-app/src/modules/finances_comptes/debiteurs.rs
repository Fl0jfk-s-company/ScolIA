//! Comptes débiteurs, prises en charge et tâches : `/web/comptes-debiteurs` (`facturation.lire` ou
//! `facturation.engagements`). Trois rubriques : les comptes (à vérifier, organismes, création d'un organisme), les
//! prises en charge d'organismes (création, réactivation d'une prise échue, alertes) et les tâches financières
//! (ouvertes, résolues, abandonnées ; abandon motivé). Le serveur décide de tout : SIRET et Chorus Pro, droits,
//! référence masquée pour qui n'a pas `facturation.lire`, jour de référence des alertes (celui de l'établissement).

use std::collections::HashMap;

use ent_web_api::finances_comptes_types::{CompteDto, PriseEnChargeDto, TacheDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide,
    Niveau, OptionSegment, Segmente, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    euros, libelle_categorie, libelle_nature_tache, libelle_statut_prise, libelle_statut_tache,
    libelle_type_debiteur, phrase_alertes, phrase_reprise, valider_abandon, valider_organisme,
    valider_prise, valider_reactivation, BrouillonPrise, CATEGORIES, TYPES_DEBITEUR,
};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_DEBITEURS: &str = "/web/comptes-debiteurs";

#[component]
pub fn PageComptesDebiteurs() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Comptes débiteurs"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Comptes débiteurs".to_string()
            sous_titre="Les comptes payeurs, les prises en charge d'organismes et les tâches financières à traiter.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

fn peut_engager(moteur: Signal<crate::noyau::droits_moteur::DroitsMoteur>) -> bool {
    let m = moteur.get();
    m.a_etablissement("facturation.engagements") || m.peut_gerer_facturation()
}

#[component]
fn Contenu() -> impl IntoView {
    let onglet = RwSignal::new("comptes".to_string());
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Segmente nom="fgx-onglet" legende="Rubrique" valeur=onglet options=vec![
            OptionSegment::new("comptes", "Comptes"),
            OptionSegment::new("prises", "Prises en charge"),
            OptionSegment::new("taches", "Tâches"),
        ]/>
        {move || match onglet.get().as_str() {
            "prises" => view! { <Prises ecriture=ecriture version=version/> }.into_any(),
            "taches" => view! { <Taches ecriture=ecriture version=version/> }.into_any(),
            _ => view! { <Comptes ecriture=ecriture version=version/> }.into_any(),
        }}
    }
}

fn refus_info() -> impl IntoView {
    view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès à cette rubrique."/> }
}

// ── Comptes ────────────────────────────────────────────────────────────────────────────────────

#[component]
fn Comptes(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let a_verifier = RwSignal::new(false);
    let type_debiteur = RwSignal::new(String::new());
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let (v, t) = (a_verifier.get(), type_debiteur.get());
        async move { session::client().finances_comptes_filtres(v, &t).await }
    });
    let options: Vec<(String, String)> = TYPES_DEBITEUR
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    let confirmer_reprise = RwSignal::new(false);
    view! {
        <section class="fgc-section" aria-labelledby="fgx-comptes">
            <h2 id="fgx-comptes" class="vs-section-titre">"Comptes débiteurs"</h2>
            <Show when=move || moteur.get().a_etablissement("facturation.reprise")>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer_reprise.set(true))>
                        "Reprendre les comptes existants"
                    </Bouton>
                    <Confirmation ouvert=confirmer_reprise id="fgx-reprise" titre="Reprendre les comptes existants ?"
                        message="Des comptes payeurs seront créés pour les foyers déjà connus et leurs factures y seront rattachées." libelle_confirmer="Reprendre"
                        on_confirmer=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                let r = session::client().finances_reprendre_comptes().await?;
                                Ok(phrase_reprise(&r))
                            });
                        })/>
                    <span class="texte-attenue">"Crée les comptes payeurs des foyers déjà connus, sans doublon ; les cas douteux sont marqués « à vérifier »."</span>
                </div>
            </Show>
            <div class="fgc-filtres">
                <Selection id="fgx-type" libelle="Type de compte" valeur=type_debiteur options=options/>
                <Case id="fgx-averifier" libelle="À vérifier seulement" coche=a_verifier/>
            </div>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! {
                    <Alerte niveau=Niveau::Info titre="La liste des comptes est réservée à la comptabilité. Les rubriques « Prises en charge » et « Tâches » restent à votre disposition."/>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun compte" message="Aucun compte ne correspond à ces filtres."/>
                }.into_any(),
                Some(Ok(l)) => view! { <ListeComptes comptes=l/> }.into_any(),
            }}
        </section>
        {move || peut_engager(moteur).then(|| view! { <NouvelOrganisme ecriture=ecriture/> })}
    }
}

#[component]
fn ListeComptes(comptes: Vec<CompteDto>) -> impl IntoView {
    view! {
        <ul class="fgc-liste">
            {comptes.into_iter().map(|c| view! {
                <li class="fgc-ligne">
                    <strong>{c.libelle_facturation.clone()}</strong>
                    {(!c.eleves.is_empty()).then(|| view! {
                        <span class="texte-attenue">{format!("Paie pour {}", c.eleves.join(", "))}</span>
                    })}
                    {c.reste_du_centimes.filter(|r| *r > 0).map(|r| view! {
                        <Badge libelle=format!("Reste dû {}", euros(r)) ton=TonEtat::Avertissement/>
                    })}
                    <Badge libelle=libelle_type_debiteur(&c.type_debiteur) ton=TonEtat::Neutre/>
                    {c.a_verifier.then(|| view! { <Badge libelle="À vérifier" ton=TonEtat::Avertissement/> })}
                    {(c.etat != "actif").then(|| view! { <Badge libelle="Inactif" ton=TonEtat::Neutre/> })}
                    {c.chorus_pro.then(|| view! { <Badge libelle="Chorus Pro" ton=TonEtat::Info/> })}
                    {c.a_verifier_motif.clone().map(|m| view! { <span class="texte-attenue">{m}</span> })}
                </li>
            }).collect_view()}
        </ul>
    }
}

#[component]
fn NouvelOrganisme(ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let siret = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let public = RwSignal::new(false);
    let chorus = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_organisme(
            &libelle.get_untracked(),
            &siret.get_untracked(),
            &reference.get_untracked(),
            public.get_untracked(),
            chorus.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok(s) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().finances_creer_organisme(&s).await?;
                    libelle.set(String::new());
                    siret.set(String::new());
                    reference.set(String::new());
                    public.set(false);
                    chorus.set(false);
                    Ok("Organisme créé.".to_string())
                });
            }
        }
    };
    view! {
        <section class="fgc-section" aria-labelledby="fgx-organisme">
            <h2 id="fgx-organisme" class="vs-section-titre">"Nouvel organisme payeur"</h2>
            <p class="texte-attenue">"Employeur, comité d'entreprise, aide sociale à l'enfance, mairie. Aucune donnée scolaire n'y figure."</p>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="fgx-org-nom" libelle="Nom de l'organisme" valeur=libelle requis=true/>
                <ChampTexte id="fgx-org-siret" libelle="SIRET (facultatif)" valeur=siret inputmode="numeric"
                    aide="14 chiffres ; le serveur contrôle la clé."/>
                <ChampTexte id="fgx-org-ref" libelle="Référence client (facultatif)" valeur=reference/>
                <Case id="fgx-org-public" libelle="Organisme public" coche=public/>
                <Case id="fgx-org-chorus" libelle="Facturation par Chorus Pro" coche=chorus/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer l'organisme"</Bouton>
                </div>
            </form>
        </section>
    }
}

// ── Prises en charge ───────────────────────────────────────────────────────────────────────────

async fn libelles_eleves(ids: Vec<Uuid>) -> HashMap<Uuid, String> {
    if ids.is_empty() {
        return HashMap::new();
    }
    session::client()
        .messagerie_libelles_eleves(&ids)
        .await
        .map(|l| l.into_iter().map(|x| (x.id, x.label)).collect())
        .unwrap_or_default()
}

#[component]
fn Prises(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let prises = session::client().finances_prises_en_charge().await?;
            let comptes: HashMap<Uuid, String> = session::client()
                .finances_comptes()
                .await
                .map(|c| {
                    c.into_iter()
                        .map(|x| (x.id, x.libelle_facturation))
                        .collect()
                })
                .unwrap_or_default();
            let mut ids: Vec<Uuid> = prises.iter().map(|p| p.eleve_id).collect();
            ids.sort();
            ids.dedup();
            let eleves = libelles_eleves(ids).await;
            Ok::<_, ApiError>((prises, comptes, eleves))
        }
    });
    let alerter = Callback::new(move |_| {
        ecriture.lancer(async move {
            let r = session::client().finances_alerter_prises().await?;
            Ok(phrase_alertes(r.a_renouveler, r.echues))
        });
    });
    view! {
        <section class="fgc-section" aria-labelledby="fgx-prises">
            <h2 id="fgx-prises" class="vs-section-titre">"Prises en charge d'organismes"</h2>
            {move || peut_engager(moteur).then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=alerter>
                        "Chercher les prises à renouveler ou échues"
                    </Bouton>
                </div>
            })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => refus_info().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok((l, _, _))) if l.is_empty() => view! {
                    <EtatVide titre="Aucune prise en charge" message="Aucun organisme ne prend en charge un élève pour l'instant."/>
                }.into_any(),
                Some(Ok((l, comptes, eleves))) => view! {
                    <ul class="fgc-liste">
                        {l.into_iter().map(|p| {
                            let organisme = comptes.get(&p.compte_id).cloned().unwrap_or_else(|| "Organisme".to_string());
                            let eleve = eleves.get(&p.eleve_id).cloned().unwrap_or_else(|| "Élève".to_string());
                            view! { <LignePrise p=p organisme=organisme eleve=eleve ecriture=ecriture/> }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        {move || peut_engager(moteur).then(|| view! { <NouvellePrise ecriture=ecriture/> })}
    }
}

#[component]
fn LignePrise(
    p: PriseEnChargeDto,
    organisme: String,
    eleve: String,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = p.id;
    let echue = p.statut == "echue";
    let au = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let reactiver = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_reactivation(&au.get_untracked(), &motif.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok((fin, m)) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .finances_reactiver_prise(id, fin, &m)
                        .await?;
                    Ok("Prise en charge réactivée.".to_string())
                });
            }
        }
    };
    let categories = p
        .categories
        .iter()
        .map(|c| libelle_categorie(c))
        .collect::<Vec<_>>()
        .join(", ");
    let plafond = p.plafond_centimes.map_or_else(
        || "sans plafond".to_string(),
        |c| format!("plafond {}", euros(c)),
    );
    view! {
        <li class="fgc-ligne fgc-ligne--colonne">
            <div class="fgc-ligne">
                <strong>{format!("{organisme} · {eleve}")}</strong>
                <Badge libelle=libelle_statut_prise(&p.statut) ton=if echue { TonEtat::Avertissement } else { TonEtat::Ok }/>
            </div>
            <p class="texte-attenue">
                {format!("Du {} au {} · {categories} · {plafond} · réf. {}", p.du.format("%d/%m/%Y"), p.au.format("%d/%m/%Y"), p.reference)}
            </p>
            {move || (echue && peut_engager(moteur)).then(|| view! {
                <form class="fgc-formulaire" on:submit=reactiver novalidate=true>
                    <ChampTexte id=format!("fgx-reac-au-{id}") libelle="Nouvelle date de fin" valeur=au genre="date" requis=true/>
                    <ChampTexte id=format!("fgx-reac-motif-{id}") libelle="Motif (journalisé)" valeur=motif requis=true/>
                    {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Réactiver"</Bouton>
                    </div>
                </form>
            })}
        </li>
    }
}

#[component]
fn NouvellePrise(ecriture: Ecriture) -> impl IntoView {
    let comptes = LocalResource::new(|| async {
        session::client()
            .finances_comptes_filtres(false, "organisme")
            .await
    });
    view! {
        <section class="fgc-section" aria-labelledby="fgx-nouvelle-prise">
            <h2 id="fgx-nouvelle-prise" class="vs-section-titre">"Nouvelle prise en charge"</h2>
            {move || match comptes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => refus_info().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| comptes.refetch())/> }.into_any(),
                Some(Ok(c)) if c.is_empty() => view! {
                    <EtatVide titre="Aucun organisme" message="Créez d'abord le compte de l'organisme dans la rubrique Comptes."/>
                }.into_any(),
                Some(Ok(c)) => view! { <FormulairePrise comptes=c ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulairePrise(comptes: Vec<CompteDto>, ecriture: Ecriture) -> impl IntoView {
    let compte = RwSignal::new(String::new());
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let reference = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let plafond = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let cases: Vec<(&'static str, &'static str, RwSignal<bool>)> = CATEGORIES
        .iter()
        .filter(|(c, _)| *c != "toutes")
        .map(|(c, l)| (*c, *l, RwSignal::new(false)))
        .collect();
    let cases = StoredValue::new(cases);
    let options: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
        .chain(
            comptes
                .iter()
                .filter(|c| c.etat == "actif")
                .map(|c| (c.id.to_string(), c.libelle_facturation.clone())),
        )
        .collect();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = BrouillonPrise {
            compte: compte.get_untracked(),
            eleve: eleve.get_untracked().map(|(id, _)| id),
            reference: reference.get_untracked(),
            du: du.get_untracked(),
            au: au.get_untracked(),
            categories: cases
                .get_value()
                .iter()
                .filter(|(_, _, s)| s.get_untracked())
                .map(|(c, _, _)| (*c).to_string())
                .collect(),
            plafond: plafond.get_untracked(),
        };
        match valider_prise(&b) {
            Err(m) => erreur.set(Some(m)),
            Ok(s) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().finances_creer_prise_en_charge(&s).await?;
                    Ok("Prise en charge enregistrée.".to_string())
                });
            }
        }
    };
    view! {
        <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
            <Selection id="fgx-prise-compte" libelle="Organisme" valeur=compte options=options requis=true/>
            {move || match eleve.get() {
                Some((_, nom)) => view! {
                    <p><strong>{format!("Élève : {nom}")}</strong></p>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| eleve.set(None))>"Changer d'élève"</Bouton>
                }.into_any(),
                None => view! {
                    <RechercheEleve id="fgx-prise-eleve" libelle="Élève pris en charge" action="Choisir l'élève"
                        on_choisir=Callback::new(move |(id, nom): (Uuid, String)| eleve.set(Some((id, nom))))/>
                }.into_any(),
            }}
            <ChampTexte id="fgx-prise-ref" libelle="Référence du dossier de l'organisme" valeur=reference requis=true/>
            <ChampTexte id="fgx-prise-du" libelle="Premier jour" valeur=du genre="date" requis=true/>
            <ChampTexte id="fgx-prise-au" libelle="Dernier jour" valeur=au genre="date" requis=true/>
            <fieldset class="ui-champ">
                <legend class="ui-champ__libelle">"Catégories prises en charge"</legend>
                {cases.get_value().into_iter().map(|(c, l, s)| view! { <Case id=format!("fgx-prise-cat-{c}") libelle=l coche=s/> }).collect_view()}
            </fieldset>
            <ChampTexte id="fgx-prise-plafond" libelle="Plafond en euros (facultatif)" valeur=plafond inputmode="decimal"
                aide="Vide : sans plafond."/>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer la prise en charge"</Bouton>
            </div>
        </form>
    }
}

// ── Tâches ─────────────────────────────────────────────────────────────────────────────────────

#[component]
fn Taches(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let statut = RwSignal::new("ouverte".to_string());
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let s = statut.get();
        async move {
            let taches = session::client().finances_taches(&s).await?;
            let mut ids: Vec<Uuid> = taches.iter().filter_map(|t| t.eleve_id).collect();
            ids.sort();
            ids.dedup();
            let eleves = libelles_eleves(ids).await;
            Ok::<_, ApiError>((taches, eleves))
        }
    });
    let options: Vec<(String, String)> = [
        ("ouverte", "Ouvertes"),
        ("resolue", "Résolues"),
        ("abandonnee", "Abandonnées"),
    ]
    .iter()
    .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
    .collect();
    view! {
        <section class="fgc-section" aria-labelledby="fgx-taches">
            <h2 id="fgx-taches" class="vs-section-titre">"Tâches financières"</h2>
            <Selection id="fgx-statut" libelle="Afficher les tâches" valeur=statut options=options/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => refus_info().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok((l, _))) if l.is_empty() => view! {
                    <EtatVide titre="Aucune tâche" message="Rien à traiter dans cette rubrique."/>
                }.into_any(),
                Some(Ok((l, eleves))) => view! {
                    <ul class="fgc-liste">
                        {l.into_iter().map(|t| {
                            let eleve = t.eleve_id.map(|e| eleves.get(&e).cloned().unwrap_or_else(|| "Élève".to_string()));
                            view! { <LigneTache t=t eleve=eleve ecriture=ecriture/> }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneTache(t: TacheDto, eleve: Option<String>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = t.id;
    let ouverte = t.statut == "ouverte";
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let abandonner = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_abandon(&motif.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(m) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().finances_abandonner_tache(id, &m).await?;
                    Ok("Tâche abandonnée.".to_string())
                });
            }
        }
    };
    let suite = [
        eleve,
        t.categorie.as_deref().map(libelle_categorie),
        Some(format!("depuis le {}", t.depuis.format("%d/%m/%Y"))),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    view! {
        <li class="fgc-ligne fgc-ligne--colonne">
            <div class="fgc-ligne">
                <strong>{libelle_nature_tache(&t.nature)}</strong>
                <Badge libelle=libelle_statut_tache(&t.statut) ton=if ouverte { TonEtat::Avertissement } else { TonEtat::Neutre }/>
            </div>
            <p class="texte-attenue">{suite}</p>
            {t.detail.clone().map(|d| view! { <p class="texte-attenue">{d}</p> })}
            {move || (ouverte && peut_engager(moteur)).then(|| view! {
                <form class="fgc-formulaire" on:submit=abandonner novalidate=true>
                    <ChampTexte id=format!("fgx-abandon-{id}") libelle="Motif de l'abandon" valeur=motif requis=true/>
                    {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Abandonner la tâche"</Bouton>
                    </div>
                </form>
            })}
        </li>
    }
}
