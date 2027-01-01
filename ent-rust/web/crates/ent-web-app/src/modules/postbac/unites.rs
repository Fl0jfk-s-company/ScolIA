//! `/web/postbac` : unités post-bac, CFA partenaires, sous-publics, périodisation, effectifs ; la CPGE a ses propres sections.

use chrono::NaiveDate;
use ent_web_api::{ApiError, CfaPartenaire, ReferencesPostbac, UnitePostbac};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::bts::SectionsBts;
use super::cpge::SectionsCpge;
use super::modele::{
    code_unite_valide, libelle_modele, libelle_nature, libelle_sous_public, libelle_statut,
};
use super::{etiquette, options};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_POSTBAC: &str = "/web/postbac";

#[component]
pub fn PagePostbac() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Post-bac"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Post-bac".to_string()
            sous_titre="Sections de BTS, CPGE, apprentissage : unités, publics, effectifs et suivi.".to_string()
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
    let refs = LocalResource::new(|| async { session::client().postbac_references().await });
    view! {
        {move || match refs.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! {
                <Alerte niveau=Niveau::Info titre="Vous n'avez pas le droit de gérer le post-bac."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| refs.refetch())/> }.into_any(),
            Some(Ok(r)) => view! { <Unites refs=r/> }.into_any(),
        }}
    }
}

#[component]
fn Unites(refs: ReferencesPostbac) -> impl IntoView {
    let unites = LocalResource::new(|| async { session::client().postbac_unites().await });
    let cfa = LocalResource::new(|| async { session::client().postbac_cfa().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        unites.refetch();
        cfa.refetch();
    }));
    let choisie = RwSignal::new(String::new());
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || {
            let refs = refs.clone();
            match (unites.get(), cfa.get()) {
                (Some(Err(e)), _) | (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| { unites.refetch(); cfa.refetch(); })/> }.into_any(),
                (Some(Ok(u)), Some(Ok(c))) => view! { <Corps refs=refs unites=u cfa=c choisie=choisie ecriture=ecriture/> }.into_any(),
                _ => view! { <Squelette lignes=4 libelle="Chargement des unités…"/> }.into_any(),
            }
        }}
    }
}

#[component]
fn Corps(
    refs: ReferencesPostbac,
    unites: Vec<UnitePostbac>,
    cfa: Vec<CfaPartenaire>,
    choisie: RwSignal<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    if choisie.get_untracked().is_empty() {
        if let Some(u) = unites.first() {
            choisie.set(u.id.to_string());
        }
    }
    let options_u: Vec<(String, String)> = unites
        .iter()
        .map(|u| {
            (
                u.id.to_string(),
                format!(
                    "{} — {}{}",
                    u.code,
                    u.libelle,
                    if u.au.is_some() { " (fermée)" } else { "" }
                ),
            )
        })
        .collect();
    let liste = unites.clone();
    let refs_detail = refs.clone();
    view! {
        <section class="fgc-section" aria-labelledby="pb-unites">
            <h2 id="pb-unites" class="vs-section-titre">"Unités"</h2>
            {if options_u.is_empty() {
                view! { <EtatVide titre="Aucune unité" message="Créez la section de BTS, la CPGE ou l'unité d'apprentissage."/> }.into_any()
            } else {
                view! { <Selection id="pb-unite" libelle="Unité" valeur=choisie options=options_u/> }.into_any()
            }}
            <NouvelleUnite cfa=cfa.clone() ecriture=ecriture/>
            <NouveauCfa ecriture=ecriture/>
        </section>
        {move || {
            let u = liste.iter().find(|u| u.id.to_string() == choisie.get()).cloned();
            u.map(|u| view! { <Detail unite=u refs=refs_detail.clone() cfa=cfa.clone() ecriture=ecriture/> })
        }}
    }
}

