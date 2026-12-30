//! Sites, bâtiments et salles de l'établissement (socle 5, lot S2, STR-05 à STR-07) : `/web/structure/salles`.
//! Lecture : `referentiel.lire` ; écriture : `referentiel.gerer`. Le serveur reste l'autorité (rattachements,
//! fermeture refusée tant qu'une salle ou un créneau d'emploi du temps l'utilise, import CSV rejeté ligne à ligne) ;
//! l'écran n'applique aucune règle de structure : il dit d'avance ce que le serveur refuserait et affiche sa réponse.

mod indisponibilites;
mod lieux;
pub mod modele;

use ent_types::structure::{BatimentDto, SalleDetailDto, SiteDetailDto};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, ChampTexte, Dialogue, EnTetePage, EtatVide, Niveau,
    Selection, Squelette, Taille, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;
use modele::{
    controler_import, date_fermeture, emplacement, fermeture_site_possible, import_possible,
    libelle_pmr, libelle_type, modification_site, options_filtre_sites, options_sites,
    options_tri_etat, options_types, phrase_rapport, phrase_rejet, phrase_salle, saisie_salle,
    FormSalle, FormSite, COLONNES_IMPORT,
};

#[component]
pub fn PageStructureLieux() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Sites, bâtiments et salles"/>
        <EnTetePage
            surtitre="Établissement".to_string()
            titre="Sites, bâtiments et salles".to_string()
            sous_titre="Où se déroulent les cours : sites, bâtiments, salles, équipements.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            // Tant que le moteur n'a pas répondu, rien n'est proposé ; le serveur refuserait de toute façon.
            Some(Ok(_)) if !moteur.get().peut_lire_referentiel() => {
                view! { <AccesRefuse message="Les sites et les salles sont réservés à la direction et au secrétariat."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

/// Ce que la boîte de fermeture va fermer.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Fermeture {
    Site(Uuid, String),
    Batiment(Uuid, String),
    Salle(Uuid, String),
    Lieu(Uuid, String),
}

impl Fermeture {
    fn phrase(&self) -> String {
        match self {
            Fermeture::Site(_, n) => format!("Fermer le site « {n} » ?"),
            Fermeture::Batiment(_, n) => format!("Fermer le bâtiment « {n} » ?"),
            Fermeture::Salle(_, n) => format!("Fermer la salle « {n} » ?"),
            Fermeture::Lieu(_, n) => format!("Fermer le lieu « {n} » ?"),
        }
    }

    fn rappel(&self) -> &'static str {
        match self {
            Fermeture::Site(..) => "Le site ne peut plus recevoir de salle. Le serveur refuse tant qu'une salle y est ouverte ; un site fermé peut être rouvert.",
            Fermeture::Batiment(..) => "Le bâtiment ne peut plus recevoir de salle.",
            Fermeture::Lieu(..) => "Le lieu ne peut plus être choisi. Le serveur refuse tant qu'un créneau d'emploi du temps s'y tient.",
            Fermeture::Salle(..) => "La salle ne peut plus être utilisée. Le serveur refuse tant qu'un créneau d'emploi du temps l'occupe. Une salle fermée ne se rouvre pas et son code reste réservé.",
        }
    }
}

