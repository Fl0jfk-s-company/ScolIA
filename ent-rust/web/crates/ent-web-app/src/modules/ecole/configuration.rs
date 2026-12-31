//! Mise en place d'une école (socle 50, E50-0) : profil d'un site et niveaux de ses classes. Sans ces deux
//! réglages, ni appel, ni cahier journal, ni livret. Données : `POST /ecoles` et
//! `/classes/{classe}/niveaux-ecole` ; le serveur reste seul juge (type compatible, UAI, un à trois niveaux).

use ent_types::personnels::AgentResumeDto;
use ent_types::referentiel_admin::{NiveauDto, SiteDto};
use ent_web_api::EcoleProfilApi;
use ent_web_ui::{Alerte, Bouton, Case, ChampTexte, Niveau, Selection, Squelette};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::modele_configuration::{composer_profil, niveaux_ecole, FicheProfil};
use super::modele_equipe::candidats;
use crate::noyau::ecriture::message_echec;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

type Ecoles = LocalResource<Result<Vec<EcoleProfilApi>, ent_web_api::ApiError>>;

/// Formulaire de profil d'école d'un site.
#[component]
pub fn ProfilEcole(ecoles: Ecoles) -> impl IntoView {
    let fond = LocalResource::new(|| async {
        let sites = session::client().sites().await?;
        // Un refus de l'annuaire ne bloque pas : la direction reste alors à désigner.
        let agents = session::client()
            .annuaire_personnel("", "actif,prevu,suspendu")
            .await
            .unwrap_or_default();
        Ok::<_, ent_web_api::ApiError>((sites, agents))
    });
    view! {
        <h2 class="ui-titre-section">"Déclarer ou modifier une école"</h2>
        {move || match (fond.get(), ecoles.get()) {
            (Some(Err(e)), _) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fond.refetch())/> }.into_any(),
            (Some(Ok((sites, agents))), Some(Ok(l))) => view! { <FormulaireProfil sites=sites agents=agents profils=l ecoles=ecoles/> }.into_any(),
            (_, Some(Err(_))) => ().into_any(),
            _ => view! { <Squelette lignes=2 libelle="Chargement des sites…"/> }.into_any(),
        }}
    }
}

