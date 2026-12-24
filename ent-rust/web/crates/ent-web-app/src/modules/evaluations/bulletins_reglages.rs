//! Contenu du bulletin, par type de classe : des cases à cocher et un aperçu qui suit (élève fictif). La
//! présentation est fournie par ScolIA ; rien à mettre en page.

use ent_types::bulletin_reglages::{
    libelle_type_classe, EcranReglagesBulletinDto, EnregistrerReglagesBulletinBody,
    MatiereBulletinDto, ReglageBulletinDto, TypeClasseBulletinBody, TYPES_CLASSE,
};
use ent_types::evaluations::{CoefClasseMatiereDto, CoefMatiereBody};
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, EnTetePage, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::RACINE;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageReglagesBulletin() -> impl IntoView {
    let type_classe = RwSignal::new("college".to_string());
    let ecran = LocalResource::new(move || {
        let t = type_classe.get();
        async move { session::client().reglages_bulletin(&t).await }
    });
    let options: Vec<(String, String)> = TYPES_CLASSE
        .iter()
        .map(|t| (t.to_string(), libelle_type_classe(t).to_string()))
        .collect();
    view! {
        <Title text="Contenu du bulletin"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Contenu du bulletin".to_string()
            sous_titre="Cochez ce qui apparaît. Un bulletin déjà généré ne change jamais.".to_string()
        />
        <p class="eva-periode"><a href=RACINE>"Toutes les évaluations"</a></p>
        <Selection id="br-type" libelle="Type de classe" valeur=type_classe options=options/>
        {move || match ecran.get() {
            None => view! { <Squelette lignes=8 libelle="Chargement des réglages…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ecran.refetch())/> }.into_any(),
            Some(Ok(e)) => view! { <Formulaire ecran=e recharger=Callback::new(move |_| ecran.refetch())/> }.into_any(),
        }}
    }
}

#[derive(Clone, Copy)]
struct LigneMatiere {
    affichage: RwSignal<String>,
    ordre: RwSignal<String>,
}

#[component]
fn Formulaire(ecran: EcranReglagesBulletinDto, recharger: Callback<()>) -> impl IntoView {
    let r = ecran.reglage.clone();
    let type_classe = r.type_classe.clone();
    let coche = RwSignal::new;
    let sans_note = coche(r.sans_note);
    let regrouper = coche(r.regrouper_par_pole);
    let professeur = coche(r.nom_professeur);
    let principal = coche(r.professeur_principal);
    let coefficients = coche(r.coefficients);
    let moyenne_classe = coche(r.moyenne_classe);
    let min_max = coche(r.min_max);
    let moyenne_generale = coche(r.moyenne_generale);
    let rang = coche(r.rang);
    let evolution = coche(r.evolution);
    let absences = coche(r.absences);
    let retards = coche(r.retards);
    let appreciation = coche(r.appreciation_generale);
    let mentions = coche(r.mentions);
    let mises_en_garde = coche(r.mises_en_garde);
    let competences = coche(r.competences);
    let projets = coche(r.projets);
    let stages = coche(r.stages);
    let attestations = coche(r.attestations);
    let accompagnements = coche(r.accompagnements);
    let avis = RwSignal::new(r.avis_orientation.clone());
    let signataire = RwSignal::new(r.signataire.clone());
    let phrase = RwSignal::new(r.phrase_pied.clone());
    let matieres: Vec<(MatiereBulletinDto, LigneMatiere)> = ecran
        .matieres
        .iter()
        .map(|m| {
            let s = LigneMatiere {
                affichage: RwSignal::new(m.affichage.clone()),
                ordre: RwSignal::new(m.ordre.map(|o| o.to_string()).unwrap_or_default()),
            };
            (m.clone(), s)
        })
        .collect();
    let matieres = StoredValue::new(matieres);
    let type_classe = StoredValue::new(type_classe);
    // Le corps envoyé, recalculé à chaque changement.
    let corps = Memo::new(move |_| EnregistrerReglagesBulletinBody {
        reglage: ReglageBulletinDto {
            type_classe: type_classe.get_value(),
            sans_note: sans_note.get(),
            regrouper_par_pole: regrouper.get(),
            nom_professeur: professeur.get(),
            professeur_principal: principal.get(),
            coefficients: coefficients.get(),
            moyenne_classe: moyenne_classe.get(),
            min_max: min_max.get(),
            moyenne_generale: moyenne_generale.get(),
            rang: rang.get(),
            evolution: evolution.get(),
            absences: absences.get(),
            retards: retards.get(),
            appreciation_generale: appreciation.get(),
            mentions: mentions.get(),
            mises_en_garde: mises_en_garde.get(),
            competences: competences.get(),
            projets: projets.get(),
            stages: stages.get(),
            attestations: attestations.get(),
            accompagnements: accompagnements.get(),
            avis_orientation: avis.get(),
            signataire: signataire.get(),
            phrase_pied: phrase.get(),
        },
        matieres: matieres.with_value(|v| {
            v.iter()
                .map(|(m, s)| MatiereBulletinDto {
                    affichage: s.affichage.get(),
                    ordre: s.ordre.get().trim().parse().ok(),
                    ..m.clone()
                })
                .collect()
        }),
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| recharger.run(())));
    let enregistrer = Callback::new(move |_| {
        let body = corps.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .enregistrer_reglages_bulletin(&body)
                .await?;
            Ok(
                "Réglages enregistrés : ils valent pour les prochains bulletins générés."
                    .to_string(),
            )
        });
    });
    let case = |id: &'static str, libelle: &'static str, s: RwSignal<bool>| {
        view! { <Case id=id libelle=libelle coche=s/> }
    };
    let choix_avis = vec![
        ("jamais".to_string(), "Jamais".to_string()),
        (
            "derniere".to_string(),
            "À la dernière période de l'année".to_string(),
        ),
        ("toutes".to_string(), "À toutes les périodes".to_string()),
    ];
    let choix_matiere = vec![
        (
            "moyenne".to_string(),
            "Affichée avec sa moyenne".to_string(),
        ),
        (
            "sans_moyenne".to_string(),
            "Affichée sans moyenne".to_string(),
        ),
        ("masquee".to_string(), "Masquée".to_string()),
    ];
    view! {
        <RetourEcriture ecriture=ecriture/>
        {ecran.alertes.clone().into_iter().map(|a| view! { <Alerte niveau=Niveau::Avertissement titre=a/> }).collect_view()}
        <section class="ra-section" aria-labelledby="br-contenu">
            <h2 id="br-contenu" class="vs-section-titre">"Ce qui apparaît"</h2>
            <div class="eva-formulaire">
                {case("br-sans-note", "Bulletin sans note (appréciations seulement)", sans_note)}
                {case("br-poles", "Regrouper les matières par pôle", regrouper)}
                {case("br-prof", "Nom du professeur", professeur)}
                {case("br-pp", "Professeur principal", principal)}
                {case("br-coef", "Coefficients", coefficients)}
                {case("br-moy-classe", "Moyenne de la classe", moyenne_classe)}
                {case("br-minmax", "Note la plus basse et la plus haute", min_max)}
                {case("br-moy-gen", "Moyenne générale", moyenne_generale)}
                {case("br-rang", "Rang", rang)}
                {case("br-evolution", "Évolution depuis la période précédente", evolution)}
                {case("br-absences", "Absences (demi-journées)", absences)}
                {case("br-retards", "Retards", retards)}
                {case("br-appreciation", "Appréciation générale", appreciation)}
                {case("br-mentions", "Mentions du conseil", mentions)}
                {case("br-mises", "Mises en garde", mises_en_garde)}
                {case("br-competences", "Compétences (éléments travaillés, bilan de fin de cycle)", competences)}
                {case("br-projets", "Projets (EPI, parcours…)", projets)}
                {case("br-stages", "Stages de la période", stages)}
                {case("br-attestations", "Attestations obtenues", attestations)}
                {case("br-accompagnements", "Accompagnements (PAP, PPS), pour la famille seulement", accompagnements)}
            </div>
            <p class="texte-attenue">"Une rubrique sans rien à montrer n'apparaît pas. Les accompagnements peuvent révéler une information de santé : ils sont décochés par défaut."</p>
            <div class="eva-formulaire">
                <Selection id="br-avis" libelle="Avis d'orientation ou de passage" valeur=avis options=choix_avis/>
                <ChampTexte id="br-signataire" libelle="Signature (nom et qualité)" valeur=signataire aide="Vide : aucune signature."/>
                <ChampTexte id="br-phrase" libelle="Phrase en bas de page" valeur=phrase/>
            </div>
        </section>
        <section class="ra-section" aria-labelledby="br-matieres">
            <h2 id="br-matieres" class="vs-section-titre">"Matières"</h2>
            <p class="texte-attenue">"Sans numéro d'ordre, les matières suivent l'ordre alphabétique."</p>
            <ul class="jvs-liste">
                {matieres.with_value(|v| v.iter().map(|(m, s)| {
                    let id = m.matiere_id.simple().to_string();
                    let choix = choix_matiere.clone();
                    view! {
                        <li class="jvs-ligne">
                            <Selection id=format!("br-m-{id}") libelle=m.libelle.clone() valeur=s.affichage options=choix/>
                            <ChampTexte id=format!("br-o-{id}") libelle=format!("Ordre de {}", m.libelle) valeur=s.ordre genre="number"/>
                        </li>
                    }
                }).collect_view())}
            </ul>
        </section>
        <p class="eva-actions">
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
        </p>
        <Apercu corps=corps/>
        <Classes classes=ecran.classes.clone() recharger=recharger/>
        <Coefficients classes=ecran.classes.clone()/>
    }
}

