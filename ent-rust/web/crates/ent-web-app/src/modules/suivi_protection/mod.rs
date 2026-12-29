//! Suivi social et protection de l'enfance (socle 36, SO1 et SO2).
//!
//! - `/web/suivi/protection` (personnel) : informations préoccupantes et signalements. **Les numéros d'urgence s'affichent avant tout
//!   formulaire** (R-SOC8). Un rédacteur voit ses dossiers et leur statut ; la cellule protection voit aussi les suites (le serveur
//!   décide : un dossier hors de portée est « introuvable »). Rédaction en versions ajoutées (corriger = ajouter), validation (session
//!   ouverte avec une passkey), décision sur l'information des titulaires, transmission, retours, clôture. ScolIA n'envoie rien.
//! - `/web/suivi/configuration` (personnel) : niveaux d'activation et cellule protection, déclaration d'un empêchement.
//!
//! Routes serveur : `ent-api/src/suivi_so1.rs` et `suivi_so2.rs`. Aucune entrée de menu n'est ajoutée ici (point chaud
//! `navigation.rs`) : elle viendra avec le lot de navigation, une fois la PR des examens versée.

mod accords_psy;
mod conservation;
mod demandes;
mod fonds_gestion;
mod fonds_social;
pub use conservation::PageConservation;
pub mod modele;
pub mod modele_social;
mod preoccupations;
mod psychologue;
pub mod reprise;
mod veille;
mod veille_suite;
pub use demandes::{PageDemandes, PageParler};
pub use fonds_social::{PageFondsSocial, PageMesAides};
pub use preoccupations::{PageFilePreoccupations, PagePreoccupations};
pub use psychologue::{PageCommunications, PagePsychologue};
pub use reprise::PageReprisePsy;
pub use veille::PageVeille;

use ent_web_api::{DossierDetailDto, DossierProtectionDto, RetourSaisieDto};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Variante, ZoneTexte,
};
use leptos::html::Input;
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::modules::cahier::fichiers::{lire_fichier_choisi, FichierChoisi, Lecture};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};
use modele::{
    controle_information, gestes, libelle_canal, libelle_destinataire, libelle_etat,
    libelle_motif_empechement, libelle_motif_non_information, libelle_nature,
    libelle_nature_retour, libelle_niveau, libelle_role_cercle, options_canal,
    options_motif_empechement, options_motif_non_information, options_nature,
    options_nature_retour, ton_etat, valider_date_retour, valider_texte, NUMEROS_URGENCE,
};

/// Garde « personnel » : le serveur décide du droit ; un refus est dit à l'écran.
#[component]
fn GardePersonnel(
    titre: &'static str,
    sous_titre: &'static str,
    children: ChildrenFn,
) -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        {move || match ctx.moi.get() {
            None => view! { <EnTetePage titre=titre.to_string()/><Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! {
                <EnTetePage titre=titre.to_string()/>
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/>
            }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! {
                <EnTetePage titre=titre.to_string()/>
                <AccesRefuse message="Cet écran est réservé au personnel de l'établissement."/>
            }.into_any(),
            Some(Ok(_)) => view! {
                <EnTetePage titre=titre.to_string() sous_titre=sous_titre.to_string()/>
                {children()}
            }.into_any(),
        }}
    }
}

/// R-SOC8 : numéros d'urgence, avant tout formulaire.
#[component]
fn DangerImmediat() -> impl IntoView {
    view! {
        <Alerte niveau=Niveau::Erreur titre="Danger immédiat : appelez d'abord, écrivez ensuite.">
            <ul>
                {NUMEROS_URGENCE.iter().map(|(n, l)| view! { <li><strong>{*n}</strong>{format!(" : {l}")}</li> }).collect_view()}
            </ul>
        </Alerte>
    }
}

// ── SO2 : protection ───────────────────────────────────────────────────────────────────────────
#[component]
pub fn PageProtection() -> impl IntoView {
    view! {
        <Title text="Protection de l'enfance"/>
        <GardePersonnel titre="Protection de l'enfance" sous_titre="Informations préoccupantes et signalements : rédaction, validation, transmission.">
            <DangerImmediat/>
            <ContenuProtection/>
        </GardePersonnel>
    }
}

