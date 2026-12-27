//! `/web/edt/ateliers-inscription` (socle 10, T14 : EDT-209, 210). La direction crée une campagne, ouvre les choix, répartit,
//! ajuste et publie ; l'élève ou sa famille classe ses vœux puis voit son atelier. Toutes les règles sont au serveur.

pub mod modele;

use ent_types::edt_ateliers::{
    AffectationAtelierBody, AtelierDto, DetailCampagneAtelierDto, InscritAtelierDto,
    MaCampagneAtelierDto, NouvelAtelierBody, NouvelleCampagneAtelierBody, VoeuxAtelierBody,
};
use ent_web_api::Enfant;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::choix_enfant::{enfant_choisi, ChoixEnfant};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{libelle_etat, periode, titre_atelier, voeux_saisis};

#[component]
pub fn PageAteliersInscription() -> impl IntoView {
    let ctx = session::use_session();
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Ateliers à inscription"/>
        <EnTetePage
            titre="Ateliers à inscription".to_string()
            sous_titre="Choix des ateliers, répartition des élèves et listes publiées.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if droits.get().portail_famille => view! { <Famille/> }.into_any(),
            Some(Ok(_)) if droits.get().mes_absences => view! { <MesAteliers eleve=None/> }.into_any(),
            Some(Ok(_)) if moteur.get().a("edt.choix_eleves") => view! { <Gestion/> }.into_any(),
            Some(Ok(_)) => view! {
                <EtatVide titre="Rien à afficher" message="Vous n'avez pas le droit de gérer les ateliers à inscription."/>
            }.into_any(),
        }}
    }
}

#[component]
fn Famille() -> impl IntoView {
    let enfants = LocalResource::new(|| async {
        session::client().enfants_rubrique("emploi_du_temps").await
    });
    view! {
        {move || match enfants.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de vos enfants…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/> }.into_any(),
            Some(Ok(l)) => view! { <Enfants enfants=l/> }.into_any(),
        }}
    }
}

#[component]
fn Enfants(enfants: Vec<Enfant>) -> impl IntoView {
    let choisi = RwSignal::new(
        enfant_choisi(&enfants, None)
            .map(|i| i.to_string())
            .unwrap_or_default(),
    );
    view! {
        <ChoixEnfant enfants=enfants choisi=choisi/>
        {move || match Uuid::parse_str(&choisi.get()) {
            Ok(id) => view! { <MesAteliers eleve=Some(id)/> }.into_any(),
            Err(_) => view! { <EtatVide titre="Aucun enfant" message="Aucun enfant n'est lié à votre compte."/> }.into_any(),
        }}
    }
}