/// Aperçu PDF d'un élève fictif, rafraîchi peu après le dernier changement.
#[component]
fn Apercu(corps: Memo<EnregistrerReglagesBulletinBody>) -> impl IntoView {
    let adresse: RwSignal<Option<String>> = RwSignal::new(None);
    let erreur: RwSignal<Option<String>> = RwSignal::new(None);
    let tour = StoredValue::new(0u32);
    Effect::new(move |_| {
        let body = corps.get();
        let n = tour.get_value().wrapping_add(1);
        tour.set_value(n);
        set_timeout(
            move || {
                if tour.try_get_value() != Some(n) {
                    return;
                }
                leptos::task::spawn_local(async move {
                    let r = session::client().apercu_bulletin(&body).await;
                    if tour.try_get_value() != Some(n) {
                        return;
                    }
                    match r
                        .map_err(|e| e.message_utilisateur())
                        .and_then(|o| adresse_pdf(&o))
                    {
                        Ok(url) => {
                            if let Some(ancienne) = adresse.get_untracked() {
                                liberer(&ancienne);
                            }
                            adresse.set(Some(url));
                            erreur.set(None);
                        }
                        Err(m) => erreur.set(Some(m)),
                    }
                });
            },
            std::time::Duration::from_millis(600),
        );
    });
    on_cleanup(move || {
        if let Some(a) = adresse.try_get_untracked().flatten() {
            liberer(&a);
        }
    });
    view! {
        <section class="ra-section" aria-labelledby="br-apercu">
            <h2 id="br-apercu" class="vs-section-titre">"Aperçu (élève d'exemple)"</h2>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || adresse.get().map(|u| view! { <iframe class="br-apercu" src=u title="Aperçu du bulletin"></iframe> })}
        </section>
    }
}