/// Contexte commun aux sections : écriture, droit d'écrire, fermeture en attente.
#[derive(Clone, Copy)]
struct Commun {
    ecriture: Ecriture,
    gerer: Signal<bool>,
    a_fermer: RwSignal<Option<Fermeture>>,
    ouvert: RwSignal<bool>,
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let filtre_site = RwSignal::new(String::new());
    let inclure_fermees = RwSignal::new(false);
    let sites = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().structure_sites().await }
    });
    let batiments = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().structure_batiments(None).await }
    });
    let salles = LocalResource::new(move || {
        let _ = version.get();
        let site = Uuid::parse_str(&filtre_site.get()).ok();
        let fermees = inclure_fermees.get();
        async move { session::client().structure_salles(site, fermees).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let salle_choisie = RwSignal::new(String::new());
    let commun = Commun {
        ecriture,
        gerer: Signal::derive(move || moteur.get().peut_gerer_referentiel()),
        a_fermer: RwSignal::new(None),
        ouvert: RwSignal::new(false),
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match (sites.get(), batiments.get()) {
            (None, _) | (_, None) => view! { <Squelette lignes=4 libelle="Chargement des sites…"/> }.into_any(),
            (Some(Err(e)), _) | (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| { sites.refetch(); batiments.refetch(); })/> }.into_any(),
            (Some(Ok(s)), Some(Ok(b))) => view! {
                <SectionSites sites=s.clone() batiments=b commun=commun/>
                <SectionSalles sites=s filtre_site=filtre_site inclure_fermees=inclure_fermees salles=salles commun=commun/>
            }.into_any(),
        }}
        {move || salles.get().and_then(Result::ok).map(|l| view! { <indisponibilites::SectionIndisponibilites salles=l commun=commun salle=salle_choisie/> })}
        <lieux::SectionLieux version=version commun=commun/>
        {move || commun.gerer.get().then(|| view! { <SectionImport commun=commun/> })}
        <BoiteFermeture commun=commun/>
    }
}