#[component]
fn FormulaireProfil(
    sites: Vec<SiteDto>,
    agents: Vec<AgentResumeDto>,
    profils: Vec<EcoleProfilApi>,
    ecoles: Ecoles,
) -> impl IntoView {
    let notifications = ent_web_ui::use_notifications();
    let options_sites: Vec<(String, String)> = sites
        .iter()
        .filter(|s| s.actif)
        .map(|s| (s.id.to_string(), s.libelle.clone()))
        .collect();
    if options_sites.is_empty() {
        return view! { <Alerte niveau=Niveau::Info titre="Créez d'abord le site dans le référentiel.".to_string()/> }.into_any();
    }
    let mut options_directeur = vec![(String::new(), "À désigner".to_string())];
    options_directeur.extend(candidats(&agents));

    let site = RwSignal::new(options_sites[0].0.clone());
    let fiche = StoredValue::new(profils);
    let type_ecole = RwSignal::new(String::new());
    let uai = RwSignal::new(String::new());
    let directeur = RwSignal::new(String::new());
    let seuil = RwSignal::new(String::new());
    let mois = RwSignal::new(String::new());
    let limite_matin = RwSignal::new(String::new());
    let limite_apres_midi = RwSignal::new(String::new());
    let alerte = RwSignal::new(true);
    let jours: [(&str, RwSignal<bool>); 7] = [
        "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
    ]
    .map(|l| (l, RwSignal::new(false)));
    // Changer de site recharge son profil : enregistrer ne doit rien effacer de ce qui existe.
    Effect::new(move |_| {
        let id = Uuid::parse_str(&site.get()).ok();
        let f = fiche.with_value(|p| FicheProfil::de(p.iter().find(|e| Some(e.site_id) == id)));
        type_ecole.set(f.type_ecole);
        uai.set(f.uai);
        directeur.set(f.directeur);
        seuil.set(f.seuil);
        mois.set(f.mois);
        limite_matin.set(f.limite_matin);
        limite_apres_midi.set(f.limite_apres_midi);
        alerte.set(f.alerte);
        for ((_, coche), valeur) in jours.iter().zip(f.jours) {
            coche.set(valeur);
        }
    });

    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let enregistrer = Callback::new(move |_| {
        let f = FicheProfil {
            type_ecole: type_ecole.get_untracked(),
            uai: uai.get_untracked(),
            directeur: directeur.get_untracked(),
            seuil: seuil.get_untracked(),
            mois: mois.get_untracked(),
            limite_matin: limite_matin.get_untracked(),
            limite_apres_midi: limite_apres_midi.get_untracked(),
            alerte: alerte.get_untracked(),
            jours: jours.map(|(_, c)| c.get_untracked()),
        };
        let saisie = match composer_profil(&site.get_untracked(), &f) {
            Ok(s) => s,
            Err(m) => {
                erreur.set(Some(m));
                return;
            }
        };
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            match session::client().poser_ecole(&saisie).await {
                Ok(_) => {
                    notifications.succes("École enregistrée.");
                    ecoles.refetch();
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
            en_cours.set(false);
        });
    });
    let a_partir_du = RwSignal::new(String::new());
    let dater = Callback::new(move |_| {
        let (Ok(s), Ok(d)) = (
            Uuid::parse_str(&site.get_untracked()),
            chrono::NaiveDate::parse_from_str(&a_partir_du.get_untracked(), "%Y-%m-%d"),
        ) else {
            erreur.set(Some("Indiquez la date du changement de rythme.".into()));
            return;
        };
        let [lun, mar, mer, jeu, ven, sam, dim] = jours.map(|(_, c)| c.get_untracked());
        let rythme = ent_web_api::JoursEcoleApi {
            lun,
            mar,
            mer,
            jeu,
            ven,
            sam,
            dim,
        };
        erreur.set(None);
        spawn_local(async move {
            match session::client().poser_rythme_ecole(s, d, rythme).await {
                Ok(()) => {
                    notifications.succes("Nouveau rythme enregistré à partir de cette date.");
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    let types = ["maternelle", "elementaire", "primaire"]
        .iter()
        .map(|t| (t.to_string(), super::modele::libelle_type(t).to_string()))
        .collect::<Vec<_>>();
    let mois_options = vec![
        ("civil".to_string(), "Par mois civil".to_string()),
        ("glissant".to_string(), "Sur 30 jours glissants".to_string()),
    ];
    view! {
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <div class="ui-barre-filtres">
            <Selection id="ec-site" libelle="Site" valeur=site options=options_sites/>
            <Selection id="ec-type" libelle="Type d'école" valeur=type_ecole options=types/>
            <ChampTexte id="ec-uai" libelle="UAI (facultatif)" valeur=uai/>
            <Selection id="ec-directeur" libelle="Directeur ou directrice" valeur=directeur options=options_directeur/>
        </div>
        <fieldset class="ui-barre-filtres">
            <legend>"Jours de classe"</legend>
            {jours.map(|(l, coche)| view! { <Case id=format!("ec-jour-{l}") libelle=l coche=coche/> }).into_iter().collect_view()}
        </fieldset>
        <div class="ui-barre-filtres">
            <ChampTexte id="ec-rythme" libelle="Changement de rythme à partir du" valeur=a_partir_du genre="date"/>
            <Bouton variante=ent_web_ui::Variante::Secondaire on_click=dater>"Appliquer les jours cochés à partir de cette date"</Bouton>
        </div>
        <div class="ui-barre-filtres">
            <ChampTexte id="ec-seuil" libelle="Seuil de signalement (demi-journées)" valeur=seuil/>
            <Selection id="ec-mois" libelle="Période de comptage" valeur=mois options=mois_options/>
            <ChampTexte id="ec-lim-matin" libelle="Appel du matin attendu avant" valeur=limite_matin genre="time"/>
            <ChampTexte id="ec-lim-apm" libelle="Appel de l'après-midi attendu avant" valeur=limite_apres_midi genre="time"/>
            <Case id="ec-alerte".to_string() libelle="Prévenir l'enseignant, puis le directeur, d'un appel en retard" coche=alerte/>
            <Bouton en_cours=en_cours on_click=enregistrer>"Enregistrer l'école"</Bouton>
        </div>
    }
    .into_any()
}

/// Niveaux (PS à CM2) d'une classe d'école.
#[component]
pub fn NiveauxClasse() -> impl IntoView {
    let fond = LocalResource::new(|| async {
        let classes = session::client().mes_classes_ecole(aujourdhui()).await?;
        let niveaux = session::client().niveaux().await?;
        Ok::<_, ent_web_api::ApiError>((classes, niveaux))
    });
    let classe = RwSignal::new(String::new());
    view! {
        <h2 class="ui-titre-section">"Niveaux d'une classe"</h2>
        {move || match fond.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des classes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fond.refetch())/> }.into_any(),
            Some(Ok((l, _))) if l.is_empty() => view! { <Alerte niveau=Niveau::Info titre="Aucune classe pour l'année en cours.".to_string()/> }.into_any(),
            Some(Ok((l, niveaux))) => {
                if classe.get_untracked().is_empty() {
                    classe.set(l[0].id.to_string());
                }
                let options: Vec<(String, String)> =
                    l.iter().map(|c| (c.id.to_string(), c.libelle.clone())).collect();
                let niveaux = niveaux_ecole(&niveaux);
                view! {
                    <div class="ui-barre-filtres">
                        <Selection id="niv-classe" libelle="Classe" valeur=classe options=options/>
                    </div>
                    {move || Uuid::parse_str(&classe.get()).ok().map(|id| view! { <CasesNiveaux classe=id niveaux=niveaux.clone()/> })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn CasesNiveaux(classe: Uuid, niveaux: Vec<NiveauDto>) -> impl IntoView {
    let notifications = ent_web_ui::use_notifications();
    let poses =
        LocalResource::new(
            move || async move { session::client().niveaux_classe_ecole(classe).await },
        );
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    view! {
        {move || match poses.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des niveaux…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| poses.refetch())/> }.into_any(),
            Some(Ok(actuels)) => {
                let cases: Vec<(Uuid, String, RwSignal<bool>)> = niveaux
                    .iter()
                    .map(|n| (n.id, n.libelle.clone(), RwSignal::new(actuels.iter().any(|a| a.niveau_id == n.id))))
                    .collect();
                let choix = StoredValue::new(cases.clone());
                let enregistrer = Callback::new(move |_| {
                    let ids: Vec<Uuid> = choix.with_value(|c| {
                        c.iter().filter(|(_, _, v)| v.get_untracked()).map(|(id, _, _)| *id).collect()
                    });
                    erreur.set(None);
                    en_cours.set(true);
                    spawn_local(async move {
                        match session::client().poser_niveaux_classe_ecole(classe, &ids).await {
                            Ok(_) => {
                                notifications.succes("Niveaux enregistrés.");
                            }
                            Err(e) => erreur.set(Some(message_echec(e))),
                        }
                        en_cours.set(false);
                    });
                });
                view! {
                    <fieldset class="ui-barre-filtres">
                        <legend>"Niveaux de la classe (un à trois)"</legend>
                        {cases.into_iter().map(|(id, l, coche)| view! { <Case id=format!("niv-{id}") libelle=l coche=coche/> }).collect_view()}
                        <Bouton en_cours=en_cours on_click=enregistrer>"Enregistrer les niveaux"</Bouton>
                    </fieldset>
                    {(actuels.len() > 1).then(|| {
                        let choix_niveaux: Vec<(String, String)> = std::iter::once((String::new(), "Non saisi".to_string()))
                            .chain(actuels.iter().map(|n| (n.niveau_id.to_string(), n.libelle.clone())))
                            .collect();
                        view! { <NiveauxEleves classe=classe choix=choix_niveaux/> }
                    })}
                }.into_any()
            }
        }}
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
    }
}

/// Classe à plusieurs niveaux : le niveau de chaque élève (export ONDE, effectifs par niveau).
#[component]
fn NiveauxEleves(classe: Uuid, choix: Vec<(String, String)>) -> impl IntoView {
    let notifications = ent_web_ui::use_notifications();
    let eleves =
        LocalResource::new(
            move || async move { session::client().niveaux_eleves_ecole(classe).await },
        );
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    view! {
        <h3>"Niveau de chaque élève"</h3>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || match eleves.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des élèves…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| eleves.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let choix = choix.clone();
                let lignes: Vec<(Uuid, String, RwSignal<String>)> = l
                    .iter()
                    .map(|e| (
                        e.eleve_id,
                        format!("{} {}", e.nom.to_uppercase(), e.prenom),
                        RwSignal::new(e.niveau_id.map(|n| n.to_string()).unwrap_or_default()),
                    ))
                    .collect();
                let valeurs = StoredValue::new(lignes.clone());
                let enregistrer = Callback::new(move |_| {
                    let paires: Vec<(Uuid, Uuid)> = valeurs.with_value(|v| {
                        v.iter()
                            .filter_map(|(e, _, n)| Uuid::parse_str(&n.get_untracked()).ok().map(|n| (*e, n)))
                            .collect()
                    });
                    erreur.set(None);
                    en_cours.set(true);
                    spawn_local(async move {
                        match session::client().poser_niveaux_eleves_ecole(classe, &paires).await {
                            Ok(()) => {
                    notifications.succes("Niveaux des élèves enregistrés.");
                }
                            Err(e) => erreur.set(Some(message_echec(e))),
                        }
                        en_cours.set(false);
                    });
                });
                view! {
                    <div class="ui-barre-filtres">
                        {lignes.into_iter().map(|(id, nom, v)| view! {
                            <Selection id=format!("niv-eleve-{id}") libelle=nom valeur=v options=choix.clone()/>
                        }).collect_view()}
                        <Bouton en_cours=en_cours on_click=enregistrer>"Enregistrer"</Bouton>
                    </div>
                }.into_any()
            }
        }}
    }
}