#[component]
fn ContenuProtection() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let ouvert = RwSignal::new(None::<Uuid>);
    let dossiers = LocalResource::new(move || {
        version.get();
        async { session::client().protection_dossiers(None).await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <FormulaireOuverture ecriture=ecriture ouvert=ouvert/>
        {move || match dossiers.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des dossiers…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossiers.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun dossier" message="Aucune information préoccupante ni aucun signalement n'est ouvert à votre nom."/>
            }.into_any(),
            Some(Ok(l)) => view! { <ListeDossiers dossiers=l ouvert=ouvert/> }.into_any(),
        }}
        {move || ouvert.get().map(|id| view! { <DetailDossier id=id version=version ecriture=ecriture/> })}
    }
}

#[component]
fn FormulaireOuverture(ecriture: Ecriture, ouvert: RwSignal<Option<Uuid>>) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let nature = RwSignal::new("ip".to_string());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some((id, _)) = eleve.get_untracked() else {
            erreur.set(Some("Choisissez l'élève concerné.".to_string()));
            return;
        };
        erreur.set(None);
        let n = nature.get_untracked();
        ecriture.lancer(async move {
            let d = session::client().protection_ouvrir(id, &n).await?;
            ouvert.set(Some(d));
            Ok("Dossier ouvert. Rédigez maintenant le texte, en faits datés et propos entre guillemets.".to_string())
        });
        eleve.set(None);
    };
    view! {
        <section aria-labelledby="prot-ouvrir-titre">
            <h2 id="prot-ouvrir-titre">"Ouvrir un dossier"</h2>
            <form on:submit=soumettre novalidate=true>
                <Selection id="prot-nature" libelle="Démarche" valeur=nature options=options_nature() requis=true/>
                {move || match eleve.get() {
                    Some((_, nom)) => view! {
                        <p>{format!("Élève : {nom} ")}
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| eleve.set(None))>"Changer"</Bouton>
                        </p>
                    }.into_any(),
                    None => view! {
                        <RechercheEleve id="prot-eleve" libelle="Élève" on_choisir=Callback::new(move |(id, nom)| eleve.set(Some((id, nom))))/>
                    }.into_any(),
                }}
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Ouvrir le dossier"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn ListeDossiers(
    dossiers: Vec<DossierProtectionDto>,
    ouvert: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    view! {
        <section aria-labelledby="prot-liste-titre">
            <h2 id="prot-liste-titre">"Dossiers"</h2>
            <ul class="jvs-liste">
                {dossiers.into_iter().map(|d| {
                    let id = d.id;
                    view! {
                        <li class="jvs-ligne">
                            <h3>{libelle_nature(&d.nature)}</h3>
                            <Badge libelle=libelle_etat(&d.etat) ton=ton_etat(&d.etat)/>
                            <p>{format!("Ouvert le {} · {} version(s)", date_heure_paris(d.ouvert_le), d.versions)}</p>
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(Some(id)))>"Ouvrir"</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
    }
}

#[component]
fn DetailDossier(id: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let detail = LocalResource::new(move || {
        version.get();
        async move { session::client().protection_dossier(id).await }
    });
    view! {
        {move || match detail.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du dossier…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <CorpsDossier detail=d version=version ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn CorpsDossier(
    detail: DossierDetailDto,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let d = detail.dossier;
    let id = d.id;
    let information_faite = detail
        .suites
        .as_ref()
        .is_some_and(|s| s.information_titulaires.is_some());
    let g = gestes(&d.nature, &d.etat, d.derniere_validee, information_faite);
    let versions = LocalResource::new(move || {
        version.get();
        async move { session::client().protection_versions(id).await }
    });
    let texte = RwSignal::new(String::new());
    let erreur_texte = RwSignal::new(None::<String>);
    let nature = d.nature.clone();
    view! {
        <section aria-labelledby="prot-detail-titre">
            <h2 id="prot-detail-titre">{libelle_nature(&d.nature)}</h2>
            <Badge libelle=libelle_etat(&d.etat) ton=ton_etat(&d.etat)/>
            <p class="texte-attenue">"Le texte est chiffré. ScolIA n'envoie rien : la transmission consigne le moyen et la date."</p>
            {detail.suites.map(|s| view! {
                <div>
                    {s.information_titulaires.map(|i| view! {
                        <p>{if i == "informes" { "Titulaires informés.".to_string() } else {
                            format!("Titulaires non informés : {}.", s.motif_non_information.as_deref().map(libelle_motif_non_information).unwrap_or("motif non précisé"))
                        }}</p>
                    })}
                    {s.transmissions.into_iter().map(|t| view! {
                        <p>{format!("Transmis à {} le {} ({}){}", libelle_destinataire(&t.destinataire), date_heure_paris(t.transmis_le), libelle_canal(&t.canal),
                            if t.accuse_objet_id.is_some() { ", accusé déposé" } else { "" })}</p>
                    }).collect_view()}
                    {s.retours.into_iter().map(|r| view! {
                        <p>{format!("Retour : {} reçu le {}", libelle_nature_retour(&r.nature_code), date_longue(r.recu_le))}</p>
                    }).collect_view()}
                </div>
            })}
            {move || match versions.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des versions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| versions.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ol>
                        {l.into_iter().map(|v| view! {
                            <li>
                                <strong>{format!("Version {}", v.numero)}</strong>
                                {v.complement.then_some(" (complément)")}
                                {v.validee.then_some(" · validée")}
                                <pre class="texte-protege">{v.texte}</pre>
                            </li>
                        }).collect_view()}
                    </ol>
                }.into_any(),
            }}
            {g.rediger.then(|| view! {
                <form novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                    ev.prevent_default();
                    match valider_texte(&texte.get_untracked()) {
                        Ok(t) => {
                            erreur_texte.set(None);
                            texte.set(String::new());
                            ecriture.lancer(async move {
                                session::client().protection_version_ajouter(id, &t).await.map(|_| "Version ajoutée.".to_string())
                            });
                        }
                        Err(m) => erreur_texte.set(Some(m)),
                    }
                }>
                    <ZoneTexte id="prot-texte" libelle="Nouvelle version du texte" valeur=texte requis=true erreur=erreur_texte
                        aide="Faits datés, propos rapportés entre guillemets, contexte, mesures déjà prises. Aucune interprétation ni diagnostic. Corriger = ajouter une version."/>
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Ajouter la version"</Bouton>
                </form>
            })}
            {g.valider.then(|| view! {
                <Bouton on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().protection_valider(id).await.map(|()| "Dernière version validée.".to_string())
                    });
                })>"Valider la dernière version (passkey)"</Bouton>
                <p class="texte-attenue">"La validation exige une session ouverte avec une passkey et la qualité de chef d'établissement ou de délégué."</p>
            })}
            {g.informer_titulaires.then(|| view! { <FormulaireInformation id=id ecriture=ecriture/> })}
            {g.transmettre.then(|| view! { <FormulaireTransmission id=id signalement=nature == "signalement" ecriture=ecriture/> })}
            {g.retour.then(|| view! { <FormulaireRetour id=id ecriture=ecriture/> })}
            {g.cloturer.then(|| view! { <FormulaireCloture id=id ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn FormulaireInformation(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let informes = RwSignal::new("oui".to_string());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <form novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            let oui = informes.get_untracked() == "oui";
            match controle_information(oui, &motif.get_untracked()) {
                Ok(m) => {
                    erreur.set(None);
                    ecriture.lancer(async move {
                        session::client().protection_titulaires(id, oui, m.as_deref(), if oui { Some("entretien") } else { None })
                            .await.map(|()| "Décision consignée. Aucun message n'est envoyé aux titulaires.".to_string())
                    });
                }
                Err(m) => erreur.set(Some(m)),
            }
        }>
            <h3>"Information des titulaires"</h3>
            <Selection id="prot-info" libelle="Les titulaires ont-ils été informés ?" valeur=informes
                options=vec![("oui".to_string(), "Oui, informés".to_string()), ("non".to_string(), "Non, intérêt contraire de l'enfant".to_string())] requis=true/>
            {move || (informes.get() == "non").then(|| view! {
                <Selection id="prot-info-motif" libelle="Motif" valeur=motif options=options_motif_non_information() requis=true/>
            })}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton soumettre=true en_cours=ecriture.en_cours>"Consigner la décision"</Bouton>
        </form>
    }
}

#[component]
fn FormulaireTransmission(id: Uuid, signalement: bool, ecriture: Ecriture) -> impl IntoView {
    let canal = RwSignal::new("courriel_securise".to_string());
    let copie = RwSignal::new("non".to_string());
    view! {
        <form novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            let c = canal.get_untracked();
            let copie_crip = signalement && copie.get_untracked() == "oui";
            ecriture.lancer(async move {
                session::client().protection_transmettre(id, &c, copie_crip).await
                    .map(|_| "Transmission consignée (moyen, date, empreinte de la version).".to_string())
            });
        }>
            <h3>{if signalement { "Transmettre au procureur" } else { "Transmettre à la CRIP" }}</h3>
            <Selection id="prot-canal" libelle="Moyen utilisé" valeur=canal options=options_canal() requis=true/>
            {signalement.then(|| view! {
                <Selection id="prot-copie" libelle="Copie à la CRIP" valeur=copie
                    options=vec![("non".to_string(), "Non".to_string()), ("oui".to_string(), "Oui".to_string())]/>
                <p class="texte-attenue">"La transmission d'un signalement exige une session ouverte avec une passkey."</p>
            })}
            <Bouton soumettre=true en_cours=ecriture.en_cours>"Consigner la transmission"</Bouton>
        </form>
    }
}