#[component]
fn BoiteFermeture(commun: Commun) -> impl IntoView {
    let date = RwSignal::new(String::new());
    let confirmer = move |_| {
        let (Some(f), Ok(jour)) = (
            commun.a_fermer.get_untracked(),
            date_fermeture(&date.get_untracked()),
        ) else {
            commun
                .ecriture
                .erreur
                .set(Some("Indiquez la date de fermeture.".to_string()));
            return;
        };
        commun.ouvert.set(false);
        commun.ecriture.lancer(async move {
            let client = session::client();
            match f {
                Fermeture::Site(id, n) => {
                    client.structure_fermer_site(id, jour).await?;
                    Ok(format!("Site « {n} » fermé."))
                }
                Fermeture::Batiment(id, n) => {
                    client.structure_fermer_batiment(id, jour).await?;
                    Ok(format!("Bâtiment « {n} » fermé."))
                }
                Fermeture::Salle(id, n) => {
                    client.structure_fermer_salle(id, jour).await?;
                    Ok(format!("Salle « {n} » fermée."))
                }
                Fermeture::Lieu(id, n) => {
                    client.structure_fermer_lieu(id, jour).await?;
                    Ok(format!("Lieu « {n} » fermé."))
                }
            }
        });
    };
    view! {
        <Dialogue ouvert=commun.ouvert titre="Fermer" id="stl-fermer">
            <p>{move || commun.a_fermer.get().map(|f| f.phrase()).unwrap_or_default()}</p>
            <ChampTexte id="stl-fermer-date" libelle="Date de fermeture" valeur=date genre="date" requis=true/>
            <p class="confirmation__rappel"><strong>{move || commun.a_fermer.get().map(|f| f.rappel()).unwrap_or_default()}</strong></p>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| commun.ouvert.set(false))>"Annuler"</Bouton>
                <Bouton variante=Variante::Danger on_click=Callback::new(confirmer)>"Fermer"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn SectionSites(
    sites: Vec<SiteDetailDto>,
    batiments: Vec<BatimentDto>,
    commun: Commun,
) -> impl IntoView {
    view! {
        <section class="stl-section" aria-labelledby="stl-sites">
            <h2 id="stl-sites" class="vs-section-titre">"Sites et bâtiments"</h2>
            {if sites.is_empty() {
                view! { <EtatVide titre="Aucun site" message="Aucun site n'est encore déclaré pour cet établissement."/> }.into_any()
            } else {
                view! {
                    <ul class="stl-sites">
                        {sites.into_iter().map(|s| {
                            let bats: Vec<BatimentDto> = batiments.iter().filter(|b| b.site_id == s.id).cloned().collect();
                            view! { <CarteSite site=s batiments=bats commun=commun/> }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn CarteSite(site: SiteDetailDto, batiments: Vec<BatimentDto>, commun: Commun) -> impl IntoView {
    let id = site.id;
    let nom = site.libelle.clone();
    let ferme = site.ferme_le;
    let edition = RwSignal::new(false);
    let form = FormSite::depuis(&site);
    let libelle = RwSignal::new(form.libelle.clone());
    let adresse = RwSignal::new(form.adresse.clone());
    let uai = RwSignal::new(form.uai.clone());
    let avant = StoredValue::new(site.clone());
    let enregistrer = move |_| {
        let f = FormSite {
            libelle: libelle.get_untracked(),
            adresse: adresse.get_untracked(),
            uai: uai.get_untracked(),
        };
        match modification_site(&avant.get_value(), &f) {
            Err(m) => commun.ecriture.erreur.set(Some(m)),
            Ok(None) => edition.set(false),
            Ok(Some(modif)) => {
                commun.ecriture.lancer(async move {
                    let s = session::client()
                        .structure_modifier_site(id, &modif)
                        .await?;
                    edition.try_set(false);
                    Ok(format!("Site « {} » mis à jour.", s.libelle))
                });
            }
        }
    };
    let impossible = fermeture_site_possible(&site).err();
    let nom_fermer = nom.clone();
    let nom_rouvrir = nom.clone();
    let ouvertes = site.nb_salles_ouvertes;
    view! {
        <li class="stl-site" aria-label=nom.clone()>
            <div class="stl-site__tete">
                <strong>{nom.clone()}</strong>
                <span class="texte-attenue">{site.code.clone()}</span>
                {match ferme {
                    Some(d) => view! { <Badge libelle=format!("Fermé le {}", date_longue(d).to_lowercase()) ton=TonEtat::Neutre/> }.into_any(),
                    None => view! { <Badge libelle="Ouvert" ton=TonEtat::Ok/> }.into_any(),
                }}
            </div>
            <p class="texte-attenue">
                {site.adresse.clone().unwrap_or_else(|| "Adresse non renseignée".to_string())}
                {site.uai.clone().map(|u| format!(" · UAI {u}"))}
                {format!(" · {ouvertes} salle{} ouverte{}", if ouvertes > 1 { "s" } else { "" }, if ouvertes > 1 { "s" } else { "" })}
            </p>
            <ul class="stl-batiments">
                {batiments.into_iter().map(|b| view! { <LigneBatiment batiment=b commun=commun/> }).collect_view()}
            </ul>
            {move || commun.gerer.get().then(|| {
                let nom_fermer = nom_fermer.clone();
                let nom_rouvrir = nom_rouvrir.clone();
                let impossible = impossible.clone();
                view! {
                    <div class="stl-actions">
                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=format!("Modifier le site {nom_fermer}") on_click=Callback::new(move |_| edition.update(|e| *e = !*e))>"Modifier"</Bouton>
                        {if ferme.is_some() {
                            view! {
                                <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=format!("Rouvrir le site {nom_rouvrir}")
                                    on_click=Callback::new(move |_| {
                                        let nom = nom_rouvrir.clone();
                                        commun.ecriture.lancer(async move {
                                            session::client().structure_rouvrir_site(id).await?;
                                            Ok(format!("Site « {nom} » rouvert."))
                                        });
                                    })>"Rouvrir"</Bouton>
                            }.into_any()
                        } else {
                            let motif = impossible.clone();
                            view! {
                                <Bouton variante=Variante::Danger taille=Taille::Compacte libelle_accessible=format!("Fermer le site {nom_fermer}")
                                    desactive=impossible.is_some()
                                    on_click=Callback::new(move |_| {
                                        commun.a_fermer.set(Some(Fermeture::Site(id, nom_fermer.clone())));
                                        commun.ouvert.set(true);
                                    })>"Fermer"</Bouton>
                                {motif.map(|m| view! { <span class="texte-attenue">{m}</span> })}
                            }.into_any()
                        }}
                    </div>
                    <AjoutBatiment site=id commun=commun/>
                }
            })}
            {move || edition.get().then(|| view! {
                <fieldset class="stl-champs">
                    <legend>"Modifier le site"</legend>
                    <ChampTexte id=format!("stl-site-libelle-{id}") libelle="Libellé" valeur=libelle requis=true/>
                    <ChampTexte id=format!("stl-site-adresse-{id}") libelle="Adresse" valeur=adresse/>
                    <ChampTexte id=format!("stl-site-uai-{id}") libelle="Numéro UAI" valeur=uai aide="8 caractères, ex. 0761234A. Vide : efface."/>
                    <div class="stl-actions">
                        <Bouton variante=Variante::Primaire on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| edition.set(false))>"Annuler"</Bouton>
                    </div>
                </fieldset>
            })}
        </li>
    }
}

#[component]
fn LigneBatiment(batiment: BatimentDto, commun: Commun) -> impl IntoView {
    let id = batiment.id;
    let nom = format!("{} ({})", batiment.libelle, batiment.code);
    let ferme = batiment.ferme_le;
    let nom_bouton = nom.clone();
    view! {
        <li class="stl-batiment">
            <span>{nom.clone()}</span>
            {ferme.map(|d| view! { <Badge libelle=format!("Fermé le {}", date_longue(d).to_lowercase()) ton=TonEtat::Neutre/> })}
            {move || (commun.gerer.get() && ferme.is_none()).then(|| {
                let nom = nom_bouton.clone();
                view! {
                    <Bouton variante=Variante::Discret taille=Taille::Compacte libelle_accessible=format!("Fermer le bâtiment {nom}")
                        on_click=Callback::new(move |_| {
                            commun.a_fermer.set(Some(Fermeture::Batiment(id, nom.clone())));
                            commun.ouvert.set(true);
                        })>"Fermer"</Bouton>
                }
            })}
        </li>
    }
}

#[component]
fn AjoutBatiment(site: Uuid, commun: Commun) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let ajouter = move |_| {
        let (c, l) = (
            code.get_untracked().trim().to_string(),
            libelle.get_untracked().trim().to_string(),
        );
        if c.is_empty() || l.is_empty() {
            commun.ecriture.erreur.set(Some(
                "Indiquez le code et le libellé du bâtiment.".to_string(),
            ));
            return;
        }
        commun.ecriture.lancer(async move {
            let b = session::client()
                .structure_creer_batiment(site, &c, &l)
                .await?;
            code.try_set(String::new());
            libelle.try_set(String::new());
            Ok(format!("Bâtiment « {} » ajouté.", b.libelle))
        });
    };
    view! {
        <details class="stl-ajout">
            <summary>"Ajouter un bâtiment"</summary>
            <div class="stl-champs">
                <ChampTexte id=format!("stl-bat-code-{site}") libelle="Code" valeur=code/>
                <ChampTexte id=format!("stl-bat-libelle-{site}") libelle="Libellé" valeur=libelle/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter)>"Ajouter"</Bouton>
            </div>
        </details>
    }
}

/// Mode du formulaire de salle.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ModeSalle {
    Creer,
    Modifier(Box<SalleDetailDto>),
}

#[component]
fn SectionSalles(
    sites: Vec<SiteDetailDto>,
    filtre_site: RwSignal<String>,
    inclure_fermees: RwSignal<bool>,
    salles: LocalResource<Result<Vec<SalleDetailDto>, ent_web_api::ApiError>>,
    commun: Commun,
) -> impl IntoView {
    let mode = RwSignal::new(None::<ModeSalle>);
    let options_filtre = options_filtre_sites(&sites);
    let stock_sites = StoredValue::new(sites);
    view! {
        <section class="stl-section" aria-labelledby="stl-salles">
            <h2 id="stl-salles" class="vs-section-titre">"Salles"</h2>
            <div class="stl-filtres">
                <Selection id="stl-filtre-site" libelle="Site" valeur=filtre_site options=options_filtre/>
                <Case id="stl-fermees" libelle="Afficher les salles fermées" coche=inclure_fermees/>
                {move || commun.gerer.get().then(|| view! {
                    <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| mode.set(Some(ModeSalle::Creer)))>"Ajouter une salle"</Bouton>
                })}
            </div>
            {move || mode.get().map(|m| view! { <FormulaireSalle mode=m sites=stock_sites.get_value() mode_signal=mode commun=commun/> })}
            {move || match salles.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des salles…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salles.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune salle" message="Aucune salle ne correspond à ce filtre."/> }.into_any(),
                Some(Ok(l)) => view! { <TableSalles salles=l mode=mode commun=commun/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn TableSalles(
    salles: Vec<SalleDetailDto>,
    mode: RwSignal<Option<ModeSalle>>,
    commun: Commun,
) -> impl IntoView {
    view! {
        <div class="stl-table-conteneur">
            <table class="stl-table">
                <caption class="ui-sr">"Salles de l'établissement"</caption>
                <thead>
                    <tr>
                        <th scope="col">"Salle"</th>
                        <th scope="col">"Emplacement"</th>
                        <th scope="col">"Type"</th>
                        <th scope="col">"Places"</th>
                        <th scope="col">"Équipements"</th>
                        <th scope="col">"État"</th>
                        <th scope="col"><span class="ui-sr">"Actions"</span></th>
                    </tr>
                </thead>
                <tbody>
                    {salles.into_iter().map(|s| view! { <LigneSalle salle=s mode=mode commun=commun/> }).collect_view()}
                </tbody>
            </table>
        </div>
    }
}

#[component]
fn LigneSalle(
    salle: SalleDetailDto,
    mode: RwSignal<Option<ModeSalle>>,
    commun: Commun,
) -> impl IntoView {
    let id = salle.id;
    let phrase = phrase_salle(&salle);
    let nom = format!("{} ({})", salle.libelle, salle.code);
    let ferme = salle.ferme_le;
    let sans_site = salle.sans_site;
    let a_modifier = StoredValue::new(salle.clone());
    let nom_fermer = nom.clone();
    view! {
        <tr aria-label=phrase>
            <th scope="row">
                <span>{salle.libelle.clone()}</span>
                <span class="texte-attenue">{format!(" {}", salle.code)}</span>
            </th>
            <td>{emplacement(&salle)}{sans_site.then(|| view! { <Badge libelle="À rattacher" ton=TonEtat::Avertissement/> })}</td>
            <td>{libelle_type(&salle.type_salle)}</td>
            <td>{salle.capacite.map(|c| c.to_string()).unwrap_or_else(|| "—".to_string())}</td>
            <td>
                {if salle.equipements.is_empty() { "—".to_string() } else { salle.equipements.join(", ") }}
                <span class="texte-attenue">{format!(" · {}", libelle_pmr(salle.accessible_pmr))}</span>
            </td>
            <td>
                {match ferme {
                    Some(d) => view! { <Badge libelle=format!("Fermée le {}", date_longue(d).to_lowercase()) ton=TonEtat::Neutre/> }.into_any(),
                    None => view! { <Badge libelle=if salle.reservable { "Réservable" } else { "Non réservable" } ton=TonEtat::Ok/> }.into_any(),
                }}
            </td>
            <td>
                {move || (commun.gerer.get() && ferme.is_none()).then(|| {
                    let nom = nom_fermer.clone();
                    view! {
                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=format!("Modifier la salle {nom}")
                            on_click=Callback::new(move |_| mode.set(Some(ModeSalle::Modifier(Box::new(a_modifier.get_value())))))>"Modifier"</Bouton>
                        <Bouton variante=Variante::Danger taille=Taille::Compacte libelle_accessible=format!("Fermer la salle {nom}")
                            on_click=Callback::new({
                                let nom = nom.clone();
                                move |_| {
                                    commun.a_fermer.set(Some(Fermeture::Salle(id, nom.clone())));
                                    commun.ouvert.set(true);
                                }
                            })>"Fermer"</Bouton>
                    }
                })}
            </td>
        </tr>
    }
}

#[component]
fn FormulaireSalle(
    mode: ModeSalle,
    sites: Vec<SiteDetailDto>,
    mode_signal: RwSignal<Option<ModeSalle>>,
    commun: Commun,
) -> impl IntoView {
    let (initial, edition) = match &mode {
        ModeSalle::Creer => (FormSalle::vierge(), None),
        ModeSalle::Modifier(s) => (FormSalle::depuis(s), Some((**s).clone())),
    };
    let lieu_id = edition.as_ref().and_then(|s| s.lieu_id);
    let en_edition = edition.is_some();
    let id_edition = edition.as_ref().map(|s| s.id);
    let titre = if edition.is_some() {
        "Modifier la salle"
    } else {
        "Ajouter une salle"
    };
    let code = RwSignal::new(initial.code);
    let libelle = RwSignal::new(initial.libelle);
    let site_initial = initial.site.clone();
    let site = RwSignal::new(initial.site);
    let batiment = RwSignal::new(initial.batiment);
    let etage = RwSignal::new(initial.etage);
    let type_salle = RwSignal::new(initial.type_salle);
    let capacite = RwSignal::new(initial.capacite);
    let equipements = RwSignal::new(initial.equipements);
    let pmr = RwSignal::new(initial.pmr);
    let reservable = RwSignal::new(initial.reservable);
    // Changer de site vide le bâtiment : il appartenait à l'ancien.
    Effect::new(move |precedent: Option<String>| {
        let courant = site.get();
        if precedent.is_some_and(|p| p != courant) {
            batiment.set(String::new());
        }
        courant
    });
    // Les bâtiments d'un site se lisent à la demande : le choix du site recharge la liste.
    let batiments = LocalResource::new(move || {
        let s = Uuid::parse_str(&site.get()).ok();
        async move {
            match s {
                Some(s) => session::client().structure_batiments(Some(s)).await,
                None => Ok(Vec::new()),
            }
        }
    });
    let enregistrer = move |_| {
        let f = FormSalle {
            code: code.get_untracked(),
            libelle: libelle.get_untracked(),
            site: site.get_untracked(),
            batiment: batiment.get_untracked(),
            etage: etage.get_untracked(),
            type_salle: type_salle.get_untracked(),
            capacite: capacite.get_untracked(),
            equipements: equipements.get_untracked(),
            pmr: pmr.get_untracked(),
            reservable: reservable.get_untracked(),
        };
        let saisie = match saisie_salle(&f, lieu_id) {
            Ok(s) => s,
            Err(m) => {
                commun.ecriture.erreur.set(Some(m));
                return;
            }
        };
        // Le formulaire ne se ferme qu'au succès : un refus (code déjà pris…) garde la saisie.
        commun.ecriture.lancer(async move {
            let client = session::client();
            let s = match id_edition {
                Some(id) => client.structure_modifier_salle(id, &saisie).await?,
                None => client.structure_creer_salle(&saisie).await?,
            };
            mode_signal.try_set(None);
            Ok(format!("Salle « {} » enregistrée.", s.libelle))
        });
    };
    view! {
        <fieldset class="stl-champs">
            <legend>{titre}</legend>
            <ChampTexte id="stl-salle-code" libelle="Code" valeur=code requis=true desactive=en_edition aide="Mis en majuscules par le serveur ; 32 caractères au plus ; ne change plus après la création."/>
            <ChampTexte id="stl-salle-libelle" libelle="Libellé" valeur=libelle requis=true/>
            <Selection id="stl-salle-site" libelle="Site" valeur=site options=options_sites(&sites, &site_initial) requis=true/>
            {move || {
                let mut opts = vec![(String::new(), "Aucun".to_string())];
                if let Some(Ok(l)) = batiments.get() {
                    opts.extend(l.into_iter().filter(|b| b.ferme_le.is_none()).map(|b| (b.id.to_string(), format!("{} ({})", b.libelle, b.code))));
                }
                view! { <Selection id="stl-salle-batiment" libelle="Bâtiment" valeur=batiment options=opts/> }
            }}
            <ChampTexte id="stl-salle-etage" libelle="Étage" valeur=etage/>
            <Selection id="stl-salle-type" libelle="Type de salle" valeur=type_salle options=options_types()/>
            <ChampTexte id="stl-salle-capacite" libelle="Nombre de places" valeur=capacite genre="number" inputmode="numeric"/>
            <ChampTexte id="stl-salle-equipements" libelle="Équipements" valeur=equipements aide="Séparés par des virgules : TNI, hotte, 24 postes."/>
            <Selection id="stl-salle-pmr" libelle="Accessible aux personnes à mobilité réduite" valeur=pmr options=options_tri_etat("Non renseigné")/>
            <Selection id="stl-salle-reservable" libelle="Réservable" valeur=reservable options=options_tri_etat("Selon le réglage de l'établissement")/>
            <div class="stl-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| mode_signal.set(None))>"Annuler"</Bouton>
            </div>
        </fieldset>
    }
}

#[component]
fn SectionImport(commun: Commun) -> impl IntoView {
    let csv = RwSignal::new(String::new());
    let rapport = RwSignal::new(None::<ent_types::structure::RapportImportSallesDto>);
    let texte_apercu = RwSignal::new(String::new());
    let verifier = move |_| {
        let t = csv.get_untracked();
        if let Err(m) = controler_import(&t) {
            commun.ecriture.erreur.set(Some(m));
            return;
        }
        commun.ecriture.lancer(async move {
            let r = session::client()
                .structure_importer_salles(&t, true)
                .await?;
            let phrase = phrase_rapport(&r);
            texte_apercu.set(t);
            rapport.set(Some(r));
            Ok(phrase)
        });
    };
    let importer = move |_| {
        let t = csv.get_untracked();
        if !import_possible(
            rapport.get_untracked().as_ref(),
            &texte_apercu.get_untracked(),
            &t,
        ) {
            commun.ecriture.erreur.set(Some(
                "Vérifiez d'abord ce texte : l'import n'est possible qu'après un aperçu sans rejet.".to_string(),
            ));
            return;
        }
        commun.ecriture.lancer(async move {
            let r = session::client()
                .structure_importer_salles(&t, false)
                .await?;
            let phrase = phrase_rapport(&r);
            rapport.set(Some(r));
            Ok(phrase)
        });
    };
    view! {
        <section class="stl-section" aria-labelledby="stl-import">
            <h2 id="stl-import" class="vs-section-titre">"Importer des salles (CSV)"</h2>
            <p class="texte-attenue">
                {format!("En-tête obligatoire, colonnes reconnues : {COLONNES_IMPORT}. Le site, le bâtiment et le lieu doivent déjà exister (par leur code) ; une salle déjà connue (même code) est mise à jour, une cellule vide conserve la valeur existante.")}
            </p>
            <ZoneTexte id="stl-import-csv" libelle="Contenu du fichier" valeur=csv/>
            <div class="stl-actions">
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || commun.ecriture.en_cours.get()) on_click=Callback::new(verifier)>"Vérifier (aperçu)"</Bouton>
                <Bouton
                    variante=Variante::Primaire
                    desactive=Signal::derive(move || commun.ecriture.en_cours.get() || !import_possible(rapport.get().as_ref(), &texte_apercu.get(), &csv.get()))
                    on_click=Callback::new(importer)
                >
                    "Importer"
                </Bouton>
            </div>
            {move || rapport.get().map(|r| {
                let phrase = phrase_rapport(&r);
                let rejets = r.rejets.clone();
                view! {
                    <p role="status">{phrase}</p>
                    {(!rejets.is_empty()).then(|| view! {
                        <Alerte niveau=Niveau::Avertissement titre="Lignes rejetées">
                            <ul>{rejets.iter().map(|x| view! { <li>{phrase_rejet(x)}</li> }).collect_view()}</ul>
                        </Alerte>
                    })}
                }
            })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    /// Un refus du serveur garde la saisie : les formulaires se ferment ou se vident dans le futur, après le succès.
    #[test]
    fn un_formulaire_ne_se_ferme_qu_au_succes() {
        let source = include_str!("mod.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();
        for interdit in [
            "mode_signal.set(None);\n        commun.ecriture.lancer",
            "libelle.set(String::new());\n        commun.ecriture.lancer",
            "edition.set(false);\n                commun.ecriture.lancer",
        ] {
            assert!(!code.contains(interdit), "{interdit}");
        }
        assert!(code.contains("mode_signal.try_set(None)"));
    }
}