#[component]
fn MesAteliers(eleve: Option<Uuid>) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().ateliers_mes(eleve).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des ateliers…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun atelier" message="Aucune campagne de choix pour le moment."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|c| view! { <MaCampagne eleve=eleve donnees=c ecriture=ecriture/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn MaCampagne(
    eleve: Option<Uuid>,
    donnees: MaCampagneAtelierDto,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = donnees.campagne.id;
    let titre = format!(
        "{} ({})",
        donnees.campagne.libelle,
        periode(&donnees.campagne)
    );
    let obtenu = donnees
        .atelier_id
        .and_then(|a| donnees.ateliers.iter().find(|x| x.id == a))
        .map(titre_atelier);
    let publiee = donnees.campagne.etat == "publiee";
    let ouverte = donnees.campagne.etat == "ouverte";
    let rangs = usize::try_from(donnees.campagne.nb_voeux)
        .unwrap_or(0)
        .min(donnees.ateliers.len());
    let champs: Vec<RwSignal<String>> = (0..rangs)
        .map(|i| {
            RwSignal::new(
                donnees
                    .voeux
                    .get(i)
                    .map(Uuid::to_string)
                    .unwrap_or_default(),
            )
        })
        .collect();
    let demandes: Vec<String> = donnees
        .voeux
        .iter()
        .filter_map(|v| donnees.ateliers.iter().find(|a| a.id == *v))
        .map(titre_atelier)
        .collect();
    let mut options = vec![(String::new(), "Aucun".to_string())];
    options.extend(
        donnees
            .ateliers
            .iter()
            .map(|a| (a.id.to_string(), titre_atelier(a))),
    );
    let erreur = RwSignal::new(None::<String>);
    let champs = StoredValue::new(champs);
    let enregistrer = Callback::new(move |_| {
        erreur.set(None);
        let saisis: Vec<String> =
            champs.with_value(|c| c.iter().map(|s| s.get_untracked()).collect());
        match voeux_saisis(&saisis) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(atelier_ids) => ecriture.lancer(async move {
                let b = VoeuxAtelierBody {
                    eleve_id: eleve,
                    atelier_ids,
                };
                session::client().ateliers_saisir_voeux(id, &b).await?;
                Ok("Vos choix sont enregistrés.".to_string())
            }),
        }
    });
    view! {
        <section class="edtd-carte">
            <h2 class="edtd-carte__titre">{titre}</h2>
            <p><Badge libelle=libelle_etat(&donnees.campagne.etat) ton=TonEtat::Info/></p>
            {if publiee {
                match obtenu {
                    Some(a) => view! { <p>{format!("Votre atelier : {a}")}</p> }.into_any(),
                    None => view! { <p>"Aucun atelier attribué."</p> }.into_any(),
                }
            } else if ouverte {
                view! {
                    <p class="texte-attenue">"Classez les ateliers par ordre de préférence. Les places sont limitées : à demandes égales, un tirage au sort départage."</p>
                    {champs.get_value().into_iter().enumerate().map(|(i, v)| view! {
                        <Selection id=format!("voeu-{id}-{i}") libelle=format!("Choix n° {}", i + 1) valeur=v options=options.clone()/>
                    }).collect_view()}
                    {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                    <Bouton on_click=enregistrer en_cours=ecriture.en_cours>"Enregistrer mes choix"</Bouton>
                }.into_any()
            } else {
                view! {
                    <p class="texte-attenue">"La saisie est close. La liste sera publiée par l'établissement."</p>
                    <ol>{demandes.into_iter().map(|d| view! { <li>{d}</li> }).collect_view()}</ol>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn Gestion() -> impl IntoView {
    let campagnes = LocalResource::new(|| async { session::client().ateliers_campagnes().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| campagnes.refetch()));
    let choisie = RwSignal::new(None::<Uuid>);
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match campagnes.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des campagnes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| campagnes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune campagne" message="Créez la première ci-dessous."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="edtd-liste">
                    {l.into_iter().map(|c| {
                        let id = c.id;
                        view! {
                            <li class="edtd-carte">
                                <p class="edtd-carte__titre">{c.libelle.clone()}</p>
                                <p class="texte-attenue">{periode(&c)}</p>
                                <p><Badge libelle=libelle_etat(&c.etat) ton=TonEtat::Info/></p>
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisie.set(Some(id)))>"Gérer"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        {move || choisie.get().map(|id| view! { <Campagne id=id liste_a_jour=Callback::new(move |_| campagnes.refetch())/> })}
        <NouvelleCampagne ecriture=ecriture/>
    }
}

#[component]
fn NouvelleCampagne(ecriture: Ecriture) -> impl IntoView {
    let cibles = LocalResource::new(|| async {
        let client = session::client();
        let annees = client.annees_statut().await?;
        let Some(annee) = annees
            .iter()
            .find(|a| a.courante)
            .or(annees.first())
            .cloned()
        else {
            return Ok(None);
        };
        let classes = client.classes(annee.date_debut).await?;
        let groupes = client
            .groupes_admin(Some(annee.id))
            .await
            .unwrap_or_default();
        Ok::<_, ent_web_api::ApiError>(Some((
            annee.id,
            classes
                .into_iter()
                .map(|c| (true, c.id, c.libelle))
                .chain(groupes.into_iter().map(|g| (false, g.id, g.libelle)))
                .collect::<Vec<_>>(),
        )))
    });
    view! {
        <section class="classe-section">
            <h2>"Nouvelle campagne"</h2>
            {move || match cibles.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des classes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| cibles.refetch())/> }.into_any(),
                Some(Ok(None)) => view! { <EtatVide titre="Aucune année scolaire"/> }.into_any(),
                Some(Ok(Some((annee, liste)))) => view! { <FormulaireCampagne annee=annee cibles=liste ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulaireCampagne(
    annee: Uuid,
    cibles: Vec<(bool, Uuid, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let nb = RwSignal::new("3".to_string());
    let obligatoire = RwSignal::new(false);
    let coches = RwSignal::new(Vec::<(bool, Uuid)>::new());
    let erreur = RwSignal::new(None::<String>);
    let creer = Callback::new(move |_| {
        erreur.set(None);
        let (Ok(d), Ok(f), Ok(n)) = (
            du.get_untracked().parse(),
            au.get_untracked().parse(),
            nb.get_untracked().parse(),
        ) else {
            erreur.set(Some(
                "Indiquez les deux dates du cycle et le nombre de choix.".to_string(),
            ));
            return;
        };
        let choisis = coches.get_untracked();
        if choisis.is_empty() || libelle.get_untracked().trim().is_empty() {
            erreur.set(Some(
                "Donnez un nom et cochez au moins une classe ou un groupe.".to_string(),
            ));
            return;
        }
        let b = NouvelleCampagneAtelierBody {
            annee_id: annee,
            libelle: libelle.get_untracked(),
            du: d,
            au: f,
            nb_voeux: n,
            obligatoire: obligatoire.get_untracked(),
            classe_ids: choisis.iter().filter(|c| c.0).map(|c| c.1).collect(),
            groupe_ids: choisis.iter().filter(|c| !c.0).map(|c| c.1).collect(),
        };
        ecriture.lancer(async move {
            session::client().ateliers_creer_campagne(&b).await?;
            libelle.set(String::new());
            Ok("Campagne créée. Ajoutez ses ateliers.".to_string())
        });
    });
    view! {
        <ChampTexte id="atl-nom" libelle="Nom (ex. AP cycle 1)" valeur=libelle requis=true/>
        <ChampTexte id="atl-du" libelle="Début du cycle" genre="date" valeur=du requis=true/>
        <ChampTexte id="atl-au" libelle="Fin du cycle" genre="date" valeur=au requis=true/>
        <Selection id="atl-nb" libelle="Nombre de choix par élève" valeur=nb
            options={(1..=5).map(|i: i32| (i.to_string(), i.to_string())).collect::<Vec<_>>()}/>
        <p><label>
            <input type="checkbox" prop:checked=move || obligatoire.get() on:change=move |ev| obligatoire.set(event_target_checked(&ev))/>
            " Obligatoire : chaque élève doit avoir un atelier"
        </label></p>
        <fieldset>
            <legend>"Élèves concernés"</legend>
            {cibles.into_iter().map(|(classe, id, nom)| view! {
                <label class="atl-cible">
                    <input type="checkbox" on:change=move |ev| coches.update(|c| {
                        c.retain(|x| *x != (classe, id));
                        if event_target_checked(&ev) { c.push((classe, id)); }
                    })/>
                    {format!(" {nom}")}
                </label>
            }).collect_view()}
        </fieldset>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <Bouton on_click=creer en_cours=ecriture.en_cours>"Créer la campagne"</Bouton>
    }
}

#[component]
fn Campagne(id: Uuid, liste_a_jour: Callback<()>) -> impl IntoView {
    let detail =
        LocalResource::new(move || async move { session::client().ateliers_campagne(id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        detail.refetch();
        liste_a_jour.run(());
    }));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match detail.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la campagne…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <Detail detail=d ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Detail(detail: DetailCampagneAtelierDto, ecriture: Ecriture) -> impl IntoView {
    let id = detail.campagne.id;
    let etat = detail.campagne.etat.clone();
    let brouillon = etat == "brouillon";
    let ajustable = etat == "close" || etat == "repartie";
    let ateliers = StoredValue::new(detail.ateliers.clone());
    let confirmer = RwSignal::new(false);
    let sans = detail
        .inscrits
        .iter()
        .filter(|i| i.atelier_id.is_none())
        .count();
    let resume = format!(
        "{} élève(s) concerné(s), {} sans atelier.",
        detail.inscrits.len(),
        sans
    );
    let etape = move |nom: &'static str, message: &'static str| {
        Callback::new(move |_| {
            ecriture.lancer(async move {
                session::client().ateliers_etape(id, nom).await?;
                Ok(message.to_string())
            });
        })
    };
    let repartir = Callback::new(move |_| {
        ecriture.lancer(async move {
            let b = session::client().ateliers_repartir(id).await?;
            Ok(format!(
                "{} élève(s) placé(s), dont {} sur leur premier choix ; {} sans atelier.",
                b.affectes, b.premier_voeu, b.sans_atelier
            ))
        });
    });
    view! {
        <section class="classe-section">
            <h2>{format!("{} : {}", detail.campagne.libelle, libelle_etat(&etat))}</h2>
            <p class="texte-attenue">{resume}</p>
            <h3>"Ateliers"</h3>
            {if detail.ateliers.is_empty() {
                view! { <EtatVide titre="Aucun atelier" message="Ajoutez au moins un atelier avant d'ouvrir les choix."/> }.into_any()
            } else {
                view! {
                    <ul class="edtd-liste">
                        {detail.ateliers.iter().map(|a| view! { <LigneAtelier atelier=a.clone() brouillon=brouillon ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any()
            }}
            {brouillon.then(|| view! { <NouvelAtelier campagne=id annee=detail.campagne.annee_id ecriture=ecriture/> })}
            <div class="edtd-actions">
                {brouillon.then(|| view! { <Bouton on_click=etape("ouvrir", "Les choix sont ouverts.") en_cours=ecriture.en_cours>"Ouvrir les choix"</Bouton> })}
                {(etat == "ouverte").then(|| view! { <Bouton on_click=etape("clore", "Les choix sont clos.") en_cours=ecriture.en_cours>"Clore les choix"</Bouton> })}
                {ajustable.then(|| view! { <Bouton on_click=repartir en_cours=ecriture.en_cours>"Répartir les élèves"</Bouton> })}
                {(etat == "close").then(|| view! { <Bouton variante=Variante::Secondaire on_click=etape("ouvrir", "Les choix sont rouverts.") en_cours=ecriture.en_cours>"Rouvrir les choix"</Bouton> })}
                {(etat == "repartie").then(|| view! { <Bouton on_click=Callback::new(move |_| confirmer.set(true)) en_cours=ecriture.en_cours>"Publier les listes"</Bouton> })}
            </div>
            <Confirmation
                ouvert=confirmer
                id="atl-publier"
                titre="Publier les listes ?"
                message="Les élèves et les familles verront leur atelier, et les élèves seront inscrits aux cours rattachés. La répartition ne pourra plus être modifiée ici."
                libelle_confirmer="Publier"
                on_confirmer=etape("publier", "Les listes sont publiées.")
            />
            <h3>"Élèves"</h3>
            <table class="atl-eleves">
                <caption class="ui-sr">"Choix et atelier de chaque élève"</caption>
                <thead><tr><th scope="col">"Élève"</th><th scope="col">"Choix"</th><th scope="col">"Atelier"</th></tr></thead>
                <tbody>
                    {detail.inscrits.into_iter().map(|i| view! {
                        <LigneEleve campagne=id eleve=i ateliers=ateliers ajustable=ajustable ecriture=ecriture/>
                    }).collect_view()}
                </tbody>
            </table>
        </section>
    }
}

#[component]
fn LigneAtelier(atelier: AtelierDto, brouillon: bool, ecriture: Ecriture) -> impl IntoView {
    let id = atelier.id;
    view! {
        <li class="edtd-carte">
            <p class="edtd-carte__titre">{titre_atelier(&atelier)}</p>
            <p class="texte-attenue">{format!("{} / {} places · {} premier(s) choix", atelier.places_prises, atelier.capacite, atelier.premiers_voeux)}</p>
            {brouillon.then(|| view! {
                <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().ateliers_retirer(id).await?;
                        Ok("Atelier retiré.".to_string())
                    });
                })>"Retirer"</Bouton>
            })}
        </li>
    }
}

#[component]
fn NouvelAtelier(campagne: Uuid, annee: Uuid, ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let capacite = RwSignal::new("20".to_string());
    let salle = RwSignal::new(String::new());
    let cours = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let salles =
        LocalResource::new(|| async { session::client().salles().await.unwrap_or_default() });
    // Sans la liste des cours, l'atelier se crée quand même (sans cours rattaché).
    let liste_cours = LocalResource::new(move || async move {
        session::client()
            .cours_structure(Some(annee), false, false)
            .await
            .unwrap_or_default()
    });
    let ajouter = Callback::new(move |_| {
        erreur.set(None);
        let Ok(n) = capacite.get_untracked().trim().parse() else {
            erreur.set(Some("Indiquez le nombre de places.".to_string()));
            return;
        };
        let heure = |s: String| chrono::NaiveTime::parse_from_str(&s, "%H:%M").ok();
        let b = NouvelAtelierBody {
            libelle: libelle.get_untracked(),
            capacite: n,
            salle_id: Uuid::parse_str(&salle.get_untracked()).ok(),
            cours_id: Uuid::parse_str(&cours.get_untracked()).ok(),
            jour_semaine: jour.get_untracked().parse().ok(),
            heure_debut: heure(debut.get_untracked()),
            heure_fin: heure(fin.get_untracked()),
            ..Default::default()
        };
        ecriture.lancer(async move {
            session::client().ateliers_ajouter(campagne, &b).await?;
            Ok("Atelier ajouté.".to_string())
        });
    });
    view! {
        <h3>"Ajouter un atelier"</h3>
        <ChampTexte id="atl-atelier" libelle="Nom de l'atelier" valeur=libelle requis=true/>
        <ChampTexte id="atl-places" libelle="Nombre de places" genre="number" valeur=capacite requis=true/>
        {move || salles.get().map(|l| {
            let mut options = vec![(String::new(), "Aucune salle".to_string())];
            options.extend(l.iter().map(|s| (s.id.to_string(), s.libelle.clone())));
            view! { <Selection id="atl-salle" libelle="Salle" valeur=salle options=options/> }
        })}
        {move || liste_cours.get().map(|l| {
            let mut options = vec![(String::new(), "Aucun cours".to_string())];
            options.extend(l.iter().map(|c| (c.id.to_string(), format!("{} · {}", c.cible_code, c.libelle))));
            view! { <Selection id="atl-cours" libelle="Cours de l'emploi du temps (les élèves y seront inscrits à la publication)" valeur=cours options=options/> }
        })}
        <Selection id="atl-jour" libelle="Jour" valeur=jour options={
            let mut o = vec![(String::new(), "Non précisé".to_string())];
            o.extend(["Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi"].iter().enumerate().map(|(i, j)| ((i + 1).to_string(), j.to_string())));
            o
        }/>
        <ChampTexte id="atl-debut" libelle="Début" genre="time" valeur=debut/>
        <ChampTexte id="atl-fin" libelle="Fin" genre="time" valeur=fin/>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <Bouton variante=Variante::Secondaire on_click=ajouter en_cours=ecriture.en_cours>"Ajouter l'atelier"</Bouton>
    }
}

#[component]
fn LigneEleve(
    campagne: Uuid,
    eleve: InscritAtelierDto,
    ateliers: StoredValue<Vec<AtelierDto>>,
    ajustable: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let eleve_id = eleve.eleve_id;
    let nom = format!("{} {}", eleve.nom, eleve.prenom);
    let libelle = move |a: Uuid| {
        ateliers.with_value(|l| l.iter().find(|x| x.id == a).map(|x| x.libelle.clone()))
    };
    let choix = eleve
        .voeux
        .iter()
        .filter_map(|v| libelle(*v))
        .collect::<Vec<_>>()
        .join(", ");
    let actuel = eleve.atelier_id;
    let choix_atelier = NodeRef::<leptos::html::Select>::new();
    let mention = match (eleve.rang, actuel, eleve.manuel) {
        (_, None, _) => String::new(),
        (Some(r), _, false) => format!("choix n° {r}"),
        (Some(r), _, true) => format!("choix n° {r}, placé à la main"),
        (None, _, true) => "placé à la main, hors choix".to_string(),
        (None, _, false) => "hors choix".to_string(),
    };
    view! {
        <tr>
            <th scope="row">{nom.clone()}</th>
            <td>{if choix.is_empty() { "Aucun".to_string() } else { choix }}</td>
            <td>
                {if ajustable {
                    view! {
                        <select node_ref=choix_atelier disabled=move || ecriture.en_cours.get() aria-label=format!("Atelier de {nom}") on:change=move |ev| {
                            let atelier_id = Uuid::parse_str(&event_target_value(&ev)).ok();
                            let liste = choix_atelier.get_untracked();
                            ecriture.lancer(async move {
                                let r = session::client().ateliers_affecter(campagne, &AffectationAtelierBody { eleve_id, atelier_id }).await;
                                if let (Err(_), Some(l)) = (&r, &liste) {
                                    // Refusé (atelier complet) : la liste montre à nouveau l'atelier en place.
                                    l.set_value(&actuel.map(|a| a.to_string()).unwrap_or_default());
                                }
                                r.map(|()| "Atelier modifié.".to_string())
                            });
                        }>
                            <option value="" selected=actuel.is_none()>"Sans atelier"</option>
                            {ateliers.get_value().into_iter().map(|a| view! {
                                <option value=a.id.to_string() selected={actuel == Some(a.id)}>{a.libelle}</option>
                            }).collect_view()}
                        </select>
                    }.into_any()
                } else {
                    view! { <span>{actuel.and_then(libelle).unwrap_or_else(|| "—".to_string())}</span> }.into_any()
                }}
                " " <span class="texte-attenue">{mention}</span>
            </td>
        </tr>
    }
}