#[cfg(target_arch = "wasm32")]
fn adresse_pdf(octets: &[u8]) -> Result<String, String> {
    use web_sys::js_sys::{Array, Uint8Array};
    let echec = |_| "L'aperçu n'a pas pu être affiché.".to_string();
    let parties = Array::new();
    parties.push(&Uint8Array::from(octets));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("application/pdf");
    let blob =
        web_sys::Blob::new_with_u8_array_sequence_and_options(&parties, &options).map_err(echec)?;
    web_sys::Url::create_object_url_with_blob(&blob).map_err(echec)
}

#[cfg(target_arch = "wasm32")]
fn liberer(url: &str) {
    let _ = web_sys::Url::revoke_object_url(url);
}

#[cfg(not(target_arch = "wasm32"))]
fn adresse_pdf(_octets: &[u8]) -> Result<String, String> {
    Err("Aperçu indisponible ici.".into())
}

#[cfg(not(target_arch = "wasm32"))]
fn liberer(_url: &str) {}

/// Coefficients de la moyenne générale, classe par classe.
#[component]
fn Coefficients(classes: Vec<ent_types::bulletin_reglages::ClasseBulletinDto>) -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let mut options = vec![(String::new(), "Choisir une classe".to_string())];
    options.extend(
        classes
            .iter()
            .map(|c| (c.classe_id.to_string(), c.code.clone())),
    );
    let liste = LocalResource::new(move || {
        let id = classe.get().parse::<uuid::Uuid>().ok();
        async move {
            match id {
                Some(id) => session::client()
                    .coefficients_classe(id)
                    .await
                    .map(|l| Some((id, l))),
                None => Ok(None),
            }
        }
    });
    let recharger = Callback::new(move |_| liste.refetch());
    view! {
        <section class="ra-section" aria-labelledby="br-coefs">
            <h2 id="br-coefs" class="vs-section-titre">"Coefficients d'une classe"</h2>
            <p class="texte-attenue">"Poids de chaque matière dans la moyenne générale. Le changement vaut à partir d'aujourd'hui ; les résultats déjà saisis ne sont jamais recalculés."</p>
            <Selection id="br-coef-classe" libelle="Classe" valeur=classe options=options/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des coefficients…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some((id, l)))) if l.is_empty() => view! { <p class="texte-attenue" data-classe=id.to_string()>"Aucun enseignement n'est encore attribué à cette classe."</p> }.into_any(),
                Some(Ok(Some((id, l)))) => view! { <SaisieCoefficients classe_id=id matieres=l recharger=recharger/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn SaisieCoefficients(
    classe_id: uuid::Uuid,
    matieres: Vec<CoefClasseMatiereDto>,
    recharger: Callback<()>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| recharger.run(())));
    let lignes = StoredValue::new(
        matieres
            .into_iter()
            .map(|m| {
                let saisie = RwSignal::new(m.coef.to_string().replace('.', ","));
                (m, saisie)
            })
            .collect::<Vec<_>>(),
    );
    let enregistrer = Callback::new(move |_| {
        // Seules les valeurs changées sont envoyées : une ligne héritée et non touchée le reste.
        let changes: Vec<(String, Option<CoefMatiereBody>)> = lignes.with_value(|v| {
            v.iter()
                .filter_map(|(m, s)| {
                    let coef = s
                        .get_untracked()
                        .trim()
                        .replace(',', ".")
                        .parse::<f64>()
                        .ok();
                    (coef != Some(m.coef)).then(|| {
                        let body = coef.map(|coef| CoefMatiereBody {
                            classe_id,
                            matiere_id: m.matiere_id,
                            coef,
                        });
                        (m.libelle.clone(), body)
                    })
                })
                .collect()
        });
        ecriture.lancer(async move {
            let client = session::client();
            for (_, body) in &changes {
                if let Some(body) = body {
                    client.definir_coefficient(body).await?;
                }
            }
            let illisibles: Vec<&str> = changes
                .iter()
                .filter(|(_, b)| b.is_none())
                .map(|(l, _)| l.as_str())
                .collect();
            Ok(if illisibles.is_empty() {
                "Coefficients enregistrés.".to_string()
            } else {
                format!(
                    "Non enregistré (ce n'est pas un nombre) : {}.",
                    illisibles.join(", ")
                )
            })
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <ul class="jvs-liste">
            {lignes.with_value(|v| v.iter().map(|(m, s)| {
                let libelle = if m.propre { m.libelle.clone() } else { format!("{} (valeur par défaut)", m.libelle) };
                view! {
                    <li class="jvs-ligne">
                        <ChampTexte id=format!("br-coef-{}", m.matiere_id.simple()) libelle=libelle valeur=*s/>
                    </li>
                }
            }).collect_view())}
        </ul>
        <p class="eva-actions">
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer les coefficients"</Bouton>
        </p>
    }
}

/// Le type se déduit du niveau de la classe ; on le corrige ici quand ce n'est pas le bon.
#[component]
fn Classes(
    classes: Vec<ent_types::bulletin_reglages::ClasseBulletinDto>,
    recharger: Callback<()>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| recharger.run(())));
    let mut options = vec![(String::new(), "Selon le niveau".to_string())];
    options.extend(
        TYPES_CLASSE
            .iter()
            .map(|t| (t.to_string(), libelle_type_classe(t).to_string())),
    );
    view! {
        <section class="ra-section" aria-labelledby="br-classes">
            <h2 id="br-classes" class="vs-section-titre">"Type de chaque classe"</h2>
            <RetourEcriture ecriture=ecriture/>
            <ul class="jvs-liste">
                {classes.into_iter().map(|c| {
                    let choix = RwSignal::new(if c.choisi { c.type_classe.clone() } else { String::new() });
                    let initial = choix.get_untracked();
                    let classe_id = c.classe_id;
                    Effect::new(move |_| {
                        let t = choix.get();
                        if t != initial {
                            let body = TypeClasseBulletinBody { classe_id, type_classe: Some(t).filter(|t| !t.is_empty()) };
                            ecriture.lancer(async move {
                                session::client().type_classe_bulletin(&body).await?;
                                Ok("Type de classe enregistré.".to_string())
                            });
                        }
                    });
                    view! {
                        <li class="jvs-ligne">
                            <Selection
                                id=format!("br-c-{}", c.classe_id.simple())
                                libelle=format!("{} ({})", c.code, libelle_type_classe(&c.type_classe))
                                valeur=choix
                                options=options.clone()
                            />
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
    }
}
