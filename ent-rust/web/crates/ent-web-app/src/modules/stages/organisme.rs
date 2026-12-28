//! Carnet d'organismes d'accueil et fiche d'un organisme (STG-110 à STG-117) : adresse, type, état (avec motif codé),
//! sites et contacts. Les contacts (personnes extérieures) ne sont lus qu'avec `stages.organismes.gerer`. Le serveur
//! juge des droits, du SIRET, du verrou de version et de l'état « interdit » (réservé à la direction).

use ent_types::stages::{
    ContactStageDto, OrganismeListeDto, OrganismeStageDto, SiteStageDto, ETATS_ORGANISME,
    MOTIFS_ETAT_ORGANISME, TYPES_ORGANISME,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Dialogue, EnTetePage, EtatVide, LienBouton, Niveau,
    Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::modele::{
    corps_contact, corps_creer_organisme, corps_etat_organisme, corps_modifier_organisme,
    corps_site, est_a_eviter, filtre_carnet, libelle_etat_organisme, libelle_motif_etat,
    libelle_type_organisme, options, roles_contact, ton_etat_organisme, SaisieContact,
    SaisieOrganisme,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn ton(code: &str) -> TonEtat {
    match ton_etat_organisme(code) {
        "ok" => TonEtat::Ok,
        "info" => TonEtat::Info,
        "avertissement" => TonEtat::Avertissement,
        "mal" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

fn lien_organisme(id: Uuid) -> String {
    format!("/web/stages/organismes/{id}")
}

// ═══════════════════════════════════ Carnet ═══════════════════════════════════

#[component]
pub fn SectionOrganismes() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let recherche = RwSignal::new(String::new());
    let carnet = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().stages_carnet().await }
    });
    let ouvert = RwSignal::new(false);
    let raison = RwSignal::new(String::new());
    let siret = RwSignal::new(String::new());
    let adresse = RwSignal::new(String::new());
    let creer = move |_| match corps_creer_organisme(&raison.get(), &siret.get(), &adresse.get()) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .stages_creer_organisme(&corps)
                    .await
                    .map(|o| format!("« {} » ajouté au carnet.", o.raison_sociale))
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    view! {
        <h2 class="stg-titre-section">"Carnet d'organismes"</h2>
        <RetourEcriture ecriture=ecriture/>
        <ChampTexte id="stg-recherche" libelle="Chercher par nom ou SIRET".to_string() valeur=recherche genre="search"/>
        {move || moteur.get().a("stages.organismes.gerer").then(|| view! {
            <div class="stg-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert.set(true))>"Ajouter un organisme"</Bouton>
            </div>
        })}
        {move || match carnet.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du carnet…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| carnet.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Carnet vide" message="Aucun organisme d'accueil n'est encore dans le carnet."/>
            }.into_any(),
            Some(Ok(l)) => {
                let r = recherche.get();
                let vus: Vec<OrganismeListeDto> = filtre_carnet(&l, &r, |o| &o.raison_sociale, |o| o.siret.as_deref())
                    .into_iter().cloned().collect();
                if vus.is_empty() {
                    view! { <p class="texte-attenue">"Aucun organisme ne correspond à cette recherche."</p> }.into_any()
                } else {
                    view! {
                        <ul class="stg-liste">
                            {vus.into_iter().map(|o| view! {
                                <li class="stg-carte">
                                    <p><strong><a href=lien_organisme(o.id)>{o.raison_sociale.clone()}</a></strong></p>
                                    {o.siret.clone().map(|s| view! { <p class="texte-attenue">{format!("SIRET {s}")}</p> })}
                                    {(!o.adresse.is_empty()).then(|| view! { <p class="texte-attenue">{o.adresse.clone()}</p> })}
                                </li>
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }
        }}
        <Dialogue ouvert=ouvert titre="Ajouter un organisme au carnet".to_string() id="stg-creer-organisme".to_string()>
            <p>"Le SIRET est contrôlé et ne peut pas être enregistré deux fois. L'état, les sites et les contacts se complètent sur la fiche."</p>
            <ChampTexte id="stg-o-raison" libelle="Raison sociale".to_string() valeur=raison requis=true/>
            <ChampTexte id="stg-o-siret" libelle="SIRET (14 chiffres, facultatif)".to_string() valeur=siret inputmode="numeric".to_string()/>
            <ChampTexte id="stg-o-adresse" libelle="Adresse".to_string() valeur=adresse/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(creer)>"Ajouter"</Bouton>
            </div>
        </Dialogue>
    }
}

// ═══════════════════════════════════ Fiche ═══════════════════════════════════

#[component]
pub fn PageOrganisme() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let organisme = LocalResource::new(move || {
        let _ = version.get();
        let id = id();
        async move {
            match id {
                Some(id) => session::client().stages_organisme(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <Title text="Organisme d'accueil"/>
        <RetourEcriture ecriture=ecriture/>
        {move || match organisme.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de l'organisme…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| organisme.refetch())/>
            }.into_any(),
            Some(Ok(None)) => view! {
                <EtatVide titre="Organisme introuvable" message="Ce lien ne désigne aucun organisme."/>
            }.into_any(),
            Some(Ok(Some(o))) => view! { <FicheOrganisme o=o version=version ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn FicheOrganisme(
    o: OrganismeStageDto,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let gerer = move || moteur.get().a("stages.organismes.gerer");
    let id = o.id;
    let v = o.version;
    let etat = o.etat.clone();
    let a_eviter = est_a_eviter(&etat);
    // Adresse
    let adresse_ouverte = RwSignal::new(false);
    let type_o = RwSignal::new(o.type_organisme.clone());
    let enseigne = RwSignal::new(o.enseigne.clone().unwrap_or_default());
    let adresse = RwSignal::new(o.adresse.clone());
    let cp = RwSignal::new(o.code_postal.clone().unwrap_or_default());
    let commune = RwSignal::new(o.commune.clone().unwrap_or_default());
    let pays = RwSignal::new(o.pays.clone());
    let enregistrer = move |_| {
        let s = SaisieOrganisme {
            type_organisme: type_o.get(),
            enseigne: enseigne.get(),
            adresse: adresse.get(),
            code_postal: cp.get(),
            commune: commune.get(),
            pays: pays.get(),
        };
        match corps_modifier_organisme(v, &s) {
            Ok(corps) => {
                adresse_ouverte.set(false);
                ecriture.lancer(async move {
                    session::client()
                        .stages_modifier_organisme(id, &corps)
                        .await
                        .map(|_| "Organisme modifié.".to_string())
                });
            }
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
        }
    };
    // État
    let etat_ouvert = RwSignal::new(false);
    let nouvel_etat = RwSignal::new(o.etat.clone());
    let motif_code = RwSignal::new(o.etat_motif_code.clone().unwrap_or_default());
    let motif_texte = RwSignal::new(o.etat_motif_texte.clone().unwrap_or_default());
    let changer = move |_| match corps_etat_organisme(
        v,
        &nouvel_etat.get(),
        &motif_code.get(),
        &motif_texte.get(),
    ) {
        Ok(corps) => {
            etat_ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .stages_changer_etat_organisme(id, &corps)
                    .await
                    .map(|_| "État modifié.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    let mut motifs = vec![(String::new(), "Aucun motif".to_string())];
    motifs.extend(options(&MOTIFS_ETAT_ORGANISME));
    let sites = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().stages_sites(id).await }
    });
    view! {
        <EnTetePage
            surtitre="Stages".to_string()
            titre=o.raison_sociale.clone()
            sous_titre=o.siret.clone().map(|s| format!("SIRET {s}")).unwrap_or_default()
        >
            <LienBouton href="/web/stages" variante=Variante::Secondaire>"Retour aux stages"</LienBouton>
        </EnTetePage>
        {a_eviter.then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre=format!("Organisme {} : ne pas y orienter d'élève sans accord de la direction.", libelle_etat_organisme(&etat).to_lowercase())/>
        })}
        <h2 class="stg-titre-section">"Identité et état"</h2>
        <p>
            <Badge libelle=libelle_etat_organisme(&o.etat) ton=ton(&o.etat)/>" "
            <Badge libelle=libelle_type_organisme(&o.type_organisme) ton=TonEtat::Neutre/>
        </p>
        {o.etat_motif_code.clone().map(|m| view! { <p>{format!("Motif : {}", libelle_motif_etat(&m))}</p> })}
        {o.etat_motif_texte.clone().map(|t| view! { <p class="texte-attenue">{t}</p> })}
        {o.enseigne.clone().map(|e| view! { <p>{format!("Enseigne : {e}")}</p> })}
        <p>{[Some(o.adresse.clone()).filter(|a| !a.is_empty()), o.code_postal.clone(), o.commune.clone(), Some(o.pays.clone())]
            .into_iter().flatten().collect::<Vec<_>>().join(", ")}</p>
        {move || gerer().then(|| view! {
            <div class="stg-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| adresse_ouverte.set(true))>"Modifier l'adresse"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| etat_ouvert.set(true))>"Changer l'état"</Bouton>
            </div>
        })}
        <Dialogue ouvert=adresse_ouverte titre="Modifier l'organisme".to_string() id="stg-adresse".to_string()>
            <Selection id="stg-a-type" libelle="Type".to_string() valeur=type_o options=options(&TYPES_ORGANISME) requis=true/>
            <ChampTexte id="stg-a-enseigne" libelle="Enseigne".to_string() valeur=enseigne/>
            <ChampTexte id="stg-a-adresse" libelle="Adresse".to_string() valeur=adresse/>
            <crate::noyau::adresse::SuggestionAdresse voie=adresse code=cp commune=commune/>
            <ChampTexte id="stg-a-cp" libelle="Code postal".to_string() valeur=cp/>
            <ChampTexte id="stg-a-commune" libelle="Commune".to_string() valeur=commune/>
            <ChampTexte id="stg-a-pays" libelle="Pays (code à deux lettres)".to_string() valeur=pays/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| adresse_ouverte.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=etat_ouvert titre="Changer l'état de l'organisme".to_string() id="stg-etat".to_string()>
            <p>"« Déconseillé » exige un motif codé. « Interdit » est une décision de la direction. Le texte libre est court et ne vise jamais une personne nommément."</p>
            <Selection id="stg-e-etat" libelle="État".to_string() valeur=nouvel_etat options=options(&ETATS_ORGANISME) requis=true/>
            <Selection id="stg-e-motif" libelle="Motif".to_string() valeur=motif_code options=motifs/>
            <ChampTexte id="stg-e-texte" libelle="Précision (300 caractères)".to_string() valeur=motif_texte/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| etat_ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(changer)>"Changer l'état"</Bouton>
            </div>
        </Dialogue>
        <h2 class="stg-titre-section">"Sites"</h2>
        {move || match sites.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des sites…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| sites.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun site renseigné."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="stg-liste">
                    {l.into_iter().map(|s| view! { <LigneSite s=s ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
        {move || gerer().then(|| view! { <NouveauSite organisme=id ecriture=ecriture/> })}
        {move || gerer().then(|| view! { <Contacts organisme=id version=version ecriture=ecriture/> })}
        {
            let pays = o.pays.clone();
            let sans_siret = o.siret.is_none();
            move || (gerer() && sans_siret).then(|| view! {
                <super::mobilite::BlocEtranger id=id version=v pays=pays.clone() ecriture=ecriture/>
            })
        }
        {move || gerer().then(|| view! { <super::pilotage::BlocSollicitations organisme=id ecriture=ecriture/> })}
    }
}

// ═══════════════════════════════════ Sites ═══════════════════════════════════

#[component]
fn LigneSite(s: SiteStageDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = s.id;
    let v = s.version;
    let ouvert = RwSignal::new(false);
    let libelle = RwSignal::new(s.libelle.clone());
    let l1 = RwSignal::new(s.adresse_ligne1.clone());
    let l2 = RwSignal::new(s.adresse_ligne2.clone().unwrap_or_default());
    let cp = RwSignal::new(s.code_postal.clone());
    let commune = RwSignal::new(s.commune.clone());
    let pays = RwSignal::new(s.pays.clone());
    let enregistrer = move |_| match corps_site(
        Some(v),
        &libelle.get(),
        &l1.get(),
        &l2.get(),
        &cp.get(),
        &commune.get(),
        &pays.get(),
    ) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .stages_modifier_site(id, &corps)
                    .await
                    .map(|_| "Site modifié.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    view! {
        <li class="stg-carte">
            <p><strong>{s.libelle.clone()}</strong></p>
            <p class="texte-attenue">{format!("{}, {} {}, {}", s.adresse_ligne1, s.code_postal, s.commune, s.pays)}</p>
            {move || moteur.get().a("stages.organismes.gerer").then(|| view! {
                <div class="stg-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Modifier le site"</Bouton>
                </div>
            })}
            <Dialogue ouvert=ouvert titre=format!("Modifier le site : {}", s.libelle) id=format!("stg-site-{id}")>
                <ChampTexte id=format!("stg-s-libelle-{id}") libelle="Nom du site".to_string() valeur=libelle requis=true/>
                <ChampTexte id=format!("stg-s-l1-{id}") libelle="Adresse".to_string() valeur=l1 requis=true/>
                <crate::noyau::adresse::SuggestionAdresse voie=l1 code=cp commune=commune/>
                <ChampTexte id=format!("stg-s-l2-{id}") libelle="Complément".to_string() valeur=l2/>
                <ChampTexte id=format!("stg-s-cp-{id}") libelle="Code postal".to_string() valeur=cp requis=true/>
                <ChampTexte id=format!("stg-s-commune-{id}") libelle="Commune".to_string() valeur=commune requis=true/>
                <ChampTexte id=format!("stg-s-pays-{id}") libelle="Pays (code à deux lettres)".to_string() valeur=pays/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
                </div>
            </Dialogue>
        </li>
    }
}

#[component]
fn NouveauSite(organisme: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let libelle = RwSignal::new(String::new());
    let l1 = RwSignal::new(String::new());
    let l2 = RwSignal::new(String::new());
    let cp = RwSignal::new(String::new());
    let commune = RwSignal::new(String::new());
    let pays = RwSignal::new("FR".to_string());
    let ajouter = move |_| match corps_site(
        None,
        &libelle.get(),
        &l1.get(),
        &l2.get(),
        &cp.get(),
        &commune.get(),
        &pays.get(),
    ) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .stages_creer_site(organisme, &corps)
                    .await
                    .map(|_| "Site ajouté.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    view! {
        <div class="stg-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Ajouter un site"</Bouton>
        </div>
        <Dialogue ouvert=ouvert titre="Ajouter un site".to_string() id="stg-site-nouveau".to_string()>
            <ChampTexte id="stg-sn-libelle" libelle="Nom du site".to_string() valeur=libelle requis=true/>
            <ChampTexte id="stg-sn-l1" libelle="Adresse".to_string() valeur=l1 requis=true/>
            <crate::noyau::adresse::SuggestionAdresse voie=l1 code=cp commune=commune/>
            <ChampTexte id="stg-sn-l2" libelle="Complément".to_string() valeur=l2/>
            <ChampTexte id="stg-sn-cp" libelle="Code postal".to_string() valeur=cp requis=true/>
            <ChampTexte id="stg-sn-commune" libelle="Commune".to_string() valeur=commune requis=true/>
            <ChampTexte id="stg-sn-pays" libelle="Pays (code à deux lettres)".to_string() valeur=pays/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(ajouter)>"Ajouter"</Bouton>
            </div>
        </Dialogue>
    }
}

// ═══════════════════════════════════ Contacts ═══════════════════════════════════

#[component]
fn Contacts(organisme: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let contacts = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().stages_contacts(organisme).await }
    });
    view! {
        <h2 class="stg-titre-section">"Contacts"</h2>
        <p class="texte-attenue">
            "Des personnes extérieures à l'établissement : visibles des seuls responsables du carnet. Un signataire a besoin d'une adresse électronique."
        </p>
        {move || match contacts.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des contacts…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| contacts.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun contact renseigné."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="stg-liste">
                    {l.into_iter().map(|c| view! { <LigneContact c=c ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <FormulaireContact organisme=organisme contact=None ecriture=ecriture/>
    }
}

#[component]
fn LigneContact(c: ContactStageDto, ecriture: Ecriture) -> impl IntoView {
    let id = c.id;
    let v = c.version;
    let desactiver = move |_| {
        ecriture.lancer(async move {
            session::client()
                .stages_desactiver_contact(id, v)
                .await
                .map(|()| "Contact désactivé.".to_string())
        });
    };
    let roles = roles_contact(c.est_tuteur, c.est_signataire, c.est_rh);
    let nom = format!("{} {}", c.prenom, c.nom);
    let libelle_desactiver = format!("Désactiver le contact {nom}");
    view! {
        <li class="stg-carte">
            <p>
                <strong>{nom.clone()}</strong>" "
                {roles.into_iter().map(|r| view! { <Badge libelle=r ton=TonEtat::Info/> }).collect_view()}
                {(!c.actif).then(|| view! { <Badge libelle="Désactivé" ton=TonEtat::Neutre/> })}
            </p>
            {c.fonction.clone().map(|f| view! { <p class="texte-attenue">{f}</p> })}
            {c.email.clone().map(|e| view! { <p>{e}</p> })}
            {c.telephone.clone().map(|t| view! { <p>{t}</p> })}
            {c.actif.then(|| view! {
                <div class="stg-actions">
                    <FormulaireContact organisme=c.entreprise_id contact=Some(c.clone()) ecriture=ecriture/>
                    <Bouton variante=Variante::Secondaire libelle_accessible=libelle_desactiver on_click=Callback::new(desactiver)>"Désactiver"</Bouton>
                </div>
            })}
        </li>
    }
}

#[component]
fn FormulaireContact(
    organisme: Uuid,
    contact: Option<ContactStageDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let nouveau = contact.is_none();
    let (id_c, version) = contact
        .as_ref()
        .map_or((None, None), |c| (Some(c.id), Some(c.version)));
    let champ = |f: fn(&ContactStageDto) -> Option<String>| {
        RwSignal::new(contact.as_ref().and_then(f).unwrap_or_default())
    };
    let nom = RwSignal::new(contact.as_ref().map(|c| c.nom.clone()).unwrap_or_default());
    let prenom = RwSignal::new(
        contact
            .as_ref()
            .map(|c| c.prenom.clone())
            .unwrap_or_default(),
    );
    let fonction = champ(|c| c.fonction.clone());
    let email = champ(|c| c.email.clone());
    let telephone = champ(|c| c.telephone.clone());
    let tuteur = RwSignal::new(contact.as_ref().is_some_and(|c| c.est_tuteur));
    let signataire = RwSignal::new(contact.as_ref().is_some_and(|c| c.est_signataire));
    let rh = RwSignal::new(contact.as_ref().is_some_and(|c| c.est_rh));
    let suffixe = id_c.map_or_else(|| "nouveau".to_string(), |i| i.to_string());
    let enregistrer = move |_| {
        let s = SaisieContact {
            nom: nom.get(),
            prenom: prenom.get(),
            fonction: fonction.get(),
            email: email.get(),
            telephone: telephone.get(),
            est_tuteur: tuteur.get(),
            est_signataire: signataire.get(),
            est_rh: rh.get(),
        };
        match corps_contact(version, &s) {
            Ok(corps) => {
                ouvert.set(false);
                ecriture.lancer(async move {
                    match id_c {
                        Some(i) => session::client()
                            .stages_modifier_contact(i, &corps)
                            .await
                            .map(|_| "Contact modifié.".to_string()),
                        None => session::client()
                            .stages_creer_contact(organisme, &corps)
                            .await
                            .map(|_| "Contact ajouté.".to_string()),
                    }
                });
            }
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
        }
    };
    let (bouton, titre) = if nouveau {
        ("Ajouter un contact", "Ajouter un contact")
    } else {
        ("Modifier", "Modifier le contact")
    };
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>{bouton}</Bouton>
        <Dialogue ouvert=ouvert titre=titre.to_string() id=format!("stg-contact-{suffixe}")>
            <ChampTexte id=format!("stg-c-nom-{suffixe}") libelle="Nom".to_string() valeur=nom requis=true/>
            <ChampTexte id=format!("stg-c-prenom-{suffixe}") libelle="Prénom".to_string() valeur=prenom requis=true/>
            <ChampTexte id=format!("stg-c-fonction-{suffixe}") libelle="Fonction".to_string() valeur=fonction/>
            <ChampTexte id=format!("stg-c-email-{suffixe}") libelle="Adresse électronique".to_string() valeur=email genre="email"/>
            <ChampTexte id=format!("stg-c-tel-{suffixe}") libelle="Téléphone".to_string() valeur=telephone genre="tel"/>
            <Case id=format!("stg-c-tuteur-{suffixe}") libelle="Tuteur de stage" coche=tuteur/>
            <Case id=format!("stg-c-signataire-{suffixe}") libelle="Signataire de la convention" coche=signataire/>
            <Case id=format!("stg-c-rh-{suffixe}") libelle="Ressources humaines" coche=rh/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
            </div>
        </Dialogue>
    }
}
