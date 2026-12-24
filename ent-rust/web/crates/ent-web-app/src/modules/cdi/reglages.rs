//! Réglages du CDI : module actif, mode, délai de déliement ; lieux de rangement ; catégories d'emprunteurs (plafonds,
//! durées, prolongations) ; référentiels du catalogue (auteurs, sujets, séries) ; tâches de fin de période.
//! Tout est jugé par le serveur (un réglage change la version ; une écriture sur une version périmée est refusée).

use ent_types::cdi::{
    CategorieDto, CreerAutoriteDto, PoserLocalisationDto, ReglerCategorieDto,
    ReglerParametresCdiDto,
};
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, Confirmation, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Reglages() -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Parametres/>
        <Lieux/>
        <Categories/>
        <Referentiels ecriture=ecriture/>
        <Entretien ecriture=ecriture/>
    }
}

#[component]
fn Parametres() -> impl IntoView {
    let p = LocalResource::new(|| async { session::client().cdi_parametres().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| p.refetch()));
    view! {
        <section aria-labelledby="cdi-param">
            <h2 id="cdi-param" class="vs-section-titre">"Module et règles générales"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match p.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des réglages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| p.refetch())/> }.into_any(),
                Some(Ok(c)) => {
                    let actif = RwSignal::new(c.actif);
                    let publique = RwSignal::new(c.catalogue_public);
                    let delai = RwSignal::new(c.delai_deliement_jours.to_string());
                    let mode = RwSignal::new(c.mode.clone());
                    let version = (c.version > 0).then_some(c.version);
                    let erreur = RwSignal::new(None::<String>);
                    view! {
                        {(!c.actif).then(|| view! {
                            <Alerte niveau=Niveau::Info titre="Le module CDI n'est pas activé : aucun prêt ni réservation n'est possible tant qu'il ne l'est pas."/>
                        })}
                        <Case id="cdi-actif" libelle="Activer le module CDI dans l'établissement" coche=actif/>
                        <Case id="cdi-public" libelle="Catalogue consultable par les familles et les élèves (exige le module actif)" coche=publique/>
                        <ChampTexte id="cdi-delai" libelle="Délai de déliement des prêts d'un élève parti (jours)" valeur=delai genre="number" inputmode="numeric"/>
                        <Selection id="cdi-mode" libelle="Mode de fonctionnement" valeur=mode options=vec![
                            ("sigb".to_string(), "Système de gestion intégré (ScolIA tient le catalogue et les prêts)".to_string()),
                            ("passerelle".to_string(), "Passerelle (catalogue tenu dans un autre logiciel)".to_string()),
                        ]/>
                        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let Ok(d) = delai.get_untracked().trim().parse::<i32>() else {
                                erreur.set(Some("Le délai est un nombre de jours.".into()));
                                return;
                            };
                            if !(0..=120).contains(&d) {
                                erreur.set(Some("Le délai de déliement : de 0 à 120 jours.".into()));
                                return;
                            }
                            if publique.get_untracked() && !actif.get_untracked() {
                                erreur.set(Some("Le catalogue ne peut être public que si le module est actif.".into()));
                                return;
                            }
                            erreur.set(None);
                            let corps = ReglerParametresCdiDto {
                                actif: actif.get_untracked(),
                                catalogue_public: publique.get_untracked(),
                                delai_deliement_jours: d,
                                mode: mode.get_untracked(),
                                version,
                            };
                            ecriture.lancer(async move {
                                session::client().cdi_regler_parametres(&corps).await?;
                                Ok("Réglages du CDI enregistrés.".to_string())
                            })
                        })>"Enregistrer les réglages"</Bouton>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Lieux() -> impl IntoView {
    let lieux = LocalResource::new(|| async { session::client().cdi_localisations().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| lieux.refetch()));
    let libelle = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="cdi-lieux">
            <h2 id="cdi-lieux" class="vs-section-titre">"Lieux de rangement"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match lieux.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des lieux…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lieux.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun lieu : ajoutez par exemple « Salle du CDI, rayon romans »."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|x| {
                            let (id, actif, texte) = (x.id, x.actif, x.libelle.clone());
                            let intitule = x.libelle.clone();
                            view! {
                                <li class="voy-ligne">
                                    <span>{if actif { texte } else { format!("{texte} (désactivé)") }}</span>
                                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        let corps = PoserLocalisationDto { id: Some(id), libelle: intitule.clone(), site_id: x.site_id, salle_id: x.salle_id, actif: !actif };
                                        ecriture.lancer(async move {
                                            session::client().cdi_poser_localisation(&corps).await?;
                                            Ok(if actif { "Lieu désactivé." } else { "Lieu réactivé." }.to_string())
                                        })
                                    })>{if actif { "Désactiver" } else { "Réactiver" }}</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ChampTexte id="cdi-lieu-libelle" libelle="Nouveau lieu" valeur=libelle/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let t = libelle.get_untracked().trim().to_string();
                if t.is_empty() {
                    erreur.set(Some("Nommez le lieu.".into()));
                    return;
                }
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().cdi_poser_localisation(&PoserLocalisationDto { id: None, libelle: t, site_id: None, salle_id: None, actif: true }).await?;
                    libelle.set(String::new());
                    Ok("Lieu ajouté.".to_string())
                })
            })>"Ajouter le lieu"</Bouton>
        </section>
    }
}