#[component]
fn NouveauCfa(ecriture: Ecriture) -> impl IntoView {
    let raison = RwSignal::new(String::new());
    let siret = RwSignal::new(String::new());
    let uai = RwSignal::new(String::new());
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (r, s, u) = (
            raison.get_untracked(),
            siret.get_untracked(),
            uai.get_untracked(),
        );
        ecriture.lancer(async move {
            session::client()
                .postbac_declarer_cfa(r.trim(), s.trim(), &u)
                .await?;
            Ok("CFA partenaire déclaré.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Déclarer un CFA partenaire"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="pb-cfa-raison" libelle="Raison sociale" valeur=raison requis=true/>
                <ChampTexte id="pb-cfa-siret" libelle="SIRET" valeur=siret requis=true aide="14 chiffres ; la clé de contrôle est vérifiée." inputmode="numeric"/>
                <ChampTexte id="pb-cfa-uai" libelle="UAI" valeur=uai aide="Facultatif (7 chiffres et une lettre)."/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Déclarer le CFA"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn NouvelleUnite(cfa: Vec<CfaPartenaire>, ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("section_bts".to_string());
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let formation = RwSignal::new(String::new());
    let cfa_id = RwSignal::new(String::new());
    let daa = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let natures: Vec<(String, String)> = ["section_bts", "cpge", "ufa", "cfa"]
        .iter()
        .map(|n| ((*n).to_string(), libelle_nature(n).to_string()))
        .collect();
    let options_cfa: Vec<(String, String)> = cfa
        .iter()
        .filter(|c| !c.archive)
        .map(|c| {
            (
                c.id.to_string(),
                format!("{} ({})", c.raison_sociale, c.siret),
            )
        })
        .collect();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(d) = du.get_untracked().trim().parse::<NaiveDate>() else {
            erreur.set(Some("Date de début au format AAAA-MM-JJ.".to_string()));
            return;
        };
        let c = code.get_untracked().trim().to_uppercase();
        if !code_unite_valide(&c) {
            erreur.set(Some(
                "Code en majuscules, chiffres, tiret ou souligné (30 caractères au plus)."
                    .to_string(),
            ));
            return;
        }
        erreur.set(None);
        let (n, l, f, cf, dd) = (
            nature.get_untracked(),
            libelle.get_untracked(),
            formation.get_untracked(),
            cfa_id.get_untracked(),
            daa.get_untracked(),
        );
        let cf = cf.parse::<Uuid>().ok();
        ecriture.lancer(async move {
            session::client()
                .postbac_creer_unite(&n, &c, l.trim(), &f, cf, &dd, d)
                .await?;
            Ok("Unité créée.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Nouvelle unité"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="pb-nature" libelle="Nature" valeur=nature options=natures/>
                <ChampTexte id="pb-code" libelle="Code" valeur=code requis=true aide="Par exemple MPSI-1."/>
                <ChampTexte id="pb-libelle" libelle="Libellé" valeur=libelle requis=true/>
                <ChampTexte id="pb-formation" libelle="Code de la formation" valeur=formation aide="Facultatif."/>
                <Selection id="pb-cfa" libelle="CFA partenaire (obligatoire pour une UFA)" valeur=cfa_id options=options_cfa/>
                <ChampTexte id="pb-daa" libelle="Numéro de déclaration d'activité (CFA)" valeur=daa aide="11 chiffres, pour un CFA seulement." inputmode="numeric"/>
                <ChampTexte id="pb-du" libelle="Début" valeur=du requis=true aide="AAAA-MM-JJ"/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer l'unité"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn Detail(
    unite: UnitePostbac,
    refs: ReferencesPostbac,
    cfa: Vec<CfaPartenaire>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = unite.id;
    let est_cpge = unite.nature == "cpge";
    let est_bts = matches!(unite.nature.as_str(), "section_bts" | "ufa");
    let cfa_nom = unite.cfa_partenaire_id.and_then(|c| {
        cfa.iter()
            .find(|x| x.id == c)
            .map(|x| x.raison_sociale.clone())
    });
    let fermee = unite.au.is_some();
    view! {
        <section class="fgc-section" aria-labelledby="pb-detail">
            <h2 id="pb-detail" class="vs-section-titre">{format!("{} — {}", unite.code, unite.libelle)}</h2>
            <p>
                <Badge libelle=libelle_nature(&unite.nature) ton=TonEtat::Info/>
                " "{libelle_modele(unite.modele.as_deref())}
                {cfa_nom.map(|n| format!(" · CFA partenaire : {n}"))}
            </p>
            {unite.au.map(|a| view! { <Alerte niveau=Niveau::Info titre=format!("Unité fermée le {a}.")/> })}
            {(!fermee).then(|| view! { <Fermer unite=id ecriture=ecriture/> })}
        </section>
        <Effectifs unite=id/>
        <SousPublics unite=id refs=refs.clone() ecriture=ecriture/>
        <Periodisation unite=id annee=refs.annee_courante_id annee_libelle=refs.annee_courante_libelle.clone() ecriture=ecriture/>
        {est_cpge.then(|| view! { <SectionsCpge unite=id refs=refs.clone()/> })}
        {est_bts.then(|| view! { <SectionsBts unite=id refs=refs.clone()/> })}
    }
}

#[component]
fn Fermer(unite: Uuid, ecriture: Ecriture) -> impl IntoView {
    let au = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(d) = au.get_untracked().trim().parse::<NaiveDate>() else {
            erreur.set(Some("Date au format AAAA-MM-JJ.".to_string()));
            return;
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().postbac_fermer_unite(unite, d).await?;
            Ok("Unité fermée.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Fermer l'unité"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="pb-fin" libelle="Date de fermeture" valeur=au requis=true aide="AAAA-MM-JJ"/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Fermer"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn Effectifs(unite: Uuid) -> impl IntoView {
    let eff =
        LocalResource::new(move || async move { session::client().postbac_effectifs(unite).await });
    view! {
        <section class="fgc-section" aria-labelledby="pb-effectifs">
            <h2 id="pb-effectifs" class="vs-section-titre">"Effectifs du jour"</h2>
            {move || match eff.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| eff.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun élève" message="Rattachez un groupe à l'unité pour voir ses effectifs."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|e| view! { <li><strong>{e.effectif}</strong>" "{libelle_statut(&e.statut)}</li> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn SousPublics(unite: Uuid, refs: ReferencesPostbac, ecriture: Ecriture) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().postbac_sous_publics(unite).await },
        );
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let groupe = RwSignal::new(String::new());
    let nature = RwSignal::new("scolaires".to_string());
    let groupes = refs.groupes.clone();
    let natures: Vec<(String, String)> = ["apprentis", "scolaires", "mixte"]
        .iter()
        .map(|n| ((*n).to_string(), libelle_sous_public(n).to_string()))
        .collect();
    let options_g = options(&groupes);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(g) = groupe.get_untracked().parse::<Uuid>() else {
            ecriture.manque("Choisissez un groupe.");
            return;
        };
        let n = nature.get_untracked();
        ecr.lancer(async move {
            session::client()
                .postbac_rattacher_groupe(unite, g, &n)
                .await?;
            Ok("Groupe rattaché.".to_string())
        });
    };
    let _ = ecriture;
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="pb-sp">
            <h2 id="pb-sp" class="vs-section-titre">"Groupes de l'unité"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun groupe" message="Un groupe n'appartient qu'à une seule unité."/> }.into_any(),
                Some(Ok(l)) => {
                    let g = groupes.clone();
                    view! {
                        <ul>
                            {l.into_iter().map(|sp| {
                                let sid = sp.id;
                                view! {
                                    <li>
                                        {etiquette(&g, sp.groupe_id)}" ("{libelle_sous_public(&sp.nature)}") "
                                        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                                            ecr.lancer(async move {
                                                session::client().postbac_retirer_groupe(sid).await?;
                                                Ok("Groupe retiré.".to_string())
                                            });
                                        })>"Retirer"</Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="pb-groupe" libelle="Groupe à rattacher" valeur=groupe options=options_g/>
                <Selection id="pb-sp-nature" libelle="Public" valeur=nature options=natures/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecr.en_cours>"Rattacher"</Bouton>
                </div>
            </form>
        </section>
    }
}

#[component]
fn Periodisation(
    unite: Uuid,
    annee: Option<Uuid>,
    annee_libelle: Option<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    let _ = ecriture;
    let Some(annee) = annee else {
        return view! { <Alerte niveau=Niveau::Info titre="Aucune année scolaire courante : la périodisation attend son ouverture."/> }.into_any();
    };
    let actuel = LocalResource::new(move || async move {
        session::client().postbac_periodisation(unite, annee).await
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| actuel.refetch()));
    let mode = RwSignal::new("semestres".to_string());
    let modes = vec![
        ("semestres".to_string(), "Semestres".to_string()),
        ("trimestres".to_string(), "Trimestres".to_string()),
    ];
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="pb-per">
            <h2 id="pb-per" class="vs-section-titre">{format!("Périodisation {}", annee_libelle.unwrap_or_default())}</h2>
            {move || match actuel.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| actuel.refetch())/> }.into_any(),
                Some(Ok(None)) => view! { <p>"Pas encore choisie."</p> }.into_any(),
                Some(Ok(Some(m))) => view! { <p>"Choix actuel : "<strong>{m}</strong></p> }.into_any(),
            }}
            <Selection id="pb-mode" libelle="Découpage de l'année" valeur=mode options=modes/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                    let m = mode.get_untracked();
                    ecr.lancer(async move {
                        session::client().postbac_choisir_periodisation(unite, annee, &m).await?;
                        Ok("Périodisation enregistrée.".to_string())
                    });
                })>"Enregistrer"</Bouton>
            </div>
        </section>
    }
    .into_any()
}