#[component]
fn FormulaireRetour(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("accuse".to_string());
    let date = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <form novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            let aujourdhui = crate::noyau::temps::aujourdhui();
            match valider_date_retour(&date.get_untracked(), aujourdhui) {
                Ok(recu_le) => {
                    erreur.set(None);
                    let n = nature.get_untracked();
                    ecriture.lancer(async move {
                        session::client().protection_retour(id, &RetourSaisieDto { nature_code: n, recu_le })
                            .await.map(|_| "Retour enregistré.".to_string())
                    });
                }
                Err(m) => erreur.set(Some(m)),
            }
        }>
            <h3>"Enregistrer un retour"</h3>
            <Selection id="prot-retour" libelle="Nature du retour" valeur=nature options=options_nature_retour() requis=true/>
            <ChampTexte id="prot-retour-date" libelle="Date de réception" valeur=date genre="date" requis=true erreur=erreur/>
            <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer le retour"</Bouton>
        </form>
    }
}

#[component]
fn FormulaireCloture(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new("suite_donnee".to_string());
    let options = vec![
        ("suite_donnee".to_string(), "Suite donnée".to_string()),
        ("classement".to_string(), "Classement".to_string()),
        ("sans_objet".to_string(), "Sans objet".to_string()),
        ("erreur".to_string(), "Ouvert par erreur".to_string()),
        ("majorite".to_string(), "Majorité de l'élève".to_string()),
        ("autre".to_string(), "Autre".to_string()),
    ];
    view! {
        <form novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            let m = motif.get_untracked();
            ecriture.lancer(async move {
                session::client().protection_cloturer(id, &m).await.map(|()| "Dossier clos.".to_string())
            });
        }>
            <h3>"Clore le dossier"</h3>
            <Selection id="prot-cloture" libelle="Motif" valeur=motif options=options requis=true/>
            <Bouton variante=Variante::Danger soumettre=true en_cours=ecriture.en_cours>"Clore le dossier"</Bouton>
        </form>
    }
}