#[component]
fn Categories() -> impl IntoView {
    let cats = LocalResource::new(|| async { session::client().cdi_categories().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| cats.refetch()));
    view! {
        <section aria-labelledby="cdi-cats">
            <h2 id="cdi-cats" class="vs-section-titre">"Catégories d'emprunteurs"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match cats.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des catégories…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| cats.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <p class="texte-attenue">"Aucune catégorie : créez celles par défaut (élèves de collège, de lycée, internes, personnels, intervenants), puis ajustez-les."</p>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().cdi_amorcer_categories().await?;
                            Ok("Catégories par défaut créées.".to_string())
                        })
                    })>"Créer les catégories par défaut"</Bouton>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|c| view! { <LigneCategorie c=c ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneCategorie(c: CategorieDto, ecriture: Ecriture) -> impl IntoView {
    let id: Uuid = c.id;
    let version = c.version;
    let max = RwSignal::new(c.max_documents.to_string());
    let duree = RwSignal::new(c.duree_jours.to_string());
    let prolong = RwSignal::new(c.prolongations.to_string());
    let reservation = RwSignal::new(c.reservation);
    let erreur = RwSignal::new(None::<String>);
    let resume = format!(
        "{} · {} documents · {} jours · {} prolongation{} · réservation {}",
        c.libelle,
        c.max_documents,
        c.duree_jours,
        c.prolongations,
        if c.prolongations > 1 { "s" } else { "" },
        if c.reservation { "ouverte" } else { "fermée" }
    );
    view! {
        <li class="voy-ligne">
            <span>{resume}</span>
            <details>
                <summary>"Modifier"</summary>
                <ChampTexte id=format!("cdi-cat-max-{id}") libelle="Documents empruntables en même temps" valeur=max genre="number" inputmode="numeric"/>
                <ChampTexte id=format!("cdi-cat-duree-{id}") libelle="Durée d'un prêt (jours)" valeur=duree genre="number" inputmode="numeric"/>
                <ChampTexte id=format!("cdi-cat-prolong-{id}") libelle="Prolongations autorisées" valeur=prolong genre="number" inputmode="numeric"/>
                <Case id=format!("cdi-cat-res-{id}") libelle="Réservation ouverte" coche=reservation/>
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let nb = |s: RwSignal<String>, nom: &str, min: i32, max: i32| -> Result<i32, String> {
                        s.get_untracked().trim().parse::<i32>().ok().filter(|n| (min..=max).contains(n)).ok_or_else(|| format!("{nom} : un nombre entre {min} et {max}."))
                    };
                    let corps = (|| -> Result<ReglerCategorieDto, String> {
                        Ok(ReglerCategorieDto {
                            max_documents: nb(max, "Documents empruntables", 0, 100)?,
                            duree_jours: nb(duree, "Durée d'un prêt", 1, 365)?,
                            prolongations: nb(prolong, "Prolongations", 0, 10)?,
                            reservation: reservation.get_untracked(),
                            version,
                        })
                    })();
                    match corps {
                        Err(m) => erreur.set(Some(m)),
                        Ok(corps) => {
                            erreur.set(None);
                            ecriture.lancer(async move {
                                session::client().cdi_regler_categorie(id, &corps).await?;
                                Ok("Catégorie enregistrée.".to_string())
                            })
                        }
                    }
                })>"Enregistrer"</Bouton>
            </details>
        </li>
    }
}