// ── SO1 : configuration ────────────────────────────────────────────────────────────────────────
#[component]
pub fn PageSuiviConfiguration() -> impl IntoView {
    view! {
        <Title text="Suivi : configuration"/>
        <GardePersonnel titre="Suivi : configuration" sous_titre="Niveaux d'activation et cellule protection.">
            <ContenuConfiguration/>
        </GardePersonnel>
    }
}

#[component]
fn ContenuConfiguration() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let niveaux = LocalResource::new(move || {
        version.get();
        async { session::client().suivi_niveaux().await }
    });
    let membres = LocalResource::new(move || {
        version.get();
        async { session::client().suivi_membres("protection").await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <ReglageAvisDemandes ecriture=ecriture version=version/>
        <section aria-labelledby="suivi-niveaux-titre">
            <h2 id="suivi-niveaux-titre">"Niveaux d'activation"</h2>
            {move || match niveaux.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des niveaux…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| niveaux.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|n| view! {
                            <li class="jvs-ligne">
                                <h3>{libelle_niveau(&n.niveau)}</h3>
                                <Badge libelle=if n.actif { "Actif" } else { "Inactif" } ton=if n.actif { ent_web_ui::TonEtat::Ok } else { ent_web_ui::TonEtat::Neutre }/>
                                {(n.niveau != "n0").then(|| view! {
                                    <p class="texte-attenue">{if n.attestation_dpo { "Avis du DPO au dossier." } else { "Avis du DPO attendu avant l'activation." }}</p>
                                    <ActionsNiveau niveau=n.niveau.clone() actif=n.actif atteste=n.attestation_dpo ecriture=ecriture/>
                                })}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section aria-labelledby="suivi-cellule-titre">
            <h2 id="suivi-cellule-titre">"Cellule protection"</h2>
            {move || match membres.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la cellule…"/> }.into_any(),
                // La cellule n'est montrée qu'à qui peut la lire.
                Some(Err(ent_web_api::ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| membres.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Cellule non composée" message="Aucun membre n'est désigné. La direction compose la cellule avant tout traitement."/>
                }.into_any(),
                Some(Ok(l)) => view! { <MembresCellule membres=l ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

/// Le DPO dépose son avis, la direction active le niveau. Chaque geste n'est montré qu'à qui le serveur l'accepte.
#[component]
fn ActionsNiveau(niveau: String, actif: bool, atteste: bool, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let fichier = RwSignal::new(None::<FichierChoisi>);
    let hds = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let champ: NodeRef<Input> = NodeRef::new();
    let n2 = niveau == "n2";
    let id_fichier = format!("suivi-avis-{niveau}");
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        leptos::task::spawn_local(async move {
            match lire_fichier_choisi(&input).await {
                Lecture::Fichier(f) => fichier.set(Some(f)),
                Lecture::Aucun => fichier.set(None),
                Lecture::Refuse(m) => {
                    fichier.set(None);
                    ecriture.erreur.set(Some(m));
                }
            }
        });
    };
    let deposer = {
        let niveau = niveau.clone();
        Callback::new(move |_| {
            use base64::Engine;
            let Some(f) = fichier.get_untracked() else {
                ecriture
                    .erreur
                    .set(Some("Choisissez l'avis du DPO (PDF ou image).".into()));
                return;
            };
            let reference = hds.get_untracked().trim().to_string();
            if n2 && reference.is_empty() {
                ecriture.erreur.set(Some(
                    "Indiquez la référence de l'hébergement de santé.".into(),
                ));
                return;
            }
            let niveau = niveau.clone();
            ecriture.lancer(async move {
                let b64 = base64::engine::general_purpose::STANDARD.encode(&f.octets);
                session::client()
                    .suivi_niveau_deposer_avis(
                        &niveau,
                        &f.nom,
                        &b64,
                        (!reference.is_empty()).then_some(reference.as_str()),
                    )
                    .await
                    .map(|_| "Avis du DPO déposé et attesté.".to_string())
            });
        })
    };
    let basculer = {
        let niveau = niveau.clone();
        Callback::new(move |_| {
            let niveau = niveau.clone();
            let motif = motif.get_untracked().trim().to_string();
            ecriture.lancer(async move {
                session::client()
                    .suivi_niveau_changer(
                        &niveau,
                        !actif,
                        (!motif.is_empty()).then_some(motif.as_str()),
                    )
                    .await
                    .map(|_| {
                        if actif {
                            "Niveau désactivé.".to_string()
                        } else {
                            "Niveau activé.".to_string()
                        }
                    })
            });
        })
    };
    let (id_fichier_champ, id_hds, id_motif) = (
        id_fichier.clone(),
        format!("suivi-hds-{niveau}"),
        format!("suivi-motif-{niveau}"),
    );
    view! {
        <Show when=move || moteur.get().a("suivi.niveau.attester")>
            <label class="ui-champ" for=id_fichier.clone()>
                <span>{if atteste { "Remplacer l'avis du DPO (PDF ou image)" } else { "Avis écrit du DPO (PDF ou image)" }}</span>
                <input id=id_fichier_champ.clone() class="ui-champ__controle" type="file" accept="application/pdf,image/png,image/jpeg" node_ref=champ on:change=choisir/>
            </label>
            {n2.then(|| view! { <ChampTexte id=id_hds.clone() libelle="Référence de l'hébergement de données de santé" valeur=hds/> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=deposer>"Déposer et attester"</Bouton>
        </Show>
        <Show when=move || atteste && moteur.get().a("suivi.niveau.gerer")>
            <ChampTexte id=id_motif.clone() libelle="Motif (facultatif)" valeur=motif/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=basculer>
                {if actif { "Désactiver le niveau" } else { "Activer le niveau" }}
            </Bouton>
        </Show>
    }
}

#[component]
fn ReglageAvisDemandes(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let reglage = LocalResource::new(move || {
        version.get();
        async { session::client().suivi_demandes_reglage().await }
    });
    // Sans le droit de paramétrer, le serveur refuse : la section ne s'affiche pas.
    view! {
        {move || reglage.get().and_then(|r| r.ok()).map(|actif| view! {
            <section aria-labelledby="suivi-avis-titre">
                <h2 id="suivi-avis-titre">"Avis des demandes d'élèves"</h2>
                <p class="texte-attenue">"Le destinataire d'une nouvelle demande reçoit un message neutre : ni nom d'élève, ni contenu."</p>
                <Badge libelle=if actif { "Avis activé" } else { "Avis coupé" } ton=if actif { ent_web_ui::TonEtat::Ok } else { ent_web_ui::TonEtat::Neutre }/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().suivi_demandes_regler(!actif).await
                        .map(|_| "Réglage enregistré.".to_string())
                }))>{if actif { "Couper l'avis" } else { "Activer l'avis" }}</Bouton>
            </section>
        })}
    }
}

#[component]
fn MembresCellule(membres: Vec<ent_web_api::MembreCercleDto>, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new("absence".to_string());
    view! {
        <ul class="jvs-liste">
            {membres.into_iter().map(|m| {
                let agent = m.agent_id;
                view! {
                    <li class="jvs-ligne">
                        <h3>{libelle_role_cercle(&m.role_cercle)}</h3>
                        <p>{format!("Depuis le {}", date_longue(m.du))}</p>
                        {m.empeche.then(|| view! { <Badge libelle="Empêché" ton=ent_web_ui::TonEtat::Avertissement/> })}
                        {(!m.empeche).then(|| view! {
                            <Selection id=format!("suivi-emp-{agent}") libelle="Motif d'empêchement" valeur=motif options=options_motif_empechement()/>
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                let mo = motif.get_untracked();
                                ecriture.lancer(async move {
                                    session::client().suivi_empechement_declarer(agent, &mo).await
                                        .map(|_| format!("Empêchement déclaré ({}).", libelle_motif_empechement(&mo)))
                                });
                            })>"Déclarer un empêchement"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
        <p class="texte-attenue">"Un empêchement exige qu'un autre membre reste en mesure de décider. Un membre empêché comme auteur présumé n'a plus accès aux dossiers."</p>
    }
}