#[component]
fn Referentiels(ecriture: Ecriture) -> impl IntoView {
    let nom = RwSignal::new(String::new());
    let prenom = RwSignal::new(String::new());
    let sujet = RwSignal::new(String::new());
    let serie = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="cdi-ref">
            <h2 id="cdi-ref" class="vs-section-titre">"Référentiels du catalogue"</h2>
            <p class="texte-attenue">"Auteurs, sujets et séries sont choisis dans les fiches de documents ; créez-les ici une fois pour toutes."</p>
            <ChampTexte id="cdi-ref-nom" libelle="Nom de l'auteur" valeur=nom/>
            <ChampTexte id="cdi-ref-prenom" libelle="Prénom de l'auteur" valeur=prenom/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let n = nom.get_untracked().trim().to_string();
                if n.is_empty() {
                    erreur.set(Some("Le nom de l'auteur est obligatoire.".into()));
                    return;
                }
                erreur.set(None);
                let p = prenom.get_untracked().trim().to_string();
                ecriture.lancer(async move {
                    session::client().cdi_creer_autorite(&CreerAutoriteDto { nom: n, prenom: Some(p).filter(|t| !t.is_empty()) }).await?;
                    nom.set(String::new());
                    prenom.set(String::new());
                    Ok("Auteur ajouté au référentiel.".to_string())
                })
            })>"Ajouter l'auteur"</Bouton>
            <ChampTexte id="cdi-ref-sujet" libelle="Nouveau sujet" valeur=sujet/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let t = sujet.get_untracked().trim().to_string();
                if t.is_empty() {
                    erreur.set(Some("Le sujet est à renseigner.".into()));
                    return;
                }
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().cdi_creer_sujet(&t, None).await?;
                    sujet.set(String::new());
                    Ok("Sujet ajouté.".to_string())
                })
            })>"Ajouter le sujet"</Bouton>
            <ChampTexte id="cdi-ref-serie" libelle="Nouvelle série (collection, saga)" valeur=serie/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let t = serie.get_untracked().trim().to_string();
                if t.is_empty() {
                    erreur.set(Some("La série est à renseigner.".into()));
                    return;
                }
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().cdi_creer_serie_editoriale(&t).await?;
                    serie.set(String::new());
                    Ok("Série ajoutée.".to_string())
                })
            })>"Ajouter la série"</Bouton>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
        </section>
    }
}

#[component]
fn Entretien(ecriture: Ecriture) -> impl IntoView {
    let delier = RwSignal::new(false);
    view! {
        <section aria-labelledby="cdi-entretien">
            <h2 id="cdi-entretien" class="vs-section-titre">"Entretien"</h2>
            <p class="texte-attenue">
                "Délier les prêts des élèves partis depuis plus longtemps que le délai réglé ; libérer les documents mis de côté dont la réservation a expiré. Rien n'est supprimé de l'historique."
            </p>
            <Confirmation
                ouvert=delier
                id="cdi-delier"
                titre="Délier les prêts des élèves partis ?"
                message="Le lien nominatif entre l'élève et le document est supprimé ; le document reste en prêt. Cette action ne se défait pas."
                libelle_confirmer="Délier les prêts"
                danger=true
                on_confirmer=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        let r = session::client().cdi_delier_prets().await?;
                        let n = r.get("deliés").and_then(|v| v.as_i64()).unwrap_or(0);
                        Ok(format!("{n} prêt{} délié{}.", if n > 1 { "s" } else { "" }, if n > 1 { "s" } else { "" }))
                    })
                })
            />
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| delier.set(true))>"Délier les prêts des élèves partis"</Bouton>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    let r = session::client().cdi_expirer_reservations().await?;
                    let n = r.get("expirees").and_then(|v| v.as_i64()).unwrap_or(0);
                    Ok(format!("{n} réservation{} expirée{} libérée{}.", if n > 1 { "s" } else { "" }, if n > 1 { "s" } else { "" }, if n > 1 { "s" } else { "" }))
                })
            })>"Libérer les réservations expirées"</Bouton>
        </section>
    }
}
